//! What will wake a conversation again (`Query::Wakes`): each thing harness keeps that will, a tag
//! that handed the turn on included, so an empty answer says nothing will, and the conversation
//! sits until someone writes to it.
use ::program::{Error, QueryCtx};

use crate::agents::thread;
use crate::bookings::{Reach, reach};
use crate::state::{ARMED, BOOKED, BOOKINGS, FLIGHTS, MODEL_ASKS, RETRIES, STREAMING};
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
    for (_, wait) in ARMED.scan(ctx, ARMED.prefix_of(&id))? {
        wakes.push(Wake::Wait { wait });
    }
    for ((_, watch), _) in STREAMING.scan(ctx, STREAMING.prefix_of(&id))? {
        wakes.push(Wake::Stream { watch });
    }
    for (_, entry) in BOOKED.scan(ctx, BOOKED.prefix_of(&row.agent))? {
        let Some(booking) = BOOKINGS.get(ctx, &entry)? else {
            continue;
        };
        if booking.ran.is_some() {
            continue;
        }
        let reached = reach(ctx, row.agent, booking.thread)?;
        if matches!(reached, Reach::Row(told) if told.id == id) {
            wakes.push(Wake::Booking { entry });
        }
    }
    for (place, thread, taker) in crate::posted::handed_by(ctx, row.agent)? {
        if handed_back_here(ctx, &row, &place, thread)? {
            wakes.push(Wake::Handed {
                taker,
                place,
                thread,
            });
        }
    }
    Ok(wakes)
}

fn handed_back_here(
    ctx: &QueryCtx,
    row: &ThreadRow,
    root_key: &str,
    thread: Option<u64>,
) -> Result<bool, Error> {
    let Some(place) = Place::of_key(root_key) else {
        return Ok(false);
    };
    let places = crate::agents::places_of(&place.room(), thread)?;
    let hearing = match crate::conversations::heard_at(ctx, row.agent, &places)? {
        Some((found, _, _)) => Some(found),
        None => crate::conversations::current(ctx, row.agent)?,
    };
    Ok(hearing.is_some_and(|found| found.id == row.id))
}
