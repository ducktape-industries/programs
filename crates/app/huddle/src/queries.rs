//! One function per [`Query`](crate::Query), each named by [`Huddle::query`](crate::Huddle)'s
//! match and each a bounded read of the tables in `state.rs`.
use ::program::{Error, QueryCtx, corrupt};
use identity_contract::CallsAccount as _;
use store::progress::{Over, Progress, StageMark, Tone};

use crate::rules::{asking, knocks, standing, waiting};
use crate::state::{CALLS, HERE, MINE, PLACES, PUBLIC, spot};
use crate::{Asking, Call, Door, Knocking, Listed, Place, Placed};

/// The most of an account's calls, newest first, a list reads.
const NEWEST: u64 = 32;
const PUBLIC_LISTED: u64 = 20;
const GREEN: [u8; 3] = [0x5b, 0xd1, 0x6b];

pub(crate) fn call(ctx: &QueryCtx, id: &str) -> Result<Option<Call>, Error> {
    CALLS.get(ctx, &id.to_owned())
}

pub(crate) fn mine(ctx: &QueryCtx, account: u64) -> Result<Vec<Listed>, Error> {
    listed(ctx, account, |_, call| Ok(!call.over()))
}

pub(crate) fn ringing(ctx: &QueryCtx, account: u64) -> Result<Vec<Listed>, Error> {
    listed(ctx, account, |id, _| {
        Ok(asking(ctx, id, account)? == Some(Asking::Ring))
    })
}

pub(crate) fn knocks_at(ctx: &QueryCtx, id: &str) -> Result<Option<Vec<Knocking>>, Error> {
    if !CALLS.has(ctx, &id.to_owned()) {
        return Ok(None);
    }
    let mut knocking = Vec::new();
    for knocker in knocks(ctx, id)? {
        knocking.push(Knocking {
            account: knocker.account,
            standing: standing(ctx, id, &knocker)?,
        });
    }
    Ok(Some(knocking))
}

pub(crate) fn doors(ctx: &QueryCtx, account: u64) -> Result<Vec<Door>, Error> {
    let mut doors = Vec::new();
    for Listed { id, call } in listed(ctx, account, |_, call| Ok(call.joined.contains(&account)))? {
        if call.ended.is_some() {
            continue;
        }
        let waiting = waiting(ctx, &id)?;
        if !waiting.is_empty() {
            doors.push(Door { call: id, waiting });
        }
    }
    Ok(doors)
}

pub(crate) fn let_in(ctx: &QueryCtx, account: u64) -> Result<Vec<Listed>, Error> {
    listed(ctx, account, |id, call| {
        if asking(ctx, id, account)? != Some(Asking::LetIn) {
            return Ok(false);
        }
        Ok(!call.over())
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

pub(crate) fn public_room(ctx: &QueryCtx, id: &str) -> Result<Option<crate::PublicRoom>, Error> {
    let Some(title) = PUBLIC.get(ctx, &id.to_owned())? else {
        return Ok(None);
    };
    public_entry(ctx, id.to_owned(), title)
}

pub(crate) fn public_rooms(
    ctx: &QueryCtx,
    page: &store::PageRequest,
) -> Result<store::PageResponse<crate::PublicRoom>, Error> {
    let page = store::PageRequest {
        after: page.after.clone(),
        limit: Some(page.limit.unwrap_or(PUBLIC_LISTED)),
    };
    let rows = PUBLIC.range(ctx, &page)?;
    let mut items = Vec::new();
    for (id, title) in rows.items {
        if let Some(room) = public_entry(ctx, id, title)? {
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
) -> Result<Option<crate::PublicRoom>, Error> {
    let call = CALLS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(PUBLIC.prefix(), id.as_bytes(), "a public room with no call"))?;
    if call.over() {
        return Ok(None);
    }
    let participants = call.joined.len() as u64;
    Ok(Some(crate::PublicRoom {
        id,
        title,
        creator: call.caller,
        participants,
    }))
}

pub(crate) fn in_place(ctx: &QueryCtx, place: &Place) -> Result<Option<Placed>, Error> {
    let Some(id) = HERE.get(ctx, &spot(place))? else {
        return Ok(None);
    };
    let call = CALLS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(HERE.prefix(), id.as_bytes(), "a place with no call"))?;
    if call.over() {
        return Ok(None);
    }
    let joined = call.joined.len() as u64;
    Ok(Some(Placed {
        call: id,
        caller: call.caller,
        joined,
        started: call.started,
    }))
}

pub(crate) fn in_channels(ctx: &QueryCtx, channels: Vec<String>) -> Result<Vec<String>, Error> {
    let mut live = Vec::new();
    for channel in channels {
        let place = Place {
            channel,
            thread: None,
        };
        if in_place(ctx, &place)?.is_some() {
            live.push(place.channel);
        }
    }
    Ok(live)
}

pub(crate) fn held_at(ctx: &QueryCtx, id: &str) -> Result<Option<Place>, Error> {
    PLACES.get(ctx, &id.to_owned())
}

fn linked<'a>(ctx: &QueryCtx, path: &'a [String]) -> Result<Option<(&'a String, Call)>, Error> {
    let [kind, id] = path else {
        return Ok(None);
    };
    if kind != "call" {
        return Ok(None);
    }
    Ok(CALLS.get(ctx, id)?.map(|call| (id, call)))
}

pub(crate) fn progress(ctx: &QueryCtx, path: &[String]) -> Result<Option<Progress>, Error> {
    let Some((id, call)) = linked(ctx, path)? else {
        return Ok(None);
    };
    let mut names = Vec::new();
    for account in &call.joined {
        names.push(ctx.called(*account)?);
    }
    let title = PUBLIC.get(ctx, id)?.flatten();
    Ok(Some(Progress {
        title: title.unwrap_or_else(|| "Huddle".to_owned()),
        who: Some(call.caller),
        line: names.join(", "),
        stages: vec![StageMark {
            name: "On the call".to_owned(),
            icon: Some("🎧".to_owned()),
            color: Some(GREEN),
        }],
        at: 0,
        running: Some(call.started * 1000),
        over: call.ended.map(|_| Over {
            word: "Ended".to_owned(),
            tone: Tone::Quiet,
            stays: 0,
        }),
    }))
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let Some((_, call)) = linked(ctx, path)? else {
        return Ok(None);
    };
    let Some(ended) = call.ended else {
        let present = call.joined.len();
        return Ok(Some(format!("Huddle · live · {present}")));
    };
    Ok(Some(format!(
        "Huddle · ended · {}m",
        ended.saturating_sub(call.started).div_ceil(60)
    )))
}
