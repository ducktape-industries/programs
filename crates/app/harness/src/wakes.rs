//! What will wake a conversation again (`Query::Wakes`): each thing harness keeps that will, a tag
//! that handed the turn to an agent that still acts included, so an empty answer says nothing will,
//! and the conversation sits until someone writes to it.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, QueryCtx};
use store::{PageRequest, PageRows};

use crate::agents::thread;
use crate::bookings::{Reach, reach};
use crate::state::{BOOKINGS, FLIGHTS, MODEL_ASKS, RETRIES, STREAMING};
use crate::under_way::{UNDER_WAY, UNDER_WAY_IN};
use crate::{Asking, Place, ThreadRow, Wake};

pub(crate) fn wakes(ctx: &QueryCtx, id: u64) -> Result<Vec<Wake>, Error> {
    let row = thread(ctx, id)?;
    let mut wakes = Vec::new();
    if row.due() {
        wakes.push(Wake::Unseen);
    }
    if row.asking != Asking::Idle {
        wakes.push(Wake::Turn);
    }
    let open = row.open_calls;
    if open > 0 {
        wakes.push(Wake::Calls { open });
    }
    if FLIGHTS.get(ctx, &id)?.is_some() || MODEL_ASKS.get(ctx, &id)?.is_some() {
        wakes.push(Wake::Flight);
    }
    if let Some(retry) = RETRIES.get(ctx, &id)? {
        wakes.push(match retry.until {
            Some(until) => Wake::RetryAfter {
                at: retry.at,
                until,
            },
            None => Wake::Retry { at: retry.at },
        });
    }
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
    for ((_, watch), _) in STREAMING.scan(ctx, STREAMING.prefix_of(&id))? {
        wakes.push(Wake::Stream { watch });
    }
    for entry in crate::bookings::ahead(ctx, row.agent)? {
        let Some(booking) = BOOKINGS.get(ctx, &entry)? else {
            continue;
        };
        let reached = reach(ctx, row.agent, booking.thread)?;
        if matches!(reached, Reach::Row(told) if told.id == id) {
            wakes.push(Wake::Booking { entry });
        }
    }
    for (place, thread, taker) in crate::posted::handed_by(ctx, row.agent)? {
        let heard_here = hearing(ctx, row.agent, &place, thread)?.is_some_and(|at| at.id == id);
        let an_answer_comes = heard_here && crate::posted::takes_turns(ctx, taker)?;
        if an_answer_comes {
            wakes.push(Wake::Handed {
                taker,
                place,
                thread,
            });
        }
    }
    Ok(wakes)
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
