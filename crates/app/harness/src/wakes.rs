//! What will wake a conversation again (`Query::Wakes`): each thing harness keeps that will, a tag
//! that handed the turn to an agent that still acts included, so an empty answer says nothing will,
//! and the conversation sits until someone writes to it.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{AccountNumber, Error, QueryCtx};
use store::{PageRequest, PageRows};

use crate::agents::thread;
use crate::posted::Handoff;
use crate::state::{BOOKINGS, CURRENT, MODEL_ASKS, RETRIES};
use crate::under_way::{UNDER_WAY, UNDER_WAY_IN};
use crate::{Asking, Place, ThreadRow, Wake};

pub(crate) fn wakes(ctx: &QueryCtx, id: u64) -> Result<Vec<Wake>, Error> {
    let row = thread(ctx, id)?;
    let mut wakes = going_on(ctx, &row)?;
    for wake in booked(ctx, &row)?.chain(handed(ctx, &row)?) {
        wakes.push(wake?);
    }
    Ok(wakes)
}

/// Its own turn, and what it started that did not end yet.
pub(crate) fn going_on(ctx: &QueryCtx, row: &ThreadRow) -> Result<Vec<Wake>, Error> {
    let id = row.id;
    let mut wakes = Vec::new();
    let still_to_hear = row.asking == Asking::Idle && row.held > 0;
    let unseen = row.due() || still_to_hear;
    if unseen {
        wakes.push(Wake::Unseen);
    }
    if row.asking != Asking::Idle {
        wakes.push(Wake::Turn);
    }
    let open = row.open_calls;
    if open > 0 {
        wakes.push(Wake::Calls { open });
    }
    if MODEL_ASKS.get(ctx, &id)?.is_some() {
        wakes.push(Wake::Flight);
    }
    wakes.extend(retry(ctx, id)?);
    for (_, ticket) in UNDER_WAY_IN.scan(ctx, UNDER_WAY_IN.prefix_of(&id))? {
        if let Some(under_way) = UNDER_WAY.get(ctx, &ticket)? {
            wakes.push(Wake::UnderWay {
                ticket,
                program: under_way.program,
                about: under_way.about,
                since: under_way.since,
            });
        }
    }
    for stream in crate::threads::streams(ctx, id)? {
        wakes.push(Wake::Stream {
            watch: stream.watch,
        });
    }
    Ok(wakes)
}

pub(crate) fn retry(ctx: &QueryCtx, id: u64) -> Result<Option<Wake>, Error> {
    let retry = RETRIES.get(ctx, &id)?;
    Ok(retry.map(|retry| match retry.until {
        Some(until) => Wake::RetryAfter {
            at: retry.at,
            until,
        },
        None => Wake::Retry { at: retry.at },
    }))
}

/// The runs still to come that tell this conversation what they did.
pub(crate) fn booked<'a>(
    ctx: &'a QueryCtx,
    row: &'a ThreadRow,
) -> Result<impl Iterator<Item = Result<Wake, Error>> + 'a, Error> {
    let is_current = is_current(ctx, row)?;
    let told_here = move |entry: u64| -> Result<Option<Wake>, Error> {
        let Some(booking) = BOOKINGS.get(ctx, &entry)? else {
            return Ok(None);
        };
        let reaches = crate::bookings::reaches(ctx, row, is_current, booking.thread)?;
        Ok(reaches.then_some(Wake::Booking { entry }))
    };
    let ahead = crate::bookings::ahead(ctx, row.agent)?.into_iter();
    Ok(ahead.filter_map(move |entry| told_here(entry).transpose()))
}

/// The tags that handed the turn to an agent that still acts, whose answer this conversation hears.
/// Only an agent's current conversation hears what no other of its does, so it alone asks who hears
/// each tag the agent handed on.
pub(crate) fn handed<'a>(
    ctx: &'a QueryCtx,
    row: &'a ThreadRow,
) -> Result<impl Iterator<Item = Result<Wake, Error>> + 'a, Error> {
    let handed = crate::posted::handed_by(ctx, row.agent)?;
    let bound_to = match is_current(ctx, row)? {
        true => None,
        false => {
            let places: BTreeSet<&String> = handed.iter().map(|(place, _, _)| place).collect();
            let places: Vec<String> = places.into_iter().cloned().collect();
            Some(crate::conversations::hears_in(ctx, row, &places)?)
        }
    };
    let may_be_heard_here = move |place: &str| {
        let Some(bound_to) = &bound_to else {
            return true;
        };
        Place::of_key(place).is_some_and(|place| bound_to.contains(&place.resource()))
    };
    let heard_here = move |(place, thread, taker): Handoff| -> Result<Option<Wake>, Error> {
        let heard = may_be_heard_here(&place)
            && hearing(ctx, row.agent, &place, thread)?.is_some_and(|at| at.id == row.id)
            && crate::posted::takes_turns(ctx, taker)?;
        Ok(heard.then_some(Wake::Handed {
            taker,
            place,
            thread,
        }))
    };
    Ok(handed
        .into_iter()
        .filter_map(move |handoff| heard_here(handoff).transpose()))
}

fn is_current(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    Ok(CURRENT.get(ctx, &row.agent)? == Some(row.id))
}

pub(crate) fn woken_by(
    ctx: &QueryCtx,
    id: u64,
    page: &PageRequest,
) -> Result<PageRows<Wake>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("woken-by", id)))?;
    let wakes = wakes(ctx, id)?.into_iter();
    let by_kind: BTreeMap<Vec<u8>, Wake> = wakes.map(|wake| (abi::encode(&wake), wake)).collect();
    Ok(listing.reply(by_kind).into())
}

pub(crate) fn hearing(
    ctx: &QueryCtx,
    agent: AccountNumber,
    root_key: &str,
    thread: Option<u64>,
) -> Result<Option<ThreadRow>, Error> {
    let Some(place) = Place::of_key(root_key) else {
        return Ok(None);
    };
    let places = crate::agents::places_of(&place.room(), thread)?;
    Ok(match crate::conversations::heard_at(ctx, agent, &places)? {
        Some((found, _, _)) => Some(found),
        None => crate::conversations::current(ctx, agent)?,
    })
}
