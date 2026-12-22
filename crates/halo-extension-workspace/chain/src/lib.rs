//! The workspace extension's chain side: harness's tool call for an agent goes to the one placed node
//! whose halo terms take its want and the agent, on a machine granting its tool, or waits queued for
//! the first of several to claim it; its answer names the node, whose owner sets each agent's reach.
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use ::program::kernel::error_from;
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, Program, ProgramId, QueryCtx, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use abi::role::halo::{Capability, MAX_PAGE};
use identity_contract::AccountNumber;
use store::Map;

pub use contract::*;

pub const ROUTED: Map<u64, Want> = Map::new("routed/");
pub const CARRIES: Map<u64, Vec<u8>> = Map::new("carries/");
pub const REACHES: Map<(Vec<u8>, AccountNumber), Reach> = Map::new("reaches/");

pub struct Workspace;

impl Program for Workspace {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] =
        &[ROUTED.table(), CARRIES.table(), REACHES.table()];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Request { id } => Ok(Reply::Request(halo_queue::row(ctx, id)?)),
            Query::Reach { node, agent } => Ok(Reply::Reach(reach_of(ctx, node, agent)?)),
        }
    }
}

impl Awaiting for Workspace {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let expiring = |id| Op::Expire { id };
        match op {
            Op::Route {
                want,
                call,
                delivery,
                wait,
            } => {
                let routing = Routing {
                    want,
                    call,
                    delivery,
                    wait,
                };
                routed(&ctx, routing, expiring).await.map(drop)
            }
            Op::RouteCarrying {
                want,
                call,
                delivery,
                wait,
                carry,
            } => {
                let routing = Routing {
                    want,
                    call,
                    delivery,
                    wait,
                };
                let id = routed(&ctx, routing, expiring).await?;
                CARRIES.put(&ctx, &id, &carry);
                Ok(())
            }
            Op::Act {
                id,
                program,
                request,
                ask,
            } => {
                let open = halo_queue::alive(&ctx, id, expiring).await?;
                act(&ctx, open, program, request, ask).await
            }
            Op::Claim { id } => claim(&ctx, id, expiring).await,
            Op::Answer { id, answer } => {
                let answer = naming_its_node(&ctx, id, answer)?;
                halo_queue::answer(&ctx, id, answer).await?;
                forget(&ctx, id);
                Ok(())
            }
            Op::Events(events) => {
                let ids: BTreeSet<u64> = events.iter().map(|event| event.id).collect();
                halo_queue::events(&ctx, events, expiring).await?;
                settled(&ctx, ids)
            }
            Op::End { id, events, end } => {
                halo_queue::end(&ctx, id, events, end).await?;
                settled(&ctx, BTreeSet::from([id]))
            }
            Op::Expire { id } => {
                halo_queue::expire(&ctx, id)?;
                forget(&ctx, id);
                Ok(())
            }
            Op::Reach { node, agent, reach } => set_reach(&ctx, node, agent, reach),
            Op::Rejoin { delivery } => halo_queue::rejoin(&ctx, &delivery).map(drop),
        }
    }
}

struct Routing {
    want: Want,
    call: Call,
    delivery: Delivery,
    wait: Option<u64>,
}

async fn routed(ctx: &Ctx, routing: Routing, expire: impl Fn(u64) -> Op) -> Result<u64, Error> {
    let agent = ctx.sender_account()?;
    from_its_runner(ctx, agent)?;
    let Routing {
        want,
        call,
        delivery,
        wait,
    } = routing;
    let calling = Calling { agent, call };
    let mut nodes = takers(ctx, &want, &calling)?;
    let only = match nodes.len() {
        0 => {
            return Err(wrong_state(format!(
                "no node on this network runs {PROGRAM} with halo terms that carry [{}] and take account {}, on a machine that grants {}, so this call has nowhere to run",
                want.labels.join(", "),
                calling.agent,
                calling.call.tool.grant().as_str()
            )));
        }
        1 => nodes.pop(),
        _ => None,
    };
    let claimable = only.is_none();
    let queue = halo_queue::Queue {
        ask: abi::encode(&calling),
        delivery,
        wait,
        unclaimed: Some(wait.unwrap_or(halo_queue::DEFAULT_WAIT)),
    };
    let id = halo_queue::queue_to(ctx, queue, only, expire).await?;
    if claimable {
        ROUTED.put(ctx, &id, &want);
    }
    Ok(id)
}

