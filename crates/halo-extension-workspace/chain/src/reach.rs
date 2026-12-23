//! How far each agent reaches on a node, set by the node's owner and counted while that account owns
//! it; an open call keeps the reach it was claimed with, and ends once its agent's reach is less.
use ::program::kernel::error_from;
use ::program::{Ctx, Error, ExecCtx, QueryCtx, unauthorized};
use abi::role::halo::MAX_PAGE;
use identity_contract::AccountNumber;
use store::Map;

use crate::{Calling, PageRequest, PageResponse, Reach, Reached, held, stopping};

pub const REACHES: Map<(Vec<u8>, AccountNumber, AccountNumber), Reach> = Map::new("reach/");
pub const RUNS_AS: Map<u64, Reach> = Map::new("runs_as/");
pub(crate) const BEFORE: Map<(Vec<u8>, AccountNumber), Reach> = Map::new("reaches/");

fn nothing_opened() -> Reach {
    Reach::Confined { opened: Vec::new() }
}

pub fn reach_of(ctx: &QueryCtx, node: Vec<u8>, agent: AccountNumber) -> Result<Reach, Error> {
    let Some(owner) = halo_queue::claimed_owner(ctx, &node)? else {
        return Ok(nothing_opened());
    };
    if let Some(set) = REACHES.get(ctx, &(node.clone(), owner, agent))? {
        return Ok(set);
    }
    let before = BEFORE.get(ctx, &(node, agent))?;
    Ok(before.unwrap_or_else(nothing_opened))
}

pub fn placed_reach(
    ctx: &QueryCtx,
    call: u64,
    node: &[u8],
    agent: AccountNumber,
) -> Result<Reach, Error> {
    let program = &ctx.env().program;
    if let Some(reach) = RUNS_AS.row_of(ctx, program, &call)? {
        return Ok(reach);
    }
    let before = BEFORE.row_of(ctx, program, &(node.to_vec(), agent))?;
    Ok(before.unwrap_or_else(nothing_opened))
}

pub(crate) fn on(
    ctx: &QueryCtx,
    node: Vec<u8>,
    page: &PageRequest,
) -> Result<PageResponse<Reached>, Error> {
    let owner = halo_queue::owner_of(ctx, &node)?;
    let page = page.bounded(u64::from(MAX_PAGE));
    let set = REACHES.range_of(ctx, &(node, owner), &page)?;
    Ok(set.map(|((_, _, agent), reach)| Reached { agent, reach }))
}

pub(crate) async fn set(
    ctx: &Ctx,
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
    BEFORE.remove(ctx, &(node.clone(), agent));
    let key = (node.clone(), owner, agent);
    let now = match reach {
        Some(reach) => {
            REACHES.put(ctx, &key, &reach);
            reach
        }
        None => {
            REACHES.remove(ctx, &key);
            nothing_opened()
        }
    };
    ended_beyond(ctx, &node, agent, &now).await
}

async fn ended_beyond(
    ctx: &Ctx,
    node: &[u8],
    agent: AccountNumber,
    now: &Reach,
) -> Result<(), Error> {
    let mut page = PageRequest::first(MAX_PAGE.into());
    loop {
        let open = halo_queue::pending_calls(ctx, node, &page)?;
        for call in open.items {
            let calling: Calling = abi::decode(&call.ask).map_err(error_from)?;
            let began_with = RUNS_AS.get(ctx, &call.id)?;
            let within = began_with.is_none_or(|reach| now.includes(&reach));
            if (calling.agent != agent) | within {
                continue;
            }
            let ending = held(ctx, [call.id])?;
            let why = format!(
                "the owner of node {} took back part of how far account {agent} reaches there, so call {} ended",
                abi::hex(node),
                call.id
            );
            halo_queue::cut(ctx, call.id, why).await?;
            stopping(ctx, ending)?;
        }
        let Some(next) = open.next else {
            return Ok(());
        };
        page = PageRequest::resume(Some(next), MAX_PAGE.into());
    }
}

pub(crate) fn migrate(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let page = PageRequest::first(limit.clamp(1, u64::from(MAX_PAGE)));
    let kept = BEFORE.range(ctx, &page)?;
    for (key, reach) in kept.items {
        BEFORE.remove(ctx, &key);
        let (node, agent) = key;
        if let Some(owner) = halo_queue::claimed_owner(ctx, &node)? {
            REACHES.put(ctx, &(node, owner, agent), &reach);
        }
    }
    Ok(kept.next.is_some())
}
