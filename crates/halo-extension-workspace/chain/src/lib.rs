//! The workspace extension's chain side: a tool call made for an agent by the program that runs it goes to
//! the node it names or the one whose halo terms take it, or waits for the first of several to claim it, and
//! is answered with its node's name; it ends as the node, that program, the node's leaving or its owner says.
mod by_trait;
mod reach;
mod said;
#[cfg(test)]
mod tests;
mod tools;
mod upgrade;

use ::program::kernel::error_from;
use ::program::requires::{Halo, OnAComputer, Requires};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, ProgramId, QueryCtx, not_found,
    unauthorized, unexpected_reply, wrong_state,
};
use abi::role::halo::{Capability, MAX_PAGE, Placement};
pub use contract::*;
use identity_contract::{AccountNumber, AsksAccount as _};
pub use reach::{REACHES, RUNS_AS, placed_reach, reach_of};
use std::collections::BTreeMap;
use store::Map;
use workspace_trait::AsAgent;

pub const ROUTED: Map<u64, Want> = Map::new("routed/");
pub const CARRIES: Map<u64, Vec<u8>> = Map::new("carries/");
pub const READS: Map<u64, Vec<u8>> = Map::new("reads/");
pub type Command = (Vec<u8>, u64, u64);
pub const STOPPING: Map<Command, AccountNumber> = Map::new("stopping/");

pub struct Workspace;

const OWN: &[Table] = &[
    ROUTED.table(),
    CARRIES.table(),
    READS.table(),
    STOPPING.table(),
    REACHES.table(),
    RUNS_AS.table(),
    reach::BEFORE.table(),
];

impl Program for Workspace {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[::program::abi::role::SCHEDULER],
        halo: Some(Halo {
            grants: &[Capability::Workdir, Capability::Submit, Capability::Shell],
            targets: &["blobs"],
            optional: &[Capability::Screen, Capability::Input],
        }),
    };

    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Workspace: pending_trait, workspace_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Commands and files",
        says: "Agents run commands on it for anyone they answer, each in a folder of its own. They can use its network, and cannot open other files on it.",
        has_switch: true,
    });

    const TABLES: &'static [Table] = &joined::<
        { OWN.len() + halo_queue::TABLES.len() + moves::TABLES.len() },
    >(&[OWN, halo_queue::TABLES, moves::TABLES]);
    const WALKS: &'static [&'static str] =
        &moves::names::<{ upgrade::MOVES.len() }>(upgrade::MOVES);

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, upgrade::carry_on)
    }

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Request { id } => Ok(Reply::Request(halo_queue::row(ctx, id)?)),
            Query::Reach { node, agent } => Ok(Reply::Reach(reach_of(ctx, node, agent)?)),
            Query::Reaches { node, page } => Ok(Reply::Reaches(reach::on(ctx, node, &page)?)),
        }
    }
}

impl Awaiting for Workspace {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
            asked @ (Op::RouteTo { .. } | Op::RouteAsking { .. }) => {
                let routing = Routing::of(asked).expect("each of the two is one");
                routed(&ctx, routing, expiring).await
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
                let held = held(&ctx, [id])?;
                let answer = naming_its_node(&ctx, id, answer)?;
                halo_queue::answer(&ctx, id, answer).await?;
                settled(&ctx, held)
            }
            Op::Events(events) => {
                let held = held(&ctx, events.iter().map(|event| event.id))?;
                halo_queue::events(&ctx, events, expiring).await?;
                settled(&ctx, held)
            }
            Op::End { id, events, end } => {
                let held = held(&ctx, [id])?;
                halo_queue::end(&ctx, id, events, end).await?;
                settled(&ctx, held)
            }
            Op::Expire { id } => {
                let held = held(&ctx, [id])?;
                halo_queue::expire(&ctx, id)?;
                stopping(&ctx, held)
            }
            Op::Reach { node, agent, reach } => reach::set(&ctx, node, agent, reach).await,
            Op::ChangeReach {
                node,
                agent,
                open,
                close,
                connect,
                disconnect,
            } => {
                let changed = reach::Changed {
                    open,
                    close,
                    connect,
                    disconnect,
                };
                reach::change(&ctx, node, agent, changed).await
            }
            Op::CarryOn => upgrade::carry_on(&ctx),
            Op::Rejoin { delivery } => halo_queue::rejoin(&ctx, &delivery).map(drop),
            Op::Withdraw { delivery } => withdrawn(&ctx, delivery).await,
            Op::Lost { node, limit } => {
                let (ids, left) = halo_queue::left_by(&ctx, &node, limit)?;
                for id in ids {
                    let held = held(&ctx, [id])?;
                    halo_queue::lose_left(&ctx, &node, id).await?;
                    settled(&ctx, held)?;
                }
                let left = left | stopping_nowhere(&ctx, &node, limit)?;
                let left = left | reach::forgotten(&ctx, &node, limit)?;
                let goes_on = match left {
                    true => Op::Lost { node, limit },
                    false => Op::Unroutable { after: None, limit },
                };
                halo_queue::lost_on(&ctx, true, &goes_on).await?;
                ctx.set_return_data(abi::encode(&left));
                Ok(())
            }
            Op::Unroutable { after, limit } => {
                let after = unroutable(&ctx, after, limit).await?;
                let goes_on = Op::Unroutable { after, limit };
                halo_queue::lost_on(&ctx, after.is_some(), &goes_on).await?;
                ctx.set_return_data(abi::encode(&after));
                Ok(())
            }
            Op::Hear => {
                let lost = Op::Lost {
                    node: Vec::new(),
                    limit: 0,
                };
                halo_queue::hear_lost(&ctx, &lost)
            }
            Op::Stopped { call, assigned } => {
                let command = (ctx.env().signer()?, call, assigned);
                if STOPPING.has(&ctx, &command) {
                    stopped(&ctx, &command);
                }
                Ok(())
            }
        }
    }
}