async fn act(
    ctx: &Ctx,
    open: halo_queue::Call,
    program: String,
    request: CarriedRequest,
    ask: String,
) -> Result<(), Error> {
    let id = open.id;
    let carry = (CARRIES.get(ctx, &id)?).ok_or_else(|| {
        wrong_state(format!(
            "call {id} was routed without a carry, so its command sends no op as its agent"
        ))
    })?;
    let calling: Calling = abi::decode(&open.ask).map_err(error_from)?;
    let carried = Carried {
        call: id,
        agent: calling.agent,
        program,
        request,
        ask,
    };
    let mut payload = carry;
    payload.extend(abi::encode(&carried));
    let answer = ctx.call_raw(open.requester, payload).await?;
    ctx.set_return_data(answer);
    Ok(())
}

fn forget(ctx: &ExecCtx, id: u64) {
    ROUTED.remove(ctx, &id);
    CARRIES.remove(ctx, &id);
}

fn from_its_runner(ctx: &QueryCtx, agent: AccountNumber) -> Result<(), Error> {
    let requester = ctx.env().sending_program()?;
    let runs_it = match runner_of(ctx, agent)? {
        Some(runner) => ctx.same_program(&requester, &runner)?,
        None => false,
    };
    match runs_it {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "a workspace call is made for an agent by the program its script calls, and {requester} is not account {agent}'s"
        ))),
    }
}

