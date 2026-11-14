//! One function per [`Query`](crate::Query), each named by [`Huddle::query`](crate::Huddle)'s
//! match and each a bounded read of the tables in `state.rs`, at the
//! chain's time `now` (seconds).
use ::program::{Error, QueryCtx, corrupt};

use store::PageRequest;

use crate::rules::{knocks, over, present};
use crate::state::{CALLS, HERE, KNOCKS, MINE, PLACES, PUBLIC, spot};
use crate::{Answer, Call, Door, Knocker, Knocking, Labels, Listed, Place, Placed, WAIT_SECONDS};

/// The most of an account's calls, newest first, a list reads.
// ponytail: a call that went over with no write (no one answered, or
// everyone left without Leave) keeps its row in MINE; past this many newer
// ones an open call is not listed. Prune MINE in the op that finds a call
// over if lists ever miss one.
const NEWEST: u64 = 32;
const PUBLIC_LISTED: u64 = 20;

pub(crate) fn call(ctx: &QueryCtx, id: &str) -> Result<Option<Call>, Error> {
    CALLS.get(ctx, &id.to_owned())
}

pub(crate) fn mine(ctx: &QueryCtx, account: u64, now: u64) -> Result<Vec<Listed>, Error> {
    listed(ctx, account, |id, call| Ok(!over(ctx, id, call, now)?))
}

pub(crate) fn ringing(ctx: &QueryCtx, account: u64, now: u64) -> Result<Vec<Listed>, Error> {
    listed(ctx, account, |id, call| {
        if !call.rings(account, now) {
            return Ok(false);
        }
        // let in at the door, not called: nothing rings them
        let knock = KNOCKS.get(ctx, &(id.to_owned(), account))?;
        Ok(!knock.is_some_and(|knock| knock.answer == Some(Answer::Admitted)))
    })
}

pub(crate) fn knocks_at(
    ctx: &QueryCtx,
    id: &str,
    now: u64,
) -> Result<Option<Vec<Knocking>>, Error> {
    if !CALLS.has(ctx, &id.to_owned()) {
        return Ok(None);
    }
    let knocking = knocks(ctx, id)?
        .into_iter()
        .map(|knocker| Knocking {
            account: knocker.account,
            standing: knocker.standing(now),
        })
        .collect();
    Ok(Some(knocking))
}

pub(crate) fn doors(ctx: &QueryCtx, account: u64, now: u64) -> Result<Vec<Door>, Error> {
    let mut doors = Vec::new();
    for Listed { id, call } in listed(ctx, account, |_, call| Ok(call.joined.contains(&account)))? {
        if call.ended.is_some() {
            continue;
        }
        let waiting: Vec<Knocker> = knocks(ctx, &id)?
            .into_iter()
            .filter(|knocker| knocker.waits(now))
            .collect();
        if !waiting.is_empty() {
            doors.push(Door { call: id, waiting });
        }
    }
    Ok(doors)
}

pub(crate) fn let_in(ctx: &QueryCtx, account: u64, now: u64) -> Result<Vec<Listed>, Error> {
    listed(ctx, account, |id, call| {
        // let in is asked in, from when they were let in
        let Some(invitee) = call
            .invited
            .iter()
            .find(|invitee| invitee.account == account)
        else {
            return Ok(false);
        };
        let out = call.joined.contains(&account) || call.declined.contains(&account);
        if out || now >= invitee.at + WAIT_SECONDS {
            return Ok(false);
        }
        let knock = KNOCKS.get(ctx, &(id.to_owned(), account))?;
        if !knock.is_some_and(|knock| knock.answer == Some(Answer::Admitted)) {
            return Ok(false);
        }
        Ok(!over(ctx, id, call, now)?)
    })
}

/// `account`'s newest calls that `keep` keeps.
fn listed(
    ctx: &QueryCtx,
    account: u64,
    keep: impl Fn(&str, &Call) -> Result<bool, Error>,
) -> Result<Vec<Listed>, Error> {
    let newest = MINE.prefix_of(&account).reverse().limit(NEWEST);
    let mut calls = Vec::new();
    for (_, _, id) in MINE.scan(ctx, newest)? {
        // a call is never deleted, so its index row never outlives it
        let call = CALLS
            .get(ctx, &id)?
            .ok_or_else(|| corrupt(MINE.prefix(), id.as_bytes(), "an index row with no call"))?;
        if keep(&id, &call)? {
            calls.push(Listed { id, call });
        }
    }
    Ok(calls)
}

