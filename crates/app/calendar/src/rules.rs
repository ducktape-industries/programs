//! What an event has to be before it is kept, asked in one place by everything that makes one, changes it or
//! gives it another time: who may change it, what something due can't have, and that what comes after
//! something else takes place once and never after itself.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, QueryCtx, invalid, unauthorized};

use crate::state::{LATER, SEATS, no_event, seats};
use crate::times::Timed;
use crate::{BESIDE, EventId, JOINED};

/// Refuses whoever isn't in a private event.
pub(crate) fn may_change(ctx: &QueryCtx, event: &Timed, who: AccountNumber) -> Result<(), Error> {
    let is_in_it = !event.row.is_private() || SEATS.has(ctx, &(event.id, who));
    match is_in_it {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "event {} is private, and only those in it change it",
            event.id
        ))),
    }
}

/// The events that come after one.
pub(crate) fn later(ctx: &QueryCtx, event: EventId) -> Result<Vec<EventId>, Error> {
    let later = LATER.scan(ctx, LATER.prefix_of(&event))?.into_iter();
    Ok(later.map(|(_, later)| later).collect())
}

fn is_joined(ctx: &QueryCtx, event: &Timed) -> Result<bool, Error> {
    Ok(!event.row.after.is_empty() || !later(ctx, event.id)?.is_empty())
}

fn takes_place_once(event: &Timed) -> Result<(), Error> {
    match event.is_single() && event.row.extras == 0 {
        true => Ok(()),
        false => Err(invalid(format!(
            "event {} takes place more than once, and only what takes place once comes after something or before it",
            event.id
        ))),
    }
}

/// Whether an event is as due and after ask for, whatever was just changed of it.
pub(crate) fn fits(ctx: &QueryCtx, event: &Timed) -> Result<(), Error> {
    if event.row.is_due {
        is_due_well(ctx, event)?;
    }
    if is_joined(ctx, event)? {
        takes_place_once(event)?;
        comes_after_well(ctx, event)?;
    }
    Ok(())
}

fn is_due_well(ctx: &QueryCtx, event: &Timed) -> Result<(), Error> {
    let mut stretches = event.row.stretches.iter().filter_map(|one| one.read());
    let now = stretches.next_back();
    if now.is_some_and(|now| now.when.ends.is_some()) {
        return Err(invalid(
            "something due has no end: starts is the day or the clock it is due by",
        ));
    }
    let works = seats(ctx, event.id)?;
    let works = works.iter().find(|(_, seat)| seat.work().is_some());
    match works {
        Some((agent, _)) => Err(invalid(format!(
            "agent {agent} does nothing in something due: give its work an event of its own before that day"
        ))),
        None => Ok(()),
    }
}

fn comes_after_well(ctx: &QueryCtx, event: &Timed) -> Result<(), Error> {
    let after = &event.row.after;
    if after.len() > BESIDE {
        return Err(invalid(format!(
            "an event comes after {BESIDE} others at most, and these are {}",
            after.len()
        )));
    }
    for before in after {
        let Some(before) = Timed::find(ctx, *before)? else {
            return Err(no_event(*before));
        };
        takes_place_once(&before)?;
        let others = later(ctx, before.id)?;
        let others = others.iter().filter(|other| **other != event.id);
        if others.count() >= BESIDE {
            return Err(invalid(format!(
                "{BESIDE} events come after event {} already, and that is as many as one holds back",
                before.id
            )));
        }
    }
    is_no_circle(ctx, event)
}

/// Refuses an event that would come after itself, by whatever way.
fn is_no_circle(ctx: &QueryCtx, event: &Timed) -> Result<(), Error> {
    let mut seen = BTreeSet::from([event.id]);
    let mut left = vec![event.id];
    while let Some(one) = left.pop() {
        if one != event.id && event.row.after.contains(&one) {
            return Err(invalid(format!(
                "event {one} comes after event {} already, so it can't come before it too",
                event.id
            )));
        }
        for later in later(ctx, one)? {
            if seen.insert(later) {
                left.push(later);
            }
        }
        if seen.len() > JOINED {
            return Err(invalid(format!(
                "more than {JOINED} events come after one another here, more than are looked through: join fewer"
            )));
        }
    }
    match event.row.after.contains(&event.id) {
        true => Err(invalid("an event can't come after itself")),
        false => Ok(()),
    }
}
