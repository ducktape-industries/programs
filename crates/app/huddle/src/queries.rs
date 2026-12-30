//! One function per [`Query`](crate::Query), each named by [`Huddle::query`](crate::Huddle)'s
//! match and each a bounded read of the tables in `state.rs`.
use ::program::{Error, QueryCtx, Range, corrupt};
use abi::open::{Later, Open};
use calls_trait::{Address, Held};
use identity_contract::CallsAccount as _;
use store::drawn::PanelDrawn;
use store::progress::{Over, Progress, StageMark, Tone};
use store::{PageRequest, PageResponse, PageRows};

use crate::rules::{asking, is_a_channel, knocks, standing, waiting};
use crate::state::{CALLS, HERE, KNOCKS, MINE, PLACES, PUBLIC, spot};
use crate::{Asking, Call, Door, Knocker, Knocking, Listed, Place, Placed, Standing, Which};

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

fn on_at(ctx: &QueryCtx, place: &Place) -> Result<Option<Listed>, Error> {
    let Some(id) = HERE.get(ctx, &spot(place))? else {
        return Ok(None);
    };
    let call = CALLS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(HERE.prefix(), id.as_bytes(), "a place with no call"))?;
    Ok((!call.over()).then_some(Listed { id, call }))
}

pub(crate) fn in_place(ctx: &QueryCtx, place: &Place) -> Result<Option<Placed>, Error> {
    let on = on_at(ctx, place)?;
    Ok(on.map(|Listed { id, call }| Placed {
        call: id,
        caller: call.caller,
        joined: call.joined.len() as u64,
        started: call.started,
    }))
}

/// How a place stands for whoever shows it, none for one that is no room of chat's.
pub(crate) fn held(ctx: &QueryCtx, at: Address) -> Result<Option<Held>, Error> {
    if !is_a_channel(ctx, &at.resource)? {
        return Ok(None);
    }
    let place = Place {
        thread: at.thread(),
        channel: at.resource.id,
    };
    let on = on_at(ctx, &place)?;
    Ok(Some(Held {
        joined: on.map_or_else(Vec::new, |on| on.call.joined),
        path: place.path(),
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