pub(crate) fn public_room(
    ctx: &QueryCtx,
    id: &str,
    now: u64,
) -> Result<Option<crate::PublicRoom>, Error> {
    let Some(title) = PUBLIC.get(ctx, &id.to_owned())? else {
        return Ok(None);
    };
    public_entry(ctx, id.to_owned(), title, now)
}

pub(crate) fn public_rooms(
    ctx: &QueryCtx,
    page: &store::PageRequest,
    now: u64,
) -> Result<store::PageResponse<crate::PublicRoom>, Error> {
    let page = store::PageRequest {
        after: page.after.clone(),
        limit: Some(page.limit.unwrap_or(PUBLIC_LISTED)),
    };
    let rows = PUBLIC.range(ctx, &page)?;
    let mut items = Vec::new();
    for (id, title) in rows.items {
        if let Some(room) = public_entry(ctx, id, title, now)? {
            items.push(room);
        }
    }
    Ok(store::PageResponse {
        height: rows.height,
        items,
        next: rows.next,
    })
}

fn public_entry(
    ctx: &QueryCtx,
    id: String,
    title: Option<String>,
    now: u64,
) -> Result<Option<crate::PublicRoom>, Error> {
    let call = CALLS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(PUBLIC.prefix(), id.as_bytes(), "a public room with no call"))?;
    if over(ctx, &id, &call, now)? {
        return Ok(None);
    }
    let participants = present(ctx, &id, &call, now)? as u64;
    Ok(Some(crate::PublicRoom {
        id,
        title,
        creator: call.caller,
        participants,
    }))
}

pub(crate) fn in_place(ctx: &QueryCtx, place: &Place, now: u64) -> Result<Option<Placed>, Error> {
    let Some(id) = HERE.get(ctx, &spot(place))? else {
        return Ok(None);
    };
    let call = CALLS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(HERE.prefix(), id.as_bytes(), "a place with no call"))?;
    if over(ctx, &id, &call, now)? {
        return Ok(None);
    }
    let joined = present(ctx, &id, &call, now)? as u64;
    Ok(Some(Placed {
        call: id,
        caller: call.caller,
        joined,
        started: call.started,
    }))
}

pub(crate) fn in_channels(
    ctx: &QueryCtx,
    channels: Vec<String>,
    now: u64,
) -> Result<Vec<String>, Error> {
    let mut live = Vec::new();
    for channel in channels {
        let place = Place {
            channel,
            thread: None,
        };
        if in_place(ctx, &place, now)?.is_some() {
            live.push(place.channel);
        }
    }
    Ok(live)
}

pub(crate) fn held_at(ctx: &QueryCtx, id: &str) -> Result<Option<Place>, Error> {
    PLACES.get(ctx, &id.to_owned())
}

pub(crate) fn link_previews(
    ctx: &QueryCtx,
    mut paths: Vec<Vec<String>>,
    page: &PageRequest,
    now: u64,
) -> Result<Labels, Error> {
    paths.sort();
    paths.dedup();
    let page = PageRequest {
        after: page.after.clone(),
        limit: Some(page.limit.unwrap_or(1)),
    };
    let scope = abi::encode(&("link-previews", &paths));
    page.listing(ctx, scope)?.slice(&paths)?.try_map(|path| {
        let label = label(ctx, &path, now)?;
        Ok((path, label))
    })
}

fn label(ctx: &QueryCtx, path: &[String], now: u64) -> Result<Option<String>, Error> {
    let [kind, id] = path else {
        return Ok(None);
    };
    if kind != "call" {
        return Ok(None);
    }
    let Some(call) = CALLS.get(ctx, id)? else {
        return Ok(None);
    };
    if !over(ctx, id, &call, now)? {
        let present = present(ctx, id, &call, now)?;
        return Ok(Some(format!("Huddle · live · {present}")));
    }
    Ok(Some(match call.ended {
        Some(ended) => format!(
            "Huddle · ended · {}m",
            ended.saturating_sub(call.started).div_ceil(60)
        ),
        None => "Huddle · ended".to_owned(),
    }))
}
