//! The workspace extension's chain side: harness's tool call for an agent on a node is queued for that
//! node's placement when the node's owner gave the agent the right the tool needs there, whoever
//! manages it; the placement's answer, its beats and their end, or the call's expiry, answer harness.
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, Range, unauthorized};
use abi::role::halo::MAX_PAGE;
use halo_queue::owner_of;
use identity_contract::AccountNumber;
use scheduler_contract::Schedule as _;
use store::Map;

pub use contract::*;

const RIGHTS: Map<Vec<u8>, Vec<Allowed>> = Map::new("rights/");
const ALLOWED_AS_WRITTEN: Map<Vec<u8>, Vec<AccountNumber>> = Map::new("allowed/");

pub struct Workspace;

impl Program for Workspace {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] =
        &[RIGHTS.table(), ALLOWED_AS_WRITTEN.table()];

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
            Op::Allow { node, agents } => {
                allow(&ctx, node.clone(), agents)?;
                withdraw(&ctx, node, PageRequest::first(u64::from(MAX_PAGE))).await
            }
            Op::Answer { id, answer } => halo_queue::answer(&ctx, id, answer).await,
            Op::Events(events) => halo_queue::events(&ctx, events, expiring).await,
            Op::End { id, events, end } => halo_queue::end(&ctx, id, events, end).await,
            Op::Expire { id } => halo_queue::expire(&ctx, id),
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
            named(right)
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

fn named(right: Right) -> &'static str {
    match right {
        Right::Shell => "shell",
        Right::Screen => "screen",
        Right::Input => "input",
    }
}

fn admitted(ctx: &ExecCtx, node: &[u8], right: Right) -> Result<(), Error> {
    let requester = ctx.env().sending_program()?;
    if requester != HARNESS {
        return Err(unauthorized(format!(
            "a workspace call is made by {HARNESS}, not {requester}"
        )));
    }
    let agent = ctx.sender_account()?;
    let given = (allowed(ctx, node)?.into_iter())
        .find(|allowed| allowed.agent == agent)
        .map(|allowed| allowed.rights)
        .unwrap_or_default();
    match given.contains(&right) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {agent} may not use {} on node {}: its owner, account {}, has not given it that right there",
            named(right),
            abi::hex(node),
            owner_of(ctx, node)?
        ))),
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let call = |title: String, id: u64| (title, vec![field("call", Value::count(id))]);
    let (title, fields) = match op {
        Op::Call { .. } => ("Make a tool call on a node".to_owned(), Vec::new()),
        Op::Allow { agents, .. } => (
            format!("Let {} agents call on this node", agents.len()),
            vec![field("agents", Value::count(agents.len() as u64))],
        ),
        Op::Answer { id, .. } => call(format!("Answer call {id}"), *id),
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
