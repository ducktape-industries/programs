//! The workspace extension's chain side: harness's tool call for an agent on a node is queued for that
//! node's placement when the node's owner allows the agent there, whoever manages it; the
//! placement's answer, its beats and their end, or the call's expiry, answer harness.
#[cfg(test)]
mod tests;

use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, unauthorized};
use halo_queue::owner_of;
use identity_contract::AccountNumber;
use store::Map;

pub use contract::*;

const ALLOWED: Map<Vec<u8>, Vec<AccountNumber>> = Map::new("allowed/");

pub struct Workspace;

impl Program for Workspace {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] = &[ALLOWED.table()];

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
                admitted(&ctx, &node)?;
                let asked = halo_queue::Asked {
                    ask: abi::encode(&call),
                    node,
                    delivery,
                    wait,
                };
                halo_queue::request(&ctx, asked, expiring).await.map(drop)
            }
            Op::Allow { node, agents } => allow(&ctx, node, agents),
            Op::Answer { id, answer } => halo_queue::answer(&ctx, id, answer).await,
            Op::Events(events) => halo_queue::events(&ctx, events, expiring).await,
            Op::End { id, events, end } => halo_queue::end(&ctx, id, events, end).await,
            Op::Expire { id } => halo_queue::expire(&ctx, id),
        }
    }
}

fn allowed(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<AccountNumber>, Error> {
    Ok(ALLOWED.get(ctx, &node.to_vec())?.unwrap_or_default())
}

fn allow(ctx: &ExecCtx, node: Vec<u8>, mut agents: Vec<AccountNumber>) -> Result<(), Error> {
    let owner = owner_of(ctx, &node)?;
    let by_owner = ctx.sender_account()? == owner;
    if !by_owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, says who calls there",
            abi::hex(&node)
        )));
    }
    agents.sort_unstable();
    agents.dedup();
    match agents.is_empty() {
        true => ALLOWED.remove(ctx, &node),
        false => ALLOWED.put(ctx, &node, &agents),
    }
    Ok(())
}

fn admitted(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    let requester = ctx.env().sending_program()?;
    if requester != HARNESS {
        return Err(unauthorized(format!(
            "a workspace call is made by {HARNESS}, not {requester}"
        )));
    }
    let agent = ctx.sender_account()?;
    match allowed(ctx, node)?.contains(&agent) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {agent} may not call on node {}: its owner, account {}, has not allowed it there",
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
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[cfg(feature = "program")]
::program::export_awaiting!(Workspace);