fn runner_of(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<ProgramId>, Error> {
    use identity_contract::{Kind, Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::Profile { number: agent };
    let Reply::Profile(profile) = ctx.query::<Query, Reply>(&identity, &asked)? else {
        return Err(unexpected_reply(&identity, "Profile", &"another reply"));
    };
    let Some(Kind::Program { script, .. }) = profile.map(|profile| profile.kind) else {
        return Ok(None);
    };
    Ok(script.map(|script| script.calls))
}

pub fn takes(
    terms: &halo_queue::Terms,
    grants: &[Capability],
    want: &Want,
    calling: &Calling,
) -> bool {
    let carried = terms.takes(&want.labels, Some(calling.agent));
    let granted = grants.contains(&calling.call.tool.grant());
    carried & granted
}

fn takers(ctx: &QueryCtx, want: &Want, calling: &Calling) -> Result<Vec<Vec<u8>>, Error> {
    let mut nodes = Vec::new();
    let mut after = None;
    loop {
        let (slots, next) = halo_queue::slots(ctx, after, MAX_PAGE)?;
        for slot in slots {
            let terms = halo_queue::terms_of(ctx, slot.id)?;
            if takes(&terms, &slot.grants, want, calling) {
                nodes.push(slot.node);
            }
        }
        let several = nodes.len() > 1;
        if several || next.is_none() {
            return Ok(nodes);
        }
        after = next;
    }
}

async fn claim(ctx: &Ctx, id: u64, expire: impl Fn(u64) -> Op) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let want = (ROUTED.get(ctx, &id)?)
        .ok_or_else(|| not_found(format!("call {id} is not a routed call")))?;
    let queued = halo_queue::waiting(ctx, id)?
        .ok_or_else(|| not_found(format!("call {id} is not queued")))?;
    let placement = halo_queue::placed_on(ctx, &node)?.ok_or_else(|| {
        not_found(format!(
            "{PROGRAM} is not placed on node {}",
            abi::hex(&node)
        ))
    })?;
    let terms = halo_queue::terms_of(ctx, placement.id)?;
    let calling: Calling = abi::decode(&queued.ask).map_err(error_from)?;
    if !takes(&terms, &placement.grants, &want, &calling) {
        let grant = calling.call.tool.grant();
        return Err(wrong_state(format!(
            "node {}'s workspace placement does not take call {id}: it needs halo terms that carry [{}] and take account {}, on a machine that grants {}",
            abi::hex(&node),
            want.labels.join(", "),
            calling.agent,
            grant.as_str()
        )));
    }
    halo_queue::claim(ctx, id, expire).await.map(drop)
}

pub fn reach_of(ctx: &QueryCtx, node: Vec<u8>, agent: AccountNumber) -> Result<Reach, Error> {
    let set = REACHES.get(ctx, &(node, agent))?;
    Ok(set.unwrap_or(Reach::Confined { opened: Vec::new() }))
}

fn set_reach(
    ctx: &ExecCtx,
    node: Vec<u8>,
    agent: AccountNumber,
    reach: Option<Reach>,
) -> Result<(), Error> {
    let owner = halo_queue::owner_of(ctx, &node)?;
    let sender = ctx.sender_account()?;
    if sender != owner {
        return Err(unauthorized(format!(
            "node {} is account {owner}'s, and only its owner sets how far an agent reaches on it, not account {sender}",
            abi::hex(&node)
        )));
    }
    let key = (node, agent);
    match reach {
        Some(reach) => REACHES.put(ctx, &key, &reach),
        None => REACHES.remove(ctx, &key),
    }
    Ok(())
}

fn naming_its_node(ctx: &QueryCtx, id: u64, answer: Answer) -> Result<Answer, Error> {
    let Answer::Output(output) = answer else {
        return Ok(answer);
    };
    let Some(row) = halo_queue::row(ctx, id)? else {
        return Ok(Answer::Output(output));
    };
    let answered = Answered {
        node: row.node,
        output,
    };
    Ok(Answer::Output(abi::encode(&answered)))
}

fn settled(ctx: &ExecCtx, ids: BTreeSet<u64>) -> Result<(), Error> {
    for id in ids {
        if halo_queue::row(ctx, id)?.is_none() {
            forget(ctx, id);
        }
    }
    Ok(())
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let call = |title: String, id: u64| (title, vec![field("call", Value::count(id))]);
    let (title, fields) = match op {
        Op::Route { want, .. } => (
            "Make a tool call on a machine that takes it".to_owned(),
            vec![field("labels", Value::text(want.labels.join(", ")))],
        ),
        Op::RouteCarrying { want, .. } => (
            "Make a tool call that may send ops as its agent, on a machine that takes it"
                .to_owned(),
            vec![field("labels", Value::text(want.labels.join(", ")))],
        ),
        Op::Act { id, program, .. } => (
            format!("Send an op to {program} as call {id}'s agent"),
            vec![
                field("call", Value::count(*id)),
                field("program", Value::text(program.clone())),
            ],
        ),
        Op::Answer { id, .. } => call(format!("Answer call {id}"), *id),
        Op::Claim { id } => call(format!("Claim call {id}"), *id),
        Op::Events(events) => (
            format!("Send {} events of calls", events.len()),
            vec![field("events", Value::count(events.len() as u64))],
        ),
        Op::End { id, .. } => call(format!("End call {id}'s stream"), *id),
        Op::Expire { id } => call(format!("Expire call {id}"), *id),
        Op::Reach { node, agent, reach } => {
            let said = match reach {
                None => "confined, nothing opened".to_owned(),
                Some(Reach::Confined { opened }) => format!("confined, {} opened", opened.len()),
                Some(Reach::Unconfined) => "unconfined".to_owned(),
                Some(Reach::Full { opened, connect }) => format!(
                    "fully confined, {} opened, {} ports",
                    opened.len(),
                    connect.len()
                ),
            };
            (
                format!(
                    "Set how far account {agent} reaches on node {}",
                    abi::hex(node)
                ),
                vec![field("reach", Value::text(said))],
            )
        }
        Op::Rejoin { .. } => (
            "Wait again on the call delivered as named".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
