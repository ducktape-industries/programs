//! The workspace extension's chain side: harness's tool call for an agent goes to the node it names
//! when that node's owner gave the agent the tool's right there, or waits queued until a placed node
//! whose placement's halo terms take its want and the agent, on a machine granting its tool, claims it.
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use ::program::kernel::error_from;
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, Range, not_found, unauthorized, wrong_state,
};
use abi::role::halo::{Capability, MAX_PAGE};
use halo_queue::owner_of;
use identity_contract::AccountNumber;
use scheduler_contract::Schedule as _;
use store::Map;

pub use contract::*;

const RIGHTS: Map<Vec<u8>, Vec<Allowed>> = Map::new("rights/");
const ALLOWED_AS_WRITTEN: Map<Vec<u8>, Vec<AccountNumber>> = Map::new("allowed/");
pub const ROUTED: Map<u64, Want> = Map::new("routed/");

pub struct Workspace;

impl Program for Workspace {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] =
        &[RIGHTS.table(), ALLOWED_AS_WRITTEN.table(), ROUTED.table()];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Request { id } => Ok(Reply::Request(halo_queue::row(ctx, id)?)),
            Query::Allowed { node } => Ok(Reply::Allowed(allowed(ctx, &node)?)),
        }
    }
}

impl Awaiting for Workspace {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let expiring = |id| Op::Expire { id };
        match op {
            Op::Call {
                node,
                call,
                delivery,
                wait,
            } => {
                admitted(&ctx, &node, call.tool.right())?;
                let agent = ctx.sender_account()?;
                let asked = halo_queue::Asked {
                    ask: abi::encode(&Calling { agent, call }),
                    node,
                    delivery,
                    wait,
                };
                halo_queue::request(&ctx, asked, expiring).await.map(drop)
            }
            Op::Route {
                want,
                call,
                delivery,
                wait,
            } => {
                from_harness(&ctx)?;
                let agent = ctx.sender_account()?;
                let queue = halo_queue::Queue {
                    ask: abi::encode(&Calling { agent, call }),
                    delivery,
                    wait,
                    unclaimed: Some(wait.unwrap_or(halo_queue::DEFAULT_WAIT)),
                };
                let id = halo_queue::queue(&ctx, queue, expiring).await?;
                ROUTED.put(&ctx, &id, &want);
                Ok(())
            }
            Op::Claim { id } => claim(&ctx, id, expiring).await,
            Op::Allow { node, agents } => {
                allow(&ctx, node.clone(), agents)?;
                withdraw(&ctx, node, PageRequest::first(u64::from(MAX_PAGE))).await
            }
            Op::Answer { id, answer } => {
                let answer = naming_its_node(&ctx, id, answer)?;
                halo_queue::answer(&ctx, id, answer).await?;
                ROUTED.remove(&ctx, &id);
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
                ROUTED.remove(&ctx, &id);
                Ok(())
            }
            Op::Migrate { limit } => migrate(&ctx, limit),
            Op::Withdraw { node, page } => withdraw(&ctx, node, page).await,
        }
    }
}

fn allowed(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Allowed>, Error> {
    Ok(RIGHTS.get(ctx, &node.to_vec())?.unwrap_or_default())
}

fn allow(ctx: &ExecCtx, node: Vec<u8>, agents: Vec<Allowed>) -> Result<(), Error> {
    let owner = owner_of(ctx, &node)?;
    let by_owner = ctx.sender_account()? == owner;
    if !by_owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, says who calls there",
            abi::hex(&node)
        )));
    }
    let mut given: BTreeMap<AccountNumber, BTreeSet<Right>> = BTreeMap::new();
    for Allowed { agent, rights } in agents {
        given.entry(agent).or_default().extend(rights);
    }
    let agents: Vec<Allowed> = (given.into_iter())
        .filter(|(_, rights)| !rights.is_empty())
        .map(|(agent, rights)| Allowed {
            agent,
            rights: rights.into_iter().collect(),
        })
        .collect();
    ALLOWED_AS_WRITTEN.remove(ctx, &node);
    if agents.is_empty() {
        RIGHTS.remove(ctx, &node);
        return Ok(());
    }
    RIGHTS.put(ctx, &node, &agents);
    Ok(())
}

async fn withdraw(ctx: &Ctx, node: Vec<u8>, page: PageRequest) -> Result<(), Error> {
    let open = halo_queue::pending(ctx, &node, &page)?;
    let rights = allowed(ctx, &node)?;
    for row in open.items {
        if ROUTED.has(ctx, &row.id) {
            continue;
        }
        let Ok(Calling { agent, call }) = abi::decode::<Calling>(&row.ask) else {
            continue;
        };
        let right = call.tool.right();
        let holds = |allowed: &Allowed| allowed.agent == agent && allowed.rights.contains(&right);
        if rights.iter().any(holds) {
            continue;
        }
        let why = format!(
            "node {}'s owner took {} from account {agent}",
            abi::hex(&node),
            right.name()
        );
        halo_queue::cut(ctx, row.id, why).await?;
    }
    let Some(after) = open.next else {
        return Ok(());
    };
    let next = Op::Withdraw {
        node,
        page: PageRequest {
            after: Some(after),
            limit: page.limit,
        },
    };
    let me = ctx.env().program.clone();
    ctx.schedule(ctx.env().height + 1, me, &next)
        .await
        .map(drop)
}

