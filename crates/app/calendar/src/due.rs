//! What an event has done at its moments: ten minutes before a meeting its people are told and its agents
//! asked, an agent that is in it alone is asked as it begins, and what takes time is over with its end. Every
//! op that changes when something takes place or who is in it does what is due now and books a run for the
//! moment after. After a standstill of the network only the newest of the times that went by is done, for
//! nobody wants last week's work twelve times over.
use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx};
use abi::role::SCHEDULER;
use scheduler_role::{RunRefused, Schedule as _, When};

use crate::state::{Asked, Booked, CAME, CameRow, EVENTS, SeatRow, TOLD, of_time, seats};
use crate::times::{Occasion, Timed, moment, of_moment};
use crate::{BEFORE, EventId, Op, Work, accounts, ended, talked, telling};

pub(crate) type Seated = (AccountNumber, SeatRow);

/// The moment (Unix ms) at which one time has something done. Of something due nothing is.
pub(crate) fn step(event: &Timed, one: &Occasion, seats: &[Seated]) -> Option<i64> {
    if event.row.is_due {
        return None;
    }
    let has_agents = seats.iter().any(|(_, seat)| seat.work().is_some());
    let has_people = seats.iter().any(|(_, seat)| seat.work().is_none());
    match (one.is_whole_days(), has_people, has_agents) {
        (false, true, _) => Some(one.span.from - of_moment(BEFORE)),
        (_, _, true) => Some(one.span.from),
        (_, _, false) => None,
    }
}

/// The times whose moment has come since it was last looked: each that is still on, and the newest of those
/// that are not. What was put where it stands after it had begun was never to come.
fn come(ctx: &QueryCtx, event: &Timed, seats: &[Seated]) -> Result<Vec<Occasion>, Error> {
    let now = of_moment(ctx.env().time);
    let looked = of_moment(event.row.looked).min(now);
    let soon = now.saturating_add(of_moment(BEFORE) + 1);
    let by_rule = event.by_rule(ctx, looked, soon);
    let mut times = by_rule.collect::<Result<Vec<_>, _>>()?;
    let elsewhere = event.elsewhere(ctx)?.into_iter();
    times.extend(elsewhere.filter(|one| one.span.to >= looked));
    times.retain(|one| {
        let has_come = step(event, one, seats).is_some_and(|step| step <= now);
        has_come && one.is_on() && of_moment(one.put(&event.row)) <= one.span.from
    });
    let (mut on, past): (Vec<_>, Vec<_>) = times.into_iter().partition(|one| one.span.to >= now);
    on.extend(past.into_iter().max_by_key(|one| one.span.from));
    on.sort_by_key(|one| one.span.from);
    Ok(on)
}

/// The agents that were in the event as a time began and were not asked for it.
fn unasked<'a>(
    ctx: &'a QueryCtx,
    event: &'a Timed,
    one: &'a Occasion,
    seats: &'a [Seated],
) -> impl Iterator<Item = (AccountNumber, Work)> + 'a {
    let there = seats
        .iter()
        .filter(|(_, seat)| of_moment(seat.since) <= one.span.from);
    let agents = there.filter_map(|(account, seat)| Some((*account, seat.work()?)));
    agents.filter(|(agent, _)| {
        let (event, rule, n) = of_time(event.id, one.time);
        !CAME.has(ctx, &(event, rule, n, *agent))
    })
}

fn came(ctx: &ExecCtx, event: &Timed, one: &Occasion, agent: AccountNumber, ended: Option<String>) {
    let (event, rule, n) = of_time(event.id, one.time);
    let key = (event, rule, n, agent);
    let before = CAME.get(ctx, &key).ok().flatten();
    let row = CameRow {
        asked: ctx.env().time,
        times: before.map_or(0, |before| before.times) + 1,
        said: None,
        is_settled: false,
        ended,
    };
    CAME.put(ctx, &key, &row);
}

async fn ask(
    ctx: &Ctx,
    event: &Timed,
    one: &Occasion,
    agent: AccountNumber,
    work: &Work,
) -> Result<(), Error> {
    let why_not = accounts::why_not(ctx, agent, work.by)?;
    came(ctx, event, one, agent, why_not.clone());
    if why_not.is_some() {
        return Ok(());
    }
    if let Err(refused) = talked::ask(ctx, event, one, agent, &work.does).await {
        came(ctx, event, one, agent, Some(refused.message));
    }
    Ok(())
}

/// The talk of an event is at one time by now, so what was asked before takes no more posts.
fn goes_on_at(
    ctx: &ExecCtx,
    event: &mut Timed,
    one: &Occasion,
    seats: &[Seated],
) -> Result<(), Error> {
    let now = Asked {
        time: one.time,
        from: moment(one.span.from),
        is_told: false,
    };
    let before = event.row.asked.replace(now);
    EVENTS.put(ctx, &event.id, &event.row);
    if let Some(before) = before.filter(|before| before.time != one.time) {
        talked::access_changed(ctx, event.id, before.time);
        if !before.is_told {
            ended::goes_on(ctx, event, before.time, seats)?;
        }
    }
    Ok(())
}

/// Asks each agent of an event for one time of it, whatever they were asked before.
pub(crate) async fn ask_all(
    ctx: &Ctx,
    event: &mut Timed,
    one: &Occasion,
    seats: &[Seated],
) -> Result<(), Error> {
    goes_on_at(ctx, event, one, seats)?;
    for (agent, seat) in seats {
        if let Some(work) = seat.work() {
            ask(ctx, event, one, *agent, &work).await?;
        }
    }
    Ok(())
}

