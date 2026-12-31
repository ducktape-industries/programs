//! When an event takes place: one time of it moved or called off, all of it from one of its times on, a time
//! beside the others, and what was due marked done. Whoever moves an event moves the work of the agents in
//! it, so each of them has to answer whoever does.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx, invalid, wrong_state};
use abi::open::Open;

use crate::state::{CAME, DONE, EVENTS, Gap, How, MOVED, Place, TimeRow, of_time, seats};
use crate::times::{Occasion, Pattern, Timed, goes_to, of_moment, unread};
use crate::{
    AT_ONCE, EventId, Moved, OUTSIDE, Stamp, Stands, Stretch, Time, When, accounts, due, ended,
    filed, links, made, rules, talked, telling,
};

fn now(ctx: &QueryCtx, by: AccountNumber) -> Stamp {
    Stamp {
        by,
        at: ctx.env().time,
    }
}

/// Refuses where an agent in the event wouldn't do its work for `by`.
fn agents_answer(ctx: &QueryCtx, event: EventId, by: AccountNumber) -> Result<(), Error> {
    for (agent, seat) in seats(ctx, event)? {
        if seat.work().is_some() {
            accounts::answers(ctx, agent, by)?;
        }
    }
    Ok(())
}

/// Whether an agent was asked for this time already.
fn has_begun(ctx: &QueryCtx, event: EventId, time: Time) -> Result<bool, Error> {
    let asked = CAME.scan(ctx, CAME.prefix_of(&(event, time.rule, time.n)))?;
    Ok(!asked.is_empty())
}

fn was_asked_for(event: EventId) -> Error {
    wrong_state(format!(
        "the agents in event {event} were asked for this time already: do_now asks them again"
    ))
}

/// Whether a time took place, so that it stands whatever comes after it: its agents were asked, it was
/// marked done, or it is past.
fn took_place(ctx: &QueryCtx, event: EventId, one: &Occasion) -> Result<bool, Error> {
    let is_past = one.span.to < of_moment(ctx.env().time);
    let is_done = DONE.has(ctx, &of_time(event, one.time));
    Ok(is_past || is_done || has_begun(ctx, event, one.time)?)
}

fn is_over(event: &Timed, occasion: &Occasion) -> Error {
    wrong_state(format!(
        "the time {}-{} of event {} is over, and what came of it stands",
        occasion.time.rule, occasion.time.n, event.id
    ))
}

/// What was changed of one time before now, for the next change to be written into.
fn row(occasion: &Occasion, how: How, now: Stamp) -> TimeRow {
    let before = occasion.row.clone().unwrap_or_default();
    TimeRow {
        changed: now,
        how,
        ..before
    }
}

fn keep_elsewhere(event: &mut Timed, time: Time, is_elsewhere: bool) {
    event.row.elsewhere.retain(|one| *one != time);
    if is_elsewhere {
        event.row.elsewhere.push(time);
    }
}

pub(crate) fn move_all(ctx: &ExecCtx, by: AccountNumber, moves: Vec<Moved>) -> Result<(), Error> {
    if moves.is_empty() || moves.len() > AT_ONCE {
        return Err(invalid(format!(
            "move takes 1 to {AT_ONCE} times, and these are {}",
            moves.len()
        )));
    }
    let named: BTreeSet<(EventId, Time)> = moves.iter().map(|to| (to.event, to.time)).collect();
    if named.len() < moves.len() {
        return Err(invalid(
            "one time is moved twice here: say once where it goes",
        ));
    }
    moves.into_iter().try_for_each(|to| move_one(ctx, by, to))
}