fn migrate(ctx: &ExecCtx, limit: u32) -> Result<(), Error> {
    let range = Range::prefix(ALLOWED_AS_WRITTEN.prefix()).limit(u64::from(limit.max(1)));
    for (node, agents) in ALLOWED_AS_WRITTEN.scan(ctx, range)? {
        let shell = |agent| Allowed {
            agent,
            rights: vec![Right::Shell],
        };
        let moved: Vec<Allowed> = agents.into_iter().map(shell).collect();
        ALLOWED_AS_WRITTEN.remove(ctx, &node);
        RIGHTS.put(ctx, &node, &moved);
    }
    Ok(())
}

fn from_harness(ctx: &QueryCtx) -> Result<(), Error> {
    let requester = ctx.env().sending_program()?;
    match requester == HARNESS {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "a workspace call is made by {HARNESS}, not {requester}"
        ))),
    }
}

fn admitted(ctx: &ExecCtx, node: &[u8], right: Right) -> Result<(), Error> {
    from_harness(ctx)?;
    let agent = ctx.sender_account()?;
    let given = (allowed(ctx, node)?.into_iter())
        .find(|allowed| allowed.agent == agent)
        .map(|allowed| allowed.rights)
        .unwrap_or_default();
    match given.contains(&right) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {agent} may not use {} on node {}: its owner, account {}, has not given it that right there",
            right.name(),
            abi::hex(node),
            owner_of(ctx, node)?
        ))),
    }
}

pub fn takes(
    terms: &halo_queue::Terms,
    grants: &[Capability],
    want: &Want,
    calling: &Calling,
) -> bool {
    let carried = terms.takes(&want.labels, Some(calling.agent));
    let granted = grants.contains(&calling.call.tool.right().grant());
    carried & granted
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
        let right = calling.call.tool.right();
        return Err(wrong_state(format!(
            "node {}'s workspace placement does not take call {id}: it needs halo terms that carry [{}] and take account {}, on a machine that grants {}",
            abi::hex(&node),
            want.labels.join(", "),
            calling.agent,
            right.name()
        )));
    }
    halo_queue::claim(ctx, id, expire).await.map(drop)
}

fn naming_its_node(ctx: &QueryCtx, id: u64, answer: Answer) -> Result<Answer, Error> {
    let routed = ROUTED.has(ctx, &id);
    let Answer::Output(output) = answer else {
        return Ok(answer);
    };
    let row = halo_queue::row(ctx, id)?;
    match (routed, row) {
        (true, Some(row)) => {
            let answered = Answered {
                node: row.node,
                output,
            };
            Ok(Answer::Output(abi::encode(&answered)))
        }
        _ => Ok(Answer::Output(output)),
    }
}

fn settled(ctx: &ExecCtx, ids: BTreeSet<u64>) -> Result<(), Error> {
    for id in ids {
        if halo_queue::row(ctx, id)?.is_none() {
            ROUTED.remove(ctx, &id);
        }
    }
    Ok(())
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let call = |title: String, id: u64| (title, vec![field("call", Value::count(id))]);
    let (title, fields) = match op {
        Op::Call { .. } => ("Make a tool call on a node".to_owned(), Vec::new()),
        Op::Route { want, .. } => (
            "Make a tool call on a machine that takes it".to_owned(),
            vec![field("labels", Value::text(want.labels.join(", ")))],
        ),
        Op::Allow { agents, .. } => (
            format!("Let {} agents call on this node", agents.len()),
            vec![field("agents", Value::count(agents.len() as u64))],
        ),
        Op::Answer { id, .. } => call(format!("Answer call {id}"), *id),
        Op::Claim { id } => call(format!("Claim call {id}"), *id),
        Op::Events(events) => (
            format!("Send {} events of calls", events.len()),
            vec![field("events", Value::count(events.len() as u64))],
        ),
        Op::End { id, .. } => call(format!("End call {id}'s stream"), *id),
        Op::Expire { id } => call(format!("Expire call {id}"), *id),
        Op::Migrate { limit } => (
            format!("Move up to {limit} allow lists to rights"),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::Withdraw { .. } => (
            "Fail this node's calls whose agent lost their right".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[cfg(feature = "program")]
::program::export_awaiting!(Workspace);