fn expiring(id: u64) -> Op {
    Op::Expire { id }
}

struct Routing {
    node: Option<Vec<u8>>,
    want: Want,
    call: ToolCall,
    delivery: Delivery,
    wait: Option<u64>,
    carry: Option<Vec<u8>>,
    reads: Option<Vec<u8>>,
}

impl Routing {
    fn of(op: Op) -> Option<Routing> {
        let (routing, reads) = match op {
            Op::RouteTo {
                node,
                want,
                call,
                delivery,
                wait,
                carry,
            } => ((node, want, call, delivery, wait, carry), None),
            Op::RouteAsking {
                node,
                want,
                call,
                delivery,
                wait,
                carry,
                reads,
            } => ((node, want, call, delivery, wait, carry), reads),
            _ => return None,
        };
        let (node, want, call, delivery, wait, carry) = routing;
        Some(Routing {
            node,
            want,
            call,
            delivery,
            wait,
            carry,
            reads,
        })
    }

    /// Only a command acts as its agent, so no other tool is handed a way to.
    fn acting(self, as_agent: Option<AsAgent>) -> Routing {
        let as_agent = as_agent.filter(|_| runs_a_command(&self.call.tool));
        let (carry, reads) = as_agent.map(|by| (by.sends, by.reads)).unzip();
        Routing {
            carry,
            reads,
            ..self
        }
    }

    fn op(self) -> Op {
        let Routing {
            node,
            want,
            call,
            delivery,
            wait,
            carry,
            reads,
        } = self;
        Op::RouteAsking {
            node,
            want,
            call,
            delivery,
            wait,
            carry,
            reads,
        }
    }
}

/// The want of a call that names `node`, which names that node's own label where its slot has one.
fn named_too(ctx: &QueryCtx, node: &[u8], mut want: Want) -> Result<Want, Error> {
    let Some(slot) = halo_queue::placed_on(ctx, node)? else {
        return Ok(want);
    };
    let its_own = halo_queue::terms_of(ctx, slot.id)?.naming(node);
    if let Some(label) = its_own.filter(|label| !want.labels.contains(label)) {
        want.labels.push(label);
    }
    Ok(want)
}

fn running_on(ctx: &QueryCtx, command: u64, agent: AccountNumber) -> Result<Vec<u8>, Error> {
    let none = || {
        not_found(format!(
            "account {agent} has no command {command} running: it ended, or never began"
        ))
    };
    let row = halo_queue::row(ctx, command)?.ok_or_else(none)?;
    let calling: Calling = abi::decode(&row.ask).map_err(error_from)?;
    let theirs = (calling.agent == agent) & runs_a_command(&calling.call.tool);
    theirs.then_some(row.node).ok_or_else(none)
}

fn runs_a_command(tool: &Tool) -> bool {
    matches!(tool, Tool::Bash { .. })
}

async fn withdrawn(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
    let requester = ctx.env().sending_program()?;
    let first = PageRequest::first(2);
    let named = halo_queue::delivering_calls(ctx, &requester, &delivery, &first)?.items;
    let held = held(ctx, named)?;
    halo_queue::withdraw_delivering(ctx, &delivery).await?;
    stopping(ctx, held)
}