fn move_one(ctx: &ExecCtx, by: AccountNumber, to: Moved) -> Result<(), Error> {
    let before = Timed::get(ctx, to.event)?;
    rules::may_change(ctx, &before, by)?;
    agents_answer(ctx, to.event, by)?;
    let stood = before.time(ctx, to.time)?;
    if talked::is_over(&before, &stood) || stood.stands == Stands::NoLonger {
        return Err(is_over(&before, &stood));
    }
    if has_begun(ctx, to.event, to.time)? {
        return Err(was_asked_for(to.event));
    }
    let was_to_come = ended::still_on(ctx, &before, vec![stood.clone()])?;
    let now_ = now(ctx, by);
    let (id, time) = (to.event, to.time);
    let place = goes_to(to, before.pattern()?.when.zone.as_deref())?;
    let mut event = before.clone();
    let mut changed = row(&stood, How::Moved, now_);
    if before.is_single() && time.rule != OUTSIDE {
        let mut stretch = last(&before)?;
        stretch.when.starts = place.starts;
        stretch.when.ends = place.ends;
        stretch.when.zone = place.zone;
        event.row.stretches.pop();
        event.row.stretches.push(Open::from(stretch));
        event.row.stretched = now_.at;
        let event_ = Timed::of(id, event.row)?;
        filed::again(ctx, &before, &event_)?;
        event = event_;
    } else {
        if stood.is_moved() || time.rule == OUTSIDE {
            filed::take(ctx, id, &stood)?;
        }
        changed.at = Some(place);
        MOVED.put(ctx, &of_time(id, time), &changed);
        let stands = event.time(ctx, time)?;
        filed::put(ctx, id, &stands)?;
        keep_elsewhere(&mut event, time, true);
    }
    MOVED.put(ctx, &of_time(id, time), &changed);
    EVENTS.put(ctx, &id, &event.row);
    rules::fits(ctx, &event)?;
    telling::moved(ctx, &event, time, by)?;
    ended::by_a_change(ctx, &event, was_to_come, by)
}

fn last(event: &Timed) -> Result<Stretch, Error> {
    let last = event.row.stretches.last().and_then(|one| one.read());
    last.ok_or_else(|| invalid(format!("event {} has no time", event.id)))
}

/// Takes the times of an event that stand elsewhere than their rule has them, from one on that is of the
/// pattern `was`, back to where the rule has them now, or lets them go with a rule that is no more.
fn take_back_moved(
    ctx: &ExecCtx,
    event: &mut Timed,
    was: usize,
    from: Time,
    keeps_called_off: bool,
) -> Result<(), Error> {
    for ((id, rule, n), mut row) in MOVED.scan(ctx, MOVED.prefix_of(&event.id))? {
        let time = Time { rule, n };
        let mut later = event.patterns.iter().skip(was + 1);
        let is_of_a_later_one = later.any(|one| one.rule == rule && one.first <= n);
        let is_from_there = rule == from.rule && n >= from.n;
        if !is_of_a_later_one && !is_from_there {
            continue;
        }
        let Some(stands) = event.occasion(ctx, time)? else {
            continue;
        };
        if stands.is_moved() {
            filed::take(ctx, id, &stands)?;
        }
        keep_elsewhere(event, time, false);
        row.at = None;
        row.off = row.off.filter(|_| keeps_called_off);
        match row.off {
            Some(_) => MOVED.put(ctx, &(id, rule, n), &row),
            None => MOVED.remove(ctx, &(id, rule, n)),
        }
    }
    Ok(())
}

/// Answers what the first time of the new rule is called.
pub(crate) fn set_when(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    from: Time,
    when: When,
) -> Result<Time, Error> {
    let mut before = Timed::get(ctx, id)?;
    rules::may_change(ctx, &before, by)?;
    agents_answer(ctx, id, by)?;
    let when = made::told(ctx, by, when)?;
    let stood = before.time(ctx, from)?;
    if from.rule == OUTSIDE {
        return Err(invalid(
            "this is a time beside the others: move it, or name the next of its rule",
        ));
    }
    let was = before.patterns.iter().rposition(|pattern| {
        let is_named = pattern.rule == from.rule && pattern.first <= from.n;
        is_named && pattern.until.is_none_or(|until| from.n < until)
    });
    let Some(was) = was.filter(|_| stood.stands != Stands::NoLonger) else {
        return Err(is_over(&before, &stood));
    };
    let has_come = stood.span.from <= of_moment(ctx.env().time);
    if has_come && !before.is_single() {
        return Err(wrong_state(format!(
            "the time {}-{} of event {id} has begun, so it stands: name the next one",
            from.rule, from.n
        )));
    }
    let next = Stretch {
        rule: from.rule,
        first: from.n,
        when,
        until: None,
    };
    let next_reads = Pattern::read(&next).map_err(unread)?;
    let begins = next_reads.series.nth(0).map(|first| first.from);
    let begins_elsewhere = begins != Some(stood.span.from);
    let repeats = next_reads.series.rule().is_some();
    if before.is_single() && begins_elsewhere && !repeats && has_begun(ctx, id, from)? {
        return Err(was_asked_for(id));
    }
    // what took place once stands beside a pattern that begins at another moment
    let stays = before.is_single() && begins_elsewhere && repeats && took_place(ctx, id, &stood)?;
    let goes_from = Time {
        n: from.n + u32::from(stays),
        ..from
    };
    let pattern = &before.patterns[was];
    let n = from.n - pattern.first;
    let keeps_pace = !stays
        && (pattern.series.rule().is_none()
            || pattern.series.keeps_pace_with(n, &next_reads.series));
    let were_to_come = ended::to_come(ctx, &before)?;
    take_back_moved(ctx, &mut before, was, goes_from, keeps_pace)?;

    let mut now_ = before.clone();
    let next = match keeps_pace {
        true => next,
        false => {
            now_.row.rules += 1;
            Stretch {
                rule: now_.row.rules,
                first: 1,
                ..next
            }
        }
    };
    let named = Time {
        rule: next.rule,
        n: next.first,
    };
    now_.row.stretches = closed(&before, was, goes_from.n, &next)?;
    now_.row.stretches.push(Open::from(next));
    now_.row.stretched = ctx.env().time;
    now_.row.moves += 1;
    now_.row.how = How::Moved;
    let now_ = Timed::of(id, now_.row)?;
    EVENTS.put(ctx, &id, &now_.row);
    filed::again(ctx, &before, &now_)?;
    rules::fits(ctx, &now_)?;
    telling::set(ctx, &now_, by);
    telling::concerns(ctx, &now_, by)?;
    ended::by_a_change(ctx, &now_, were_to_come, by)?;
    Ok(named)
}