fn tell(ctx: &ExecCtx, event: &Timed, one: &Occasion) -> Result<(), Error> {
    let now = of_moment(ctx.env().time);
    let key = of_time(event.id, one.time);
    let from = moment(one.span.from);
    let was_told = TOLD.get(ctx, &key)? == Some(from);
    if one.is_whole_days() || one.span.to < now || was_told {
        return Ok(());
    }
    TOLD.put(ctx, &key, &from);
    // whoever was asked in or told that it moved a moment ago knows
    let was_just_put = of_moment(one.put(&event.row)) > one.span.from - of_moment(BEFORE);
    match was_just_put {
        true => Ok(()),
        false => telling::begins(ctx, event, one),
    }
}

/// Does what is due of an event now, and books the run for what comes after.
pub(crate) async fn settle(ctx: &Ctx, id: EventId) -> Result<(), Error> {
    let mut event = Timed::get(ctx, id)?;
    let seats = seats(ctx, id)?;
    for one in come(ctx, &event, &seats)? {
        tell(ctx, &event, &one)?;
        let agents: Vec<(AccountNumber, Work)> = unasked(ctx, &event, &one, &seats).collect();
        if agents.is_empty() {
            continue;
        }
        goes_on_at(ctx, &mut event, &one, &seats)?;
        for (agent, work) in agents {
            ask(ctx, &event, &one, agent, &work).await?;
        }
    }
    looked(ctx, event, &seats).await
}

async fn looked(ctx: &Ctx, mut event: Timed, seats: &[Seated]) -> Result<(), Error> {
    let now = of_moment(ctx.env().time);
    let looked = std::mem::replace(&mut event.row.looked, ctx.env().time);
    ended::since(ctx, &mut event, seats, of_moment(looked))?;
    let still = event.elsewhere(ctx)?.into_iter();
    let still = still.filter(|one| one.span.to >= now).map(|one| one.time);
    event.row.elsewhere = still.collect();
    book(ctx, &mut event, seats).await?;
    EVENTS.put(ctx, &event.id, &event.row);
    Ok(())
}

/// The next moment (Unix ms) at which something is done of an event, or one of its times is over.
fn next(ctx: &QueryCtx, event: &Timed, seats: &[Seated]) -> Result<Option<i64>, Error> {
    let now = of_moment(ctx.env().time);
    let soonest = |at: &dyn Fn(&Occasion) -> Option<i64>| {
        let next = event.soonest(ctx, now, |one| {
            at(one).filter(|at| *at > now && one.is_on())
        })?;
        Ok::<_, Error>(next.map(|(at, _)| at))
    };
    if event.row.is_due {
        return Ok(None);
    }
    let has_agents = seats.iter().any(|(_, seat)| seat.work().is_some());
    let has_people = seats.iter().any(|(_, seat)| seat.work().is_none());
    // the next one may begin before the one that is on is over, so each is looked for by itself, and
    // neither among times that never have such a moment
    let ends = match has_agents && !has_people {
        true => None,
        false => soonest(&|one| ended::by_itself(event, one, seats))?,
    };
    let begins = match has_agents || (has_people && !event.is_of_whole_days()) {
        true => soonest(&|one| step(event, one, seats))?,
        false => None,
    };
    Ok(begins.into_iter().chain(ends).min())
}

async fn book(ctx: &Ctx, event: &mut Timed, seats: &[Seated]) -> Result<(), Error> {
    let next = next(ctx, event, seats)?.map(moment);
    if event.row.booked.map(|booked| booked.at) == next {
        return Ok(());
    }
    if let Some(before) = event.row.booked.take() {
        // one that ran by now is there no more, which is as well
        let _ = ctx.cancel(before.entry).await;
    }
    let Some(at) = next else {
        return Ok(());
    };
    let id = event.id;
    let told = RunRefused::told_as(|refused| Op::NotDue {
        event: id,
        booked: at,
        refused,
    });
    let me = ctx.env().program.clone();
    let due = Op::Due {
        event: id,
        booked: at,
    };
    let entry = ctx.schedule_told(When::Time(at), me, &due, told).await?;
    event.row.booked = Some(Booked { entry, at });
    Ok(())
}

/// Whether this is the run that was booked, come to its moment, which it is no more from now on.
fn is_the_run(ctx: &ExecCtx, event: &mut Timed, booked: u64) -> bool {
    let is_it = event.row.booked.is_some_and(|run| run.at == booked);
    let has_come = booked <= ctx.env().time;
    if is_it && has_come {
        event.row.booked = None;
        EVENTS.put(ctx, &event.id, &event.row);
    }
    is_it && has_come
}

pub(crate) async fn due(ctx: &Ctx, id: EventId, booked: u64) -> Result<(), Error> {
    let Some(mut event) = Timed::find(ctx, id)? else {
        return Ok(());
    };
    match is_the_run(ctx, &mut event, booked) {
        true => settle(ctx, id).await,
        false => Ok(()),
    }
}

/// A run was refused: what it was for says why, and the next is booked.
pub(crate) async fn not_due(
    ctx: &Ctx,
    id: EventId,
    booked: u64,
    refused: RunRefused,
) -> Result<(), Error> {
    let scheduler = ctx.env().role(SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    let Some(mut event) = Timed::find(ctx, id)? else {
        return Ok(());
    };
    if !is_the_run(ctx, &mut event, booked) {
        return Ok(());
    }
    let seats = seats(ctx, id)?;
    for one in come(ctx, &event, &seats)? {
        let agents: Vec<_> = unasked(ctx, &event, &one, &seats).collect();
        for (agent, _) in agents {
            let why = refused.refusal.sentence.clone();
            came(ctx, &event, &one, agent, Some(why));
        }
    }
    looked(ctx, event, &seats).await
}
