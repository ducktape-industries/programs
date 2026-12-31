//! What would come too early once a time moves: the events that come after it, and those after them. Each
//! goes to the first day on which what it waits for is over, at its own clock, one of a weekday to a
//! weekday; none goes earlier, and what comes before is never moved. Nothing is changed here: whoever moves
//! the time sends what it wants of this along.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use ::program::{AccountNumber, Error, QueryCtx};
use abi::open::Open;
use identity_role::ReadingAccount as _;
use recurring::{Clock, Date, DateTime, Weekday, Zone, days_from};

use crate::free::busy;
use crate::shown::Seen;
use crate::state::{Place, SEATS, seats};
use crate::times::{Occasion, Timed, goes_to, moment, of_moment, on_clock_of, placed, unread};
use crate::{AT_ONCE, EventId, JOINED, Moved, Shift, Shifted, accounts, rules};

/// As many of the people of an event as are named, and looked at for what else they have.
const PEOPLE: u64 = 10;
/// As many days as a time is moved over to find one that is late enough.
const FURTHEST: i64 = 3_700;

type Joined = (Rc<Timed>, Occasion);

/// The events that come after one, whatever is between, each after all it waits for.
fn in_order(ctx: &QueryCtx, first: EventId) -> Result<Vec<EventId>, Error> {
    let mut later: BTreeMap<EventId, Vec<EventId>> = BTreeMap::new();
    let mut left = vec![first];
    while let Some(one) = left.pop() {
        if later.contains_key(&one) || later.len() > JOINED {
            continue;
        }
        let after = rules::later(ctx, one)?;
        left.extend(&after);
        later.insert(one, after);
    }
    let mut waits: BTreeMap<EventId, usize> = later.keys().map(|one| (*one, 0)).collect();
    for one in later.values().flatten() {
        if let Some(waits) = waits.get_mut(one) {
            *waits += 1;
        }
    }
    let mut order = Vec::new();
    let mut free = vec![first];
    while let Some(one) = free.pop() {
        order.push(one);
        for next in later.get(&one).into_iter().flatten() {
            if let Some(waits) = waits.get_mut(next) {
                *waits -= 1;
                if *waits == 0 {
                    free.push(*next);
                }
            }
        }
    }
    Ok(order)
}

fn is_weekend(day: Date) -> bool {
    matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday)
}

fn days_on(clock: Clock, days: i64) -> Clock {
    match clock {
        Clock::Day(day) => Clock::Day(days_from(day, days)),
        Clock::At(at) => Clock::At(DateTime::from_parts(days_from(at.date(), days), at.time())),
    }
}

/// Where a time stands, as it is kept.
fn place(one: &Occasion) -> Place {
    let ends = (!one.has_no_end()).then(|| one.span.ends.to_string());
    Place {
        starts: one.span.starts.to_string(),
        ends,
        zone: one.zone.clone(),
    }
}

/// The same time some days on, at the same clock.
fn moved_on(one: &Occasion, days: i64) -> Result<Occasion, Error> {
    let ends = days_on(one.span.ends, days).to_string();
    let place = Place {
        starts: days_on(one.span.starts, days).to_string(),
        ends: (!one.has_no_end()).then_some(ends),
        zone: one.zone.clone(),
    };
    Ok(Occasion {
        span: placed(&place).map_err(unread)?,
        ..one.clone()
    })
}

/// The first day from its own on that a time begins no sooner than `over`.
fn late_enough(one: &Occasion, over: i64) -> Result<Occasion, Error> {
    let zone = one.zone(&Zone::utc());
    let was = one.span.starts.day();
    let day = zone.clock(over).date();
    let least = was.until(day).map_or(0, |span| i64::from(span.get_days()));
    let stays_on_weekdays = !is_weekend(was);
    for days in least.max(0)..FURTHEST.max(least + 7) {
        let there = moved_on(one, days)?;
        let is_on_a_day = !stays_on_weekdays || !is_weekend(there.span.starts.day());
        if is_on_a_day && there.moments(&zone).0 >= over {
            return Ok(there);
        }
    }
    moved_on(one, least)
}

fn people(ctx: &QueryCtx, event: EventId) -> Result<Vec<AccountNumber>, Error> {
    let first = SEATS.scan(ctx, SEATS.prefix_of(&event).limit(PEOPLE))?;
    Ok(first.into_iter().map(|((_, account), _)| account).collect())
}