async fn routed(ctx: &Ctx, routing: Routing, expire: impl Fn(u64) -> Op) -> Result<(), Error> {
    let agent = ctx.sender_account()?;
    from_its_runner(ctx, agent)?;
    let Routing {
        node,
        want,
        call,
        delivery,
        wait,
        carry,
        reads,
    } = routing;
    let node = match call.tool {
        Tool::Stop { id } => Some(running_on(ctx, id, agent)?),
        _ => node,
    };
    let want = match &node {
        Some(node) => named_too(ctx, node, want)?,
        None => want,
    };
    let calling = Calling { agent, call };
    let mut nodes = takers(ctx, node.as_deref(), &want, &calling)?;
    let only = match nodes.len() {
        0 => return Err(unopened(ctx, node.as_deref(), &want, &calling)?),
        1 => nodes.pop(),
        _ => None,
    };
    let runs_as = (only.clone())
        .map(|node| reach_of(ctx, node, agent))
        .transpose()?;
    let queue = halo_queue::Queue {
        ask: abi::encode(&calling),
        delivery,
        wait,
        unclaimed: wait,
    };
    let id = halo_queue::queue_to(ctx, queue, only, expire).await?;
    ROUTED.put(ctx, &id, &want);
    if let Some(reach) = &runs_as {
        RUNS_AS.put(ctx, &id, reach);
    }
    if let Some(carry) = &carry {
        CARRIES.put(ctx, &id, carry);
    }
    if let Some(reads) = &reads {
        READS.put(ctx, &id, reads);
    }
    Ok(())
}

/// `nowhere`, and for a computer somebody claimed, just what opens it to the agent and who signs that.
fn unopened(
    ctx: &QueryCtx,
    named: Option<&[u8]>,
    want: &Want,
    calling: &Calling,
) -> Result<Error, Error> {
    let nowhere = nowhere(named, want, calling);
    let Some(node) = named else {
        let by_name = taking_when_named(ctx, want, calling)?;
        return Ok(wrong_state(match by_name.is_empty() {
            true => nowhere,
            false => format!(
                "{nowhere}. Named in node, each of these takes it: {}",
                by_name.join(", ")
            ),
        }));
    };
    let Some(owner) = halo_queue::claimed_owner(ctx, node)? else {
        return Ok(wrong_state(nowhere));
    };
    let opens = match halo_queue::placed_on(ctx, node)? {
        Some(slot) => {
            let terms = halo_queue::terms_of(ctx, slot.id)?;
            let labels = terms.labels.join(", ");
            let to_anyone = halo_queue::Terms {
                callers: None,
                ..terms.clone()
            };
            if !to_anyone.takes(&want.labels, None) {
                return Ok(wrong_state(format!(
                    "{nowhere}. That slot carries the labels [{labels}]: want only those, and one of them where it is reserved"
                )));
            }
            let called = halo_queue::takes(ctx, slot.id, &want.labels, calling.agent)?;
            lacking(&slot, called, calling)
        }
        None => {
            let key = abi::hex(node);
            let grant = calling.call.tool.grant();
            let placed_with = Workspace::REQUIRES.halo.map_or(&[][..], |halo| halo.grants);
            let beside = (!placed_with.contains(&grant)).then_some(grant);
            let does: Vec<Capability> = placed_with.iter().copied().chain(beside).collect();
            format!(
                r#"{}, and then, in one request, halo's PlaceFor of {PROGRAM} there for its owner and account {agent}, {{"place_for":{{"node":"{key}","program":"{PROGRAM}","callers":[{owner},{agent}]}}}}"#,
                lets(node, &does),
                agent = calling.agent
            )
        }
    };
    let asked = ctx.ask_account_to_sign(owner, &opens)?;
    Ok(wrong_state(format!("{nowhere}. {asked}")))
}

fn taking_when_named(ctx: &QueryCtx, want: &Want, calling: &Calling) -> Result<Vec<String>, Error> {
    let mut nodes = Vec::new();
    each_slot(ctx, |slot| {
        let named = named_too(ctx, &slot.node, want.clone())?;
        if takes(ctx, &slot, &named, calling)? {
            nodes.push(abi::hex(&slot.node));
        }
        Ok(false)
    })?;
    Ok(nodes)
}

fn lacking(slot: &Placement, called: bool, calling: &Calling) -> String {
    let grant = calling.call.tool.grant();
    let allows = lets(&slot.node, &[grant]);
    let calls = format!(
        "halo's ChangeTerms of slot {} adding account {} to its callers, {}",
        slot.id,
        calling.agent,
        callers_changed(slot.id, &[calling.agent], &[])
    );
    match (slot.grants.contains(&grant), called) {
        (true, _) => calls,
        (false, true) => allows,
        (false, false) => format!("{allows} and {calls}"),
    }
}

