//! What a conversation holds now (`Query::Holds`): the answers it owes first, then what it started that
//! goes on, whom it handed a turn, and what it booked. `Wakes` says the same of what will wake it by
//! number alone, for whoever only asks whether something will.
use ::program::{Error, QueryCtx};
use abi::open::Open;
use store::{PageRequest, PageRows};

use crate::sight::Sight;
use crate::state::{CALL_POSITIONS, CALLS, FRAMES};
use crate::under_way::{UNDER_WAY, UNDER_WAY_IN};
use crate::wakes;
use crate::{Booking, Holding, Op, Place, ThreadRow, WORKS_PRIVATELY, Waiter, Wake};

/// When the frame that made a call was kept.
fn made_at(ctx: &QueryCtx, thread: u64, call: &str) -> Result<Option<u64>, Error> {
    let Some((turn, _)) = CALL_POSITIONS.get(ctx, &(thread, call.to_owned()))? else {
        return Ok(None);
    };
    Ok(FRAMES.get(ctx, &(thread, turn))?.map(|frame| frame.time))
}

fn owes(ctx: &QueryCtx, row: &ThreadRow) -> Result<Vec<Holding>, Error> {
    let held = crate::owed::held_by(ctx, row.id)?.into_iter();
    let owes = held.map(|(id, record)| {
        let name = record.envelope.name.clone();
        let owed = crate::owed::told(ctx, id, record)?;
        Ok(Holding::Owes { owed, name })
    });
    owes.collect()
}

fn runs(ctx: &QueryCtx, sight: &Sight, row: &ThreadRow) -> Result<Vec<Holding>, Error> {
    let seen = sight.of_conversation(row.id);
    let mut runs = Vec::new();
    for stream in crate::threads::streams(ctx, row.id)? {
        let since = made_at(ctx, row.id, &stream.call)?;
        let is_seen = seen.sees_call(&stream.call)?;
        let call = (row.id, stream.call);
        let (words, kind) = match stream.does {
            Some(does) => (does.words, does.kind),
            None => match CALLS.get(ctx, &call)? {
                Some(made) => (made.tool, None),
                None => continue,
            },
        };
        runs.push(Holding::Runs {
            call: call.1,
            doing: match is_seen {
                true => words,
                false => WORKS_PRIVATELY.to_owned(),
            },
            kind,
            since,
        });
    }
    Ok(runs)
}

fn awaits(ctx: &QueryCtx, sight: &Sight, row: &ThreadRow) -> Result<Vec<Holding>, Error> {
    let mut awaits = Vec::new();
    for (_, ticket) in UNDER_WAY_IN.scan(ctx, UNDER_WAY_IN.prefix_of(&row.id))? {
        let Some(work) = UNDER_WAY.get(ctx, &ticket)? else {
            continue;
        };
        let since = match &work.waiter {
            Waiter::Call { thread, call, .. } => made_at(ctx, *thread, call)?,
            Waiter::Run { .. } => None,
        };
        let seen = sight.sees_waiter(&work.waiter)?;
        awaits.push(Holding::Awaits {
            program: work.program,
            about: work.about.filter(|_| seen),
            since,
        });
    }
    Ok(awaits)
}

fn note_in(ctx: &QueryCtx, booking: &Booking) -> Option<String> {
    let is_its_own = booking.target == ctx.env().program.as_str();
    let op = is_its_own.then(|| abi::decode::<Op>(&booking.payload).ok());
    match op.flatten()? {
        Op::NoteToSelf { text } => Some(crate::talks::without_sealed(&text)),
        _ => None,
    }
}

fn woken_by(ctx: &QueryCtx, sight: &Sight, wake: Wake) -> Result<Option<Holding>, Error> {
    Ok(match wake {
        Wake::Booking { entry } => {
            let booking = crate::bookings::booking(ctx, sight, entry)?;
            let time = crate::bookings::booked_for(ctx, entry)?;
            booking.map(|booking| Holding::Booked {
                entry,
                height: booking.height,
                time,
                note: note_in(ctx, &booking),
            })
        }
        Wake::Handed { taker, place, .. } => {
            Place::of_key(&place).map(|place| Holding::Handed { taker, place })
        }
        Wake::Retry { at } | Wake::RetryAfter { at, .. } => Some(Holding::AsksAgain { height: at }),
        Wake::Unseen
        | Wake::Turn
        | Wake::Calls { .. }
        | Wake::Flight
        | Wake::Stream { .. }
        | Wake::UnderWay { .. } => None,
    })
}

pub(crate) fn holds(
    ctx: &QueryCtx,
    sight: &Sight,
    id: u64,
    page: &PageRequest,
) -> Result<PageRows<Open<Holding>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("holds", id)))?;
    let row = crate::agents::thread(ctx, id)?;
    let mut held = owes(ctx, &row)?;
    held.extend(runs(ctx, sight, &row)?);
    held.extend(awaits(ctx, sight, &row)?);
    let retry = wakes::retry(ctx, id)?.into_iter().map(Ok);
    let booked = wakes::booked(ctx, &row)?;
    let handed = wakes::handed(ctx, &row)?;
    for wake in retry.chain(booked).chain(handed) {
        held.extend(woken_by(ctx, sight, wake?)?);
    }
    let in_order = (0u64..).zip(&held);
    let in_order = in_order.map(|(at, held)| (at.to_be_bytes().to_vec(), Open::of(held)));
    Ok(listing.reply(in_order).into())
}
