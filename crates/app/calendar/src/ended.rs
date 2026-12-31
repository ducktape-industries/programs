//! When a time of an event is over, asked in one place by all who say so: how a link into calendar stands,
//! what ends a wait there, and what is announced. What people come to is over with its end; the work of agents
//! once each of them said something, or nothing came of it; and what is due with its mark or its thing. The run
//! that is booked for an event's next moment comes at an end too, and whoever changes an event says here which
//! of its times that ended.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use store::ends::WaitEnd;
use subscriber_trait::{Announcement, lineage};

use crate::due::Seated;
use crate::shown::Seen;
use crate::state::{ABOUT, Asked, CAME, DONE, DUE, of_time, seats};
use crate::times::{Occasion, Timed, of_moment};
use crate::{AT_ONCE, Time, said, talked, telling};

/// Whether only what its agents do ends it: nobody else is there, or it says no end.
fn waits_for_work(one: &Occasion, seats: &[Seated]) -> bool {
    let works = |(_, seat): &Seated| seat.work().is_some();
    seats.iter().any(works) && (seats.iter().all(works) || one.has_no_end())
}

/// The moment (Unix ms) at which a time is over by itself.
pub(crate) fn by_itself(event: &Timed, one: &Occasion, seats: &[Seated]) -> Option<i64> {
    let comes_to_an_end = !event.row.is_due && !waits_for_work(one, seats);
    comes_to_an_end.then_some(one.span.to)
}