// halo's ops as whoever asks for them writes them, since a refusal's reader copies its shape
fn lets(node: &[u8], does: &[Capability]) -> String {
    let op = halo_queue::letting(&abi::hex(node), PROGRAM, does);
    format!("halo's AllowProgram, {op}")
}

fn callers_changed(slot: u64, add: &[AccountNumber], remove: &[AccountNumber]) -> String {
    format!(
        r#"{{"change_terms":{{"id":{slot},"add_callers":{add:?},"remove_callers":{remove:?},"add_labels":[],"remove_labels":[]}}}}"#
    )
}

fn nowhere(named: Option<&[u8]>, want: &Want, calling: &Calling) -> String {
    let who = match named {
        None => "no node on this network runs".to_owned(),
        Some(node) => format!("node {} does not run", abi::hex(node)),
    };
    format!(
        "{who} {PROGRAM} with halo terms that carry [{}] and take account {}, on a machine that grants {}, so this call has nowhere to run",
        want.labels.join(", "),
        calling.agent,
        calling.call.tool.grant().as_str()
    )
}

async fn unroutable(ctx: &Ctx, after: Option<u64>, limit: u64) -> Result<Option<u64>, Error> {
    let limit = limit.clamp(1, u64::from(MAX_PAGE));
    let queued = halo_queue::queued_after(ctx, after, limit)?;
    let full = queued.len() as u64 == limit;
    let next = queued.last().filter(|_| full).map(|last| last.id);
    for call in queued {
        let Some(want) = ROUTED.get(ctx, &call.id)? else {
            continue;
        };
        let calling: Calling = abi::decode(&call.ask).map_err(error_from)?;
        if takers(ctx, None, &want, &calling)?.is_empty() {
            halo_queue::fail_queued(ctx, call.id, nowhere(None, &want, &calling)).await?;
            forget(ctx, call.id);
        }
    }
    Ok(next)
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
    READS.remove(ctx, &id);
}