/// The stretches of an event before `next`, which goes on from time `from` of the one at `was`. Those whose
/// first time it takes the place of hold none from now on, and stay for as long as they have names of their
/// own: comments and links hang on these.
fn closed(
    event: &Timed,
    was: usize,
    from: u32,
    next: &Stretch,
) -> Result<Vec<Open<Stretch>>, Error> {
    let next = Pattern::read(next).map_err(unread)?;
    let mut closed = Vec::new();
    let stretches = event.row.stretches.iter().filter_map(|one| one.read());
    for (at, mut stretch) in stretches.enumerate() {
        if at >= was {
            stretch.until = Some(match at == was {
                true => from,
                false => stretch.first,
            });
        }
        let pattern = Pattern::read(&stretch).map_err(unread)?;
        if !pattern.holds_none() || !next.has_each_name_of(&pattern) {
            closed.push(Open::from(stretch));
        }
    }
    Ok(closed)
}

/// Calls off one time, or takes that back.
fn set_off(
    ctx: &ExecCtx,
    by: AccountNumber,
    event: &Timed,
    time: Time,
    is_off: bool,
) -> Result<(), Error> {
    let stood = event.time(ctx, time)?;
    let was_so = (stood.stands == Stands::CalledOff) == is_off;
    if stood.stands == Stands::NoLonger || talked::is_over(event, &stood) {
        return Err(is_over(event, &stood));
    }
    if was_so {
        return Ok(());
    }
    let how = match is_off {
        true => How::CalledOff,
        false => How::OnAgain,
    };
    let now = now(ctx, by);
    let mut row = row(&stood, how, now);
    row.off = is_off.then_some(now);
    MOVED.put(ctx, &of_time(event.id, time), &row);
    telling::moved(ctx, event, time, by)
}

/// Calls off all of an event from now on, or takes that back.
fn set_all_off(
    ctx: &ExecCtx,
    by: AccountNumber,
    before: &Timed,
    is_off: bool,
) -> Result<(), Error> {
    if before.row.off.is_some() == is_off {
        return Ok(());
    }
    let were_to_come = match is_off {
        true => ended::to_come(ctx, before)?,
        false => Vec::new(),
    };
    let mut row = before.row.clone();
    // what was to begin meanwhile didn't, and nobody is asked for it afterwards
    if let Some(off) = row.off {
        let gap = Gap {
            from: off.at,
            to: ctx.env().time,
        };
        if before.has_one_in(ctx, gap)? {
            row.gaps.push(gap);
        }
    }
    row.off = is_off.then(|| now(ctx, by));
    row.moves += 1;
    row.how = match is_off {
        true => How::CalledOff,
        false => How::OnAgain,
    };
    let now = Timed::of(before.id, row)?;
    EVENTS.put(ctx, &now.id, &now.row);
    filed::again(ctx, before, &now)?;
    telling::set(ctx, &now, by);
    telling::concerns(ctx, &now, by)?;
    ended::by_a_change(ctx, &now, were_to_come, by)
}

pub(crate) fn call_off(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    time: Option<Time>,
) -> Result<(), Error> {
    let event = Timed::get(ctx, id)?;
    rules::may_change(ctx, &event, by)?;
    match time {
        Some(time) => set_off(ctx, by, &event, time, true),
        None if event.is_single() => set_off(ctx, by, &event, event.only_time()?, true),
        None => set_all_off(ctx, by, &event, true),
    }
}