/// Whether each agent said something at a time or nothing came of it. One that wasn't asked as the time came
/// won't be any more.
fn is_all_done(
    ctx: &QueryCtx,
    event: &Timed,
    one: &Occasion,
    seats: &[Seated],
) -> Result<bool, Error> {
    let (id, rule, n) = of_time(event.id, one.time);
    for (agent, _) in seats.iter().filter(|(_, seat)| seat.work().is_some()) {
        let is_done = match CAME.get(ctx, &(id, rule, n, *agent))? {
            Some(came) => came.said.is_some() || came.ended.is_some(),
            None => one.span.from < of_moment(event.row.looked),
        };
        if !is_done {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn is_over(
    ctx: &QueryCtx,
    seen: &mut Seen,
    event: &Timed,
    one: &Occasion,
    seats: &[Seated],
) -> Result<bool, Error> {
    if !one.is_on() {
        return Ok(true);
    }
    if let Some(due) = seen.due(ctx, event, one)? {
        return Ok(due.stands.read().is_some_and(|stage| stage.is_over()));
    }
    let now = of_moment(ctx.env().time);
    match by_itself(event, one, seats) {
        Some(end) => Ok(end <= now),
        None if one.span.from > now => Ok(false),
        None => Ok(talked::is_over(event, one) || is_all_done(ctx, event, one, seats)?),
    }
}

/// The first time of something due that isn't done.
pub(crate) fn first_not_done(ctx: &QueryCtx, event: &Timed) -> Result<Option<Time>, Error> {
    let done = DONE.scan(ctx, DONE.prefix_of(&event.id))?.into_iter();
    let done: BTreeSet<Time> = done.map(|((_, rule, n), _)| Time { rule, n }).collect();
    let is_open = |one: &Occasion| one.is_on() && !done.contains(&one.time);
    let mut first = event.by_themselves(ctx)?;
    first.retain(is_open);
    let goes_until = event.row.off.map_or(i64::MAX, |off| of_moment(off.at));
    for pattern in &event.patterns {
        let times = pattern.since(i64::MIN);
        let times = times.take_while(|(_, span)| span.from < goes_until);
        for (time, _) in times.filter(|(time, _)| !done.contains(time)) {
            let one = event.occasion(ctx, time)?;
            if let Some(one) = one.filter(|one| is_open(one) && !one.is_moved()) {
                first.push(one);
                break;
            }
        }
    }
    let first = first.into_iter().min_by_key(|one| one.span.from);
    Ok(first.map(|one| one.time))
}

/// Whether nothing of an event is to come any more, by the time that stands for all of it.
fn is_all_over(ctx: &QueryCtx, event: &Timed, nearest: &Occasion) -> Result<bool, Error> {
    if event.row.off.is_some() {
        return Ok(true);
    }
    if event.row.is_due && !event.is_single() {
        return Ok(first_not_done(ctx, event)?.is_none());
    }
    is_over(
        ctx,
        &mut Seen::default(),
        event,
        nearest,
        &seats(ctx, event.id)?,
    )
}

/// What ends a wait at an event, or at one time of it. Nothing does at an event that goes on without an end:
/// whoever waits names the time they mean.
pub(crate) fn of_a_wait(
    ctx: &QueryCtx,
    event: &Timed,
    one: &Occasion,
    is_of_a_time: bool,
) -> Result<Option<WaitEnd>, Error> {
    if !is_of_a_time && event.is_endless() {
        return Ok(None);
    }
    let is_over = match is_of_a_time {
        true => is_over(
            ctx,
            &mut Seen::default(),
            event,
            one,
            &seats(ctx, event.id)?,
        )?,
        false => is_all_over(ctx, event, one)?,
    };
    let called = said::called(event, Some(one).filter(|_| is_of_a_time));
    let takes_place = one.is_on() && (is_of_a_time || event.row.off.is_none());
    Ok(Some(match (is_over, takes_place) {
        (false, _) => WaitEnd::Comes,
        (true, true) => WaitEnd::Came {
            text: format!("{called} is over"),
        },
        (true, false) => WaitEnd::Came {
            text: format!("{called} takes place no more"),
        },
    }))
}

/// When a time is over at the latest if nobody does anything about it: with its end, or as work that nobody is
/// asked for any more.
fn passes_at(event: &Timed, one: &Occasion, seats: &[Seated]) -> i64 {
    by_itself(event, one, seats).unwrap_or(one.span.from)
}

/// Whether a time came to pass since a moment (Unix ms) where it stood already.
fn has_passed(event: &Timed, one: &Occasion, seats: &[Seated], since: i64) -> bool {
    let at = passes_at(event, one, seats);
    let now = of_moment(event.row.looked);
    at > since && at <= now && of_moment(one.put(&event.row)) <= at
}

/// Says that the time its agents were asked for last is over, once it is. Answers whether it did.
pub(crate) fn of_the_work(
    ctx: &ExecCtx,
    event: &mut Timed,
    seats: &[Seated],
) -> Result<bool, Error> {
    let Some(asked) = event.row.asked.filter(|asked| !asked.is_told) else {
        return Ok(false);
    };
    let one = event.occasion(ctx, asked.time)?.filter(Occasion::is_on);
    let Some(one) = one else {
        return Ok(false);
    };
    let is_over = is_over(ctx, &mut Seen::default(), event, &one, seats)?;
    if is_over {
        event.row.asked = Some(Asked {
            is_told: true,
            ..asked
        });
        telling::over(ctx, event, one.time);
    }
    Ok(is_over)
}

/// The agents of an event are asked for a later time by now, so their work at `before` is over whatever came
/// of it.
pub(crate) fn goes_on(
    ctx: &ExecCtx,
    event: &Timed,
    before: Time,
    seats: &[Seated],
) -> Result<(), Error> {
    let one = event.occasion(ctx, before)?.filter(Occasion::is_on);
    if let Some(one) = one.filter(|one| by_itself(event, one, seats).is_none()) {
        telling::over(ctx, event, one.time);
    }
    Ok(())
}

/// Says of each time that came to its end since a moment (Unix ms) that it is over.
pub(crate) fn since(
    ctx: &ExecCtx,
    event: &mut Timed,
    seats: &[Seated],
    since: i64,
) -> Result<(), Error> {
    let asked = event.row.asked.map(|asked| asked.time);
    of_the_work(ctx, event, seats)?;
    if event.row.is_due {
        return Ok(());
    }
    let now = of_moment(event.row.looked);
    let times = event.by_rule(ctx, since, now.saturating_add(1));
    let mut times = times.collect::<Result<Vec<_>, _>>()?;
    times.extend(event.elsewhere(ctx)?);
    times.retain(|one| Some(one.time) != asked && one.is_on());
    for one in times {
        let is_over = has_passed(event, &one, seats, since)
            && is_over(ctx, &mut Seen::default(), event, &one, seats)?;
        if is_over {
            telling::over(ctx, event, one.time);
        }
    }
    Ok(())
}

/// Those of an event's times that aren't over.
pub(crate) fn still_on(
    ctx: &QueryCtx,
    event: &Timed,
    times: Vec<Occasion>,
) -> Result<Vec<Time>, Error> {
    let seats = seats(ctx, event.id)?;
    let mut seen = Seen::default();
    let mut still = Vec::new();
    for one in times {
        if !is_over(ctx, &mut seen, event, &one, &seats)? {
            still.push(one.time);
        }
    }
    Ok(still)
}

/// The times of an event that aren't over, as many as are looked through once all of it is changed.
pub(crate) fn to_come(ctx: &QueryCtx, event: &Timed) -> Result<Vec<Time>, Error> {
    let from = match event.is_single() {
        true => i64::MIN,
        false => of_moment(ctx.env().time),
    };
    let by_rule = event.by_rule(ctx, from, i64::MAX).take(AT_ONCE);
    let mut times = by_rule.collect::<Result<Vec<_>, _>>()?;
    times.extend(event.elsewhere(ctx)?);
    still_on(ctx, event, times)
}

/// Says of the times that were to come before an event was changed which of them the change ended: they take
/// place no more, or stand in the past now. Those that `since` tells of are left to it.
pub(crate) fn by_a_change(
    ctx: &ExecCtx,
    event: &Timed,
    were_to_come: Vec<Time>,
    by: AccountNumber,
) -> Result<(), Error> {
    let seats = seats(ctx, event.id)?;
    let looked = of_moment(event.row.looked);
    let mut now = event.clone();
    now.row.looked = ctx.env().time;
    let mut seen = Seen::default();
    for time in were_to_come {
        let Some(one) = now.occasion(ctx, time)?.filter(Occasion::is_on) else {
            telling::no_more(ctx, &now, time, by);
            continue;
        };
        let is_told_later = !now.row.is_due && has_passed(&now, &one, &seats, looked);
        if !is_told_later && is_over(ctx, &mut seen, &now, &one, &seats)? {
            telling::over(ctx, &now, time);
        }
    }
    Ok(())
}

/// Something came to its end where a thing says so: what was due with that thing is over, if the thing is.
pub(crate) fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    if !activity.settles && !activity.closed {
        return Ok(());
    }
    let above = activity.addresses.iter().filter_map(|at| lineage(at));
    let things: BTreeSet<String> = above.flatten().collect();
    let mut seen = Seen::default();
    for thing in things {
        for (_, _, _, id) in ABOUT.scan(ctx, ABOUT.prefix_of(&(thing.clone(), DUE)))? {
            let Some(event) = Timed::find(ctx, id)?.filter(Timed::is_single) else {
                continue;
            };
            let one = event.occasion(ctx, event.only_time()?)?;
            let Some(one) = one.filter(Occasion::is_on) else {
                continue;
            };
            if is_over(ctx, &mut seen, &event, &one, &[])? {
                telling::over(ctx, &event, one.time);
            }
        }
    }
    Ok(())
}