fn from_its_runner(ctx: &QueryCtx, agent: AccountNumber) -> Result<(), Error> {
    let requester = ctx.env().sending_program().map_err(|_| {
        unauthorized("a workspace call is made for an agent by the program its script calls: an agent sends RouteTo with delivery whole, node null where any will do, or keeps a tool file whose step names workspace, as harness's guide shows under \"### Calling a workspace\"")
    })?;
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

pub fn grants(slot: &Placement, calling: &Calling) -> bool {
    slot.grants.contains(&calling.call.tool.grant())
}

fn takes(ctx: &QueryCtx, slot: &Placement, want: &Want, calling: &Calling) -> Result<bool, Error> {
    match grants(slot, calling) {
        true => halo_queue::takes(ctx, slot.id, &want.labels, calling.agent),
        false => Ok(false),
    }
}

fn each_slot(
    ctx: &QueryCtx,
    mut seen: impl FnMut(Placement) -> Result<bool, Error>,
) -> Result<(), Error> {
    let mut after = None;
    loop {
        let (slots, next) = halo_queue::slots(ctx, after, MAX_PAGE)?;
        for slot in slots {
            if seen(slot)? {
                return Ok(());
            }
        }
        if next.is_none() {
            return Ok(());
        }
        after = next;
    }
}

fn takers(
    ctx: &QueryCtx,
    named: Option<&[u8]>,
    want: &Want,
    calling: &Calling,
) -> Result<Vec<Vec<u8>>, Error> {
    let taking = |slot: Placement| {
        let takes = takes(ctx, &slot, want, calling)?;
        Ok::<_, Error>(takes.then_some(slot.node))
    };
    if let Some(node) = named {
        let slot = halo_queue::placed_on(ctx, node)?;
        let node = slot.map(taking).transpose()?.flatten();
        return Ok(node.into_iter().collect());
    }
    let mut nodes = Vec::new();
    each_slot(ctx, |slot| {
        nodes.extend(taking(slot)?);
        let several = nodes.len() > 1;
        Ok(several)
    })?;
    Ok(nodes)
}

pub fn not_taken(node: &[u8], id: u64, want: &Want, calling: &Calling) -> String {
    format!(
        "node {}'s workspace placement does not take call {id}: it needs halo terms that carry [{}] and take account {}, on a machine that grants {}",
        abi::hex(node),
        want.labels.join(", "),
        calling.agent,
        calling.call.tool.grant().as_str()
    )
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
    let calling: Calling = abi::decode(&queued.ask).map_err(error_from)?;
    if !takes(ctx, &placement, &want, &calling)? {
        return Err(wrong_state(not_taken(&node, id, &want, &calling)));
    }
    halo_queue::claim(ctx, id, expire).await?;
    RUNS_AS.put(ctx, &id, &reach_of(ctx, node, calling.agent)?);
    Ok(())
}

fn command_of(row: &Row) -> Result<Option<(Command, AccountNumber)>, Error> {
    let calling: Calling = abi::decode(&row.ask).map_err(error_from)?;
    let command = (row.node.clone(), row.id, row.assigned);
    Ok(runs_a_command(&calling.call.tool).then_some((command, calling.agent)))
}

fn held(
    ctx: &QueryCtx,
    ids: impl IntoIterator<Item = u64>,
) -> Result<BTreeMap<u64, Option<Row>>, Error> {
    let rows = ids
        .into_iter()
        .map(|id| Ok((id, halo_queue::row(ctx, id)?)));
    rows.collect()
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

fn settled(ctx: &ExecCtx, held: BTreeMap<u64, Option<Row>>) -> Result<(), Error> {
    for (id, row) in held {
        let open = halo_queue::row(ctx, id)?.is_some() | halo_queue::waiting(ctx, id)?.is_some();
        if open {
            continue;
        }
        forget(ctx, id);
        let stops = row.is_some_and(|row| STOPPING.has(ctx, &(row.node, id, row.assigned)));
        if !stops {
            RUNS_AS.remove(ctx, &id);
        }
    }
    Ok(())
}

fn stopped(ctx: &ExecCtx, command: &Command) {
    STOPPING.remove(ctx, command);
    RUNS_AS.remove(ctx, &command.1);
}

fn stopping(ctx: &ExecCtx, held: BTreeMap<u64, Option<Row>>) -> Result<(), Error> {
    for row in held.values().flatten() {
        let open = halo_queue::row(ctx, row.id)?.is_some();
        let command = command_of(row)?.filter(|_| !open);
        if let Some((command, agent)) = command {
            STOPPING.put(ctx, &command, &agent);
        }
    }
    settled(ctx, held)
}

fn stopping_nowhere(ctx: &ExecCtx, node: &[u8], limit: u64) -> Result<bool, Error> {
    if halo_queue::placed_on(ctx, node)?.is_some() {
        return Ok(false);
    }
    let first = PageRequest::first(limit.clamp(1, u64::from(MAX_PAGE)));
    let rows = STOPPING.range_of(ctx, &node.to_vec(), &first)?;
    for (command, _) in &rows.items {
        stopped(ctx, command);
    }
    Ok(rows.next.is_some())
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let call = |title: String, id: u64| (title, vec![field("call", Value::count(id))]);
    let (title, fields) = match op {
        Op::RouteTo { node, want, .. } | Op::RouteAsking { node, want, .. } => (
            match node {
                None => "Make a tool call on a machine that takes it".to_owned(),
                Some(node) => format!("Make a tool call on node {}", abi::hex(node)),
            },
            vec![field("labels", Value::text(want.labels.join(", ")))],
        ),
        Op::CarryOn => (
            "Move workspace's older rows on by a page".to_owned(),
            Vec::new(),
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
        Op::ChangeReach {
            node,
            agent,
            open,
            close,
            connect,
            disconnect,
        } => {
            let paths =
                |paths: Vec<&str>| Value::List(paths.into_iter().map(Value::text).collect());
            let ports = |ports: &[u16]| {
                Value::List(
                    ports
                        .iter()
                        .map(|port| Value::count((*port).into()))
                        .collect(),
                )
            };
            (
                format!(
                    "Change how far account {agent} reaches on node {}",
                    abi::hex(node)
                ),
                vec![
                    field(
                        "open",
                        paths(open.iter().map(|open| open.path.as_str()).collect()),
                    ),
                    field("close", paths(close.iter().map(String::as_str).collect())),
                    field("connect", ports(connect)),
                    field("disconnect", ports(disconnect)),
                ],
            )
        }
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
        Op::Withdraw { .. } => ("End the call delivered as named".to_owned(), Vec::new()),
        Op::Hear => (
            "Hear from halo each node that stops running workspace".to_owned(),
            Vec::new(),
        ),
        Op::Stopped { call: id, .. } => call(format!("Say call {id}'s command is stopped"), *id),
        Op::Lost { node, limit } => (
            "End the calls a node left".to_owned(),
            vec![
                field("node", Value::Hash(node.clone())),
                field("limit", Value::count(*limit)),
            ],
        ),
        Op::Unroutable { limit, .. } => (
            "Refuse the queued calls no node takes any more".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::Rejoin { .. } => (
            "Wait again on the call delivered as named".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