pub(crate) fn bring_back(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    time: Option<Time>,
) -> Result<(), Error> {
    let event = Timed::get(ctx, id)?;
    rules::may_change(ctx, &event, by)?;
    agents_answer(ctx, id, by)?;
    match time {
        Some(time) => set_off(ctx, by, &event, time, false),
        None if event.is_single() => set_off(ctx, by, &event, event.only_time()?, false),
        None => set_all_off(ctx, by, &event, false),
    }
}

/// Answers what the time is called that the agents are asked for.
pub(crate) async fn do_now(
    ctx: &Ctx,
    by: AccountNumber,
    id: EventId,
    time: Option<Time>,
) -> Result<Time, Error> {
    let mut event = Timed::get(ctx, id)?;
    rules::may_change(ctx, &event, by)?;
    let seats = seats(ctx, id)?;
    if seats.iter().all(|(_, seat)| seat.work().is_none()) {
        return Err(invalid(format!(
            "no agent is in event {id}, so there is nothing to have done: set_work brings one in"
        )));
    }
    agents_answer(ctx, id, by)?;
    if event.row.off.is_some() {
        return Err(wrong_state(format!(
            "event {id} was called off: bring_back takes that back"
        )));
    }
    let occasion = match time {
        Some(time) => {
            let stood = event.time(ctx, time)?;
            let has_come = due::step(&event, &stood, &seats)
                .is_some_and(|step| step <= of_moment(ctx.env().time));
            if !has_come || !stood.is_on() || talked::is_over(&event, &stood) {
                return Err(wrong_state(format!(
                    "only a time that has begun and isn't over is asked for again, and {}-{} of event {id} is none: leave time out for one of its own now",
                    time.rule, time.n
                )));
            }
            stood
        }
        None => {
            let pattern = event.pattern()?;
            let clock = pattern.series.zone().clock(of_moment(ctx.env().time));
            let zone = pattern.when.zone.clone();
            event.row.extras += 1;
            let time = Time {
                rule: OUTSIDE,
                n: event.row.extras,
            };
            let row = TimeRow {
                at: Some(Place {
                    starts: clock.strftime("%Y-%m-%d %H:%M").to_string(),
                    ends: None,
                    zone,
                }),
                off: None,
                changed: now(ctx, by),
                how: How::Moved,
            };
            MOVED.put(ctx, &of_time(id, time), &row);
            event.row.elsewhere.push(time);
            EVENTS.put(ctx, &id, &event.row);
            rules::fits(ctx, &event)?;
            let occasion = event.time(ctx, time)?;
            filed::put(ctx, id, &occasion)?;
            occasion
        }
    };
    due::ask_all(ctx, &mut event, &occasion, &seats).await?;
    EVENTS.put(ctx, &id, &event.row);
    Ok(occasion.time)
}

/// Whether a thing that ends by itself is what has to be done.
fn is_over_with_a_thing(ctx: &QueryCtx, event: &Timed) -> bool {
    let thing = event.row.with.as_deref().and_then(links::address);
    let thing = thing.filter(|_| event.is_single());
    thing.is_some_and(|thing| links::standings(ctx, [&thing]).contains_key(&thing))
}

pub(crate) fn finish(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    time: Option<Time>,
    done: bool,
) -> Result<(), Error> {
    let event = Timed::get(ctx, id)?;
    rules::may_change(ctx, &event, by)?;
    if !event.row.is_due {
        return Err(invalid(format!(
            "event {id} is nothing that has to be done by its day: edit with due makes it so"
        )));
    }
    if is_over_with_a_thing(ctx, &event) {
        return Err(wrong_state(format!(
            "event {id} is over as soon as {} is: end that one",
            event.row.with.as_deref().unwrap_or_default()
        )));
    }
    let time = match time {
        Some(time) => event.time(ctx, time)?.time,
        None if event.is_single() => event.only_time()?,
        None if done => ended::first_not_done(ctx, &event)?
            .ok_or_else(|| invalid(format!("each time of event {id} is done")))?,
        None => return Err(invalid("say in time which one isn't done after all")),
    };
    let key = of_time(id, time);
    match done {
        true => DONE.put(ctx, &key, &now(ctx, by)),
        false => DONE.remove(ctx, &key),
    }
    filed::about(ctx, Some(&event), Some(&event))?;
    telling::finished(ctx, &event, time, by, done);
    Ok(())
}
