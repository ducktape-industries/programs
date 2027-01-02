//! Where an answer is heard as it forms and who may hear it, both read off the open call's own row:
//! the node it is named to, its turn, and whom its ask lets hear (`x-harness-forming`). A call that
//! ended, moved to another node or is asked again is heard under its old turn by nobody new.
use abi::{ProgramId, Scheme};
use model_wire::forming::{Forming, Hears};

use super::*;
use crate::feed::{Hearing, LiveFeed};

fn hears(call: &Call) -> Result<Hears, Error> {
    Ok(Forming::of(&ask_of(call)?.head.headers).hears)
}

pub(super) fn turn_of(ctx: &QueryCtx, call: u64) -> Result<Option<u64>, Error> {
    let assigned = ASSIGNMENTS.get(ctx, &call)?.and_then(AttemptState::active);
    Ok(assigned.map(|assignment| assignment.attempt.turn))
}

fn heard_at(ctx: &QueryCtx, open: OpenCall) -> Result<Option<LiveFeed>, Error> {
    let Some(turn) = turn_of(ctx, open.id)? else {
        return Ok(None);
    };
    let call = open_call(ctx, open.id)?;
    if hears(&call)? == Hears::Nobody {
        return Ok(None);
    }
    let hearing = Hearing {
        call: open.id,
        turn,
        since: open.since,
    };
    Ok(Some(LiveFeed {
        lane: feed::lane(&ctx.env().program),
        node: call.node,
        ask: abi::encode(&hearing),
    }))
}

pub(super) fn live_feed(
    ctx: &QueryCtx,
    requester: &ProgramId,
    delivery: &Delivery,
) -> Result<Option<LiveFeed>, Error> {
    let page = PageRequest::first(u64::from(MAX_PAGE));
    let open = halo_queue::open_calls(ctx, requester, delivery, &page)?.items;
    let named = open.into_iter().rev().filter(|call| call.node.is_some());
    let mut feeds = named.map(|call| heard_at(ctx, call));
    feeds.find_map(Result::transpose).transpose()
}

/// The account `key` acts as, and that key's scheme.
pub(super) fn acting(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<(u64, Scheme)>, Error> {
    use identity_role::{Query as Asked, Reply as Said};
    let env = ctx.env();
    let identity = env.role(abi::role::IDENTITY)?;
    let of_key = Asked::OfKey { key: key.clone() };
    let number = match ctx.query::<Asked, Said>(identity, &of_key)? {
        Said::Number(number) => number,
        other => return Err(unexpected_reply(identity, "OfKey", &other)),
    };
    let Some(number) = number else {
        return Ok(None);
    };
    let account = match ctx.query::<Asked, Said>(identity, &Asked::Get { number })? {
        Said::Account(account) => account,
        other => return Err(unexpected_reply(identity, "Get", &other)),
    };
    let held = account.and_then(|account| {
        let held = account.keys().iter().find(|held| held.key == key);
        held.map(|held| held.scheme)
    });
    Ok(held.map(|scheme| (number, scheme)))
}

pub(super) fn may_hear(
    ctx: &QueryCtx,
    id: u64,
    turn: u64,
    node: &[u8],
    key: Vec<u8>,
) -> Result<Option<Scheme>, Error> {
    let Some(call) = halo_queue::call_of(ctx, id)? else {
        return Ok(None);
    };
    let names_it = call.node == node && turn_of(ctx, id)? == Some(turn);
    if !names_it {
        return Ok(None);
    }
    let hears = hears(&call)?;
    let hearer = acting(ctx, key)?.filter(|(account, _)| hears.admits(*account));
    Ok(hearer.map(|(_, scheme)| scheme))
}
