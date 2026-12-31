//! One function per [`Query`](crate::Query), each named by [`Huddle::query`](crate::Huddle)'s
//! match and each a bounded read of the tables in `state.rs`.
use ::program::{Error, QueryCtx, Range, corrupt};
use abi::open::{Later, Open};
use calls_trait::{Address, Held};
use identity_role::{CallsAccount as _, ReadingAccount as _};
use store::drawn::PanelDrawn;
use store::progress::{Over, Progress, StageMark, Tone};
use store::{PageRequest, PageResponse, PageRows};

use crate::places;
use crate::rules::{asking, knocks, may_be_in, standing, waiting};
use crate::state::{CALLS, HELD, KNOCKS, MINE, ON, PUBLIC, spot};
use crate::{Asking, Call, Door, Knocker, Knocking, Listed, Place, Placed, Standing, There, Which};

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

fn calls_page(
    ctx: &QueryCtx,
    account: u64,
    page: &PageRequest,
    scope: Vec<u8>,
) -> Result<PageResponse<Listed>, Error> {
    let listing = page.listing(ctx, scope)?;
    let whole = MINE.prefix_of(&account);
    let end = listing.after().map(<[u8]>::to_vec).or(whole.end);
    let older = Range::new(whole.start, end).reverse();
    let rows = MINE.scan(ctx, older.limit(listing.limit().saturating_add(1)))?;
    let rows = rows.into_iter().map(|row| (MINE.key(&row), row));
    listing.reply_descending(rows).try_map(|(_, _, id)| {
        let call = CALLS
            .get(ctx, &id)?
            .ok_or_else(|| corrupt(MINE.prefix(), id.as_bytes(), "an index row with no call"))?;
        Ok(Listed { id, call })
    })
}

pub(crate) fn calls_of(
    ctx: &QueryCtx,
    account: u64,
    which: Which,
    page: &PageRequest,
) -> Result<PageRows<Listed>, Error> {
    let scope = PageRequest::scope_of(&("calls", account, which));
    let open = calls_page(ctx, account, page, scope)?;
    let mut calls = PageRows {
        items: Vec::new(),
        next: open.next,
    };
    for listed in open.items {
        let asked = asking(ctx, &listed.id, account)?;
        let is_it = match which {
            Which::Open => !listed.call.over(),
            Which::Ringing => asked == Some(Asking::Ring),
            Which::LetIn => asked == Some(Asking::LetIn),
        };
        if is_it {
            calls.items.push(listed);
        }
    }
    Ok(calls)
}

pub(crate) fn doors_of(
    ctx: &QueryCtx,
    account: u64,
    page: &PageRequest,
) -> Result<PageRows<Door>, Error> {
    let scope = PageRequest::scope_of(&("doors", account));
    let open = calls_page(ctx, account, page, scope)?;
    let mut doors = PageRows {
        items: Vec::new(),
        next: open.next,
    };
    let answers = |listed: &Listed| listed.call.joined.contains(&account);
    for Listed { id, .. } in open.items.into_iter().filter(answers) {
        let waiting = waiting(ctx, &id)?;
        if !waiting.is_empty() {
            doors.items.push(Door { call: id, waiting });
        }
    }
    Ok(doors)
}

pub(crate) fn knock_of(ctx: &QueryCtx, id: &str, account: u64) -> Result<Option<Standing>, Error> {
    let Some(knock) = KNOCKS.get(ctx, &(id.to_owned(), account))? else {
        return Ok(None);
    };
    standing(ctx, id, &Knocker { account, knock }).map(Some)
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

fn on_there(ctx: &QueryCtx, at: &Address) -> Result<Option<Listed>, Error> {
    let Some(id) = ON.get(ctx, &spot(at))? else {
        return Ok(None);
    };
    let call = CALLS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(ON.prefix(), id.as_bytes(), "a thing with no call"))?;
    Ok((!call.over()).then_some(Listed { id, call }))
}

fn placed(on: Listed) -> Placed {
    Placed {
        call: on.id,
        caller: on.call.caller,
        joined: on.call.joined.len() as u64,
        started: on.call.started,
    }
}

pub(crate) fn in_place(ctx: &QueryCtx, place: &Place) -> Result<Option<Placed>, Error> {
    let Some(at) = places::address(ctx, place) else {
        return Ok(None);
    };
    Ok(on_there(ctx, &at)?.map(placed))
}

/// The address, and the call on there, where one is on or whoever asks may start one. A room is answered
/// from what huddle keeps alone, since a list of rooms asks for many at once.
fn offered(ctx: &QueryCtx, at: Address) -> Result<Option<(Address, Option<Listed>)>, Error> {
    if places::check(&at).is_err() {
        return Ok(None);
    }
    let at = places::settled(ctx, at)?;
    let on = on_there(ctx, &at)?;
    if places::place(ctx, &at).is_some() {
        return Ok(Some((at, on)));
    }
    let Some(access) = places::access(ctx, &at.resource) else {
        return Ok(None);
    };
    if !places::shows(ctx, &access)? {
        return Ok(None);
    }
    let is_held = on.is_some() || places::offers(ctx, &at, &access)?;
    Ok(is_held.then_some((at, on)))
}

pub(crate) fn held(ctx: &QueryCtx, at: Address) -> Result<Option<Held>, Error> {
    let offered = offered(ctx, at)?;
    Ok(offered.map(|(at, on)| Held {
        joined: on.map_or_else(Vec::new, |on| on.call.joined),
        path: places::path(ctx, &at),
    }))
}

fn there(ctx: &QueryCtx, at: Address, on: Option<Listed>) -> Result<There, Error> {
    let is_shown = match places::access(ctx, &at.resource) {
        Some(access) => places::shows(ctx, &access)?,
        None => false,
    };
    let label = match is_shown {
        true => places::label(ctx, &at.resource),
        false => None,
    };
    let lets_in = match (ctx.reading()?.account(), &on) {
        (None, _) => false,
        (Some(account), Some(on)) => may_be_in(ctx, &on.id, &on.call, account)?,
        (Some(account), None) => places::may_start(ctx, &at, account),
    };
    Ok(There {
        place: places::place(ctx, &at),
        at,
        label,
        on: on.map(placed),
        lets_in,
    })
}

pub(crate) fn on_at(ctx: &QueryCtx, at: Address) -> Result<Option<There>, Error> {
    let offered = offered(ctx, at)?;
    offered.map(|(at, on)| there(ctx, at, on)).transpose()
}

pub(crate) fn held_on(ctx: &QueryCtx, id: &str) -> Result<Option<There>, Error> {
    let Some(at) = HELD.get(ctx, &id.to_owned())? else {
        return Ok(None);
    };
    let at = places::settled(ctx, at)?;
    let on = on_there(ctx, &at)?;
    there(ctx, at, on).map(Some)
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
    let Some(at) = HELD.get(ctx, &id.to_owned())? else {
        return Ok(None);
    };
    Ok(places::place(ctx, &places::settled(ctx, at)?))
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
        drawn: Later(None),
    }))
}

pub(crate) fn look(ctx: &QueryCtx, progress: &Progress) -> Result<Vec<Open<PanelDrawn>>, Error> {
    let caller = progress.who.map(|account| ctx.called(account));
    let caller = caller.transpose()?;
    Ok(store::progress::look(progress, caller.as_deref()))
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