/// Who of an event's people has something else at a time, the events that move with it aside.
fn has_something_else(
    ctx: &QueryCtx,
    seen: &mut Seen,
    people: &[AccountNumber],
    one: &Occasion,
) -> Result<Vec<AccountNumber>, Error> {
    if one.is_whole_days() || one.has_no_end() {
        return Ok(Vec::new());
    }
    let zone = one.zone(&Zone::utc());
    let days = one.dates();
    let there = busy(ctx, seen, people, &zone, days)?.into_iter();
    let at_once = there.filter(|(_, from, to)| *from < one.span.to && *to > one.span.from);
    let who: BTreeSet<AccountNumber> = at_once.map(|(person, _, _)| person).collect();
    Ok(who.into_iter().collect())
}

/// The first agent whose work it is and that doesn't answer whoever asks.
fn kept_by(
    ctx: &QueryCtx,
    event: EventId,
    asks: Option<AccountNumber>,
) -> Result<Option<AccountNumber>, Error> {
    let Some(asks) = asks else {
        return Ok(None);
    };
    for (agent, seat) in seats(ctx, event)? {
        if seat.work().is_some() && accounts::answers(ctx, agent, asks).is_err() {
            return Ok(Some(agent));
        }
    }
    Ok(None)
}

fn shift(
    ctx: &QueryCtx,
    seen: &mut Seen,
    (event, was): &Joined,
    goes: &Occasion,
    asked: Option<&str>,
    reader: Option<AccountNumber>,
) -> Result<Shift, Error> {
    let zone = was.zone(&Zone::utc());
    let people = people(ctx, event.id)?;
    let there = on_clock_of(place(goes), asked)?;
    Ok(Shift {
        to: Moved {
            event: event.id,
            time: was.time,
            starts: there.starts,
            ends: there.ends.filter(|_| !event.row.is_due),
            zone: asked.map(str::to_owned),
        },
        title: event.row.title(),
        starts: on_clock_of(place(was), asked)?.starts,
        from: moment(was.moments(&zone).0),
        at: moment(goes.moments(&zone).0),
        is_whole_days: was.is_whole_days(),
        busy: has_something_else(ctx, seen, &people, goes)?,
        people,
        kept_by: kept_by(ctx, event.id, reader)?,
    })
}

pub(crate) fn shifts(ctx: &QueryCtx, to: Moved) -> Result<Shifted, Error> {
    let mut seen = Seen::default();
    let event = Timed::get(ctx, to.event)?;
    let was = event.time(ctx, to.time)?;
    let asked = to.zone.clone();
    let reader = ctx.reading()?.account();
    let place = goes_to(to, event.pattern()?.when.zone.as_deref())?;
    let goes = Occasion {
        span: placed(&place).map_err(unread)?,
        ..was.clone()
    };
    let now = of_moment(ctx.env().time);
    let mut moved: BTreeMap<EventId, Occasion> = BTreeMap::from([(event.id, goes)]);
    let mut shifts: Vec<Shift> = Vec::new();
    for id in in_order(ctx, event.id)?.into_iter().skip(1) {
        let Some(joined) = seen.only(ctx, id)? else {
            continue;
        };
        let (later, one) = &joined;
        if seen.is_over(ctx, later, one)? {
            continue;
        }
        let zone = one.zone(&Zone::utc());
        let mut over = i64::MIN;
        for before in &later.row.after {
            let Some(goes) = moved.get(before) else {
                continue;
            };
            let Some((of, stands)) = seen.only(ctx, *before)? else {
                continue;
            };
            let there = Occasion {
                span: goes.span,
                ..stands
            };
            let is_past = there.span.to < now;
            let holds = !is_past && !is_done(ctx, &mut seen, &of, &there)?;
            if holds {
                over = over.max(there.moments(&zone).1);
            }
        }
        if one.moments(&zone).0 >= over {
            continue;
        }
        let goes = late_enough(one, over)?;
        shifts.push(shift(
            ctx,
            &mut seen,
            &joined,
            &goes,
            asked.as_deref(),
            reader,
        )?);
        moved.insert(id, goes);
    }
    shifts.sort_by_key(|shift| (shift.at, shift.to.event));
    // the time itself is one of those that one move takes
    let more = shifts.len() >= AT_ONCE;
    shifts.truncate(AT_ONCE - 1);
    Ok(Shifted {
        shifts: shifts.into_iter().map(Open::from).collect(),
        more,
    })
}

/// Whether it was called off or done, wherever it stands by then.
fn is_done(ctx: &QueryCtx, seen: &mut Seen, event: &Timed, one: &Occasion) -> Result<bool, Error> {
    let due = seen.due(ctx, event, one)?;
    let stage = due.and_then(|due| due.stands.read());
    Ok(!one.is_on() || stage.is_some_and(|stage| stage.is_over()))
}
