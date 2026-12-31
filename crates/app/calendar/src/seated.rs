//! Who is in an event: people brought in and asked whether they come, agents with what each does there, and
//! whoever goes out again.
use ::program::{AccountNumber, Error, ExecCtx, invalid, not_found};
use abi::open::Open;

use crate::state::{ANSWERS, EVENTS, EVERYONE, INVITED, SEATS, SeatRow, seats};
use crate::times::Timed;
use crate::{Answer, EventId, Time, Work, accounts, filed, keys, rules, talked, telling};

fn count(ctx: &ExecCtx, event: &mut Timed) -> Result<(), Error> {
    event.row.in_it = seats(ctx, event.id)?.len() as u32;
    EVENTS.put(ctx, &event.id, &event.row);
    Ok(())
}

/// Puts those who came in on the days of the event, which was everyone's while nobody was in it.
fn came_in(ctx: &ExecCtx, event: &mut Timed, who: &[AccountNumber]) -> Result<(), Error> {
    if event.row.in_it == 0 {
        filed::went_out(ctx, event, &[EVERYONE])?;
    }
    filed::came_in(ctx, event, who)?;
    count(ctx, event)
}

fn people(ctx: &ExecCtx, event: EventId) -> Result<Vec<AccountNumber>, Error> {
    let seats = seats(ctx, event)?.into_iter();
    let people = seats.filter(|(_, seat)| seat.work().is_none());
    Ok(people.map(|(account, _)| account).collect())
}

pub(crate) fn add_people(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    mut who: Vec<AccountNumber>,
) -> Result<(), Error> {
    let mut event = Timed::get(ctx, id)?;
    rules::may_change(ctx, &event, by)?;
    who.sort_unstable();
    who.dedup();
    who.retain(|person| !SEATS.has(ctx, &(id, *person)));
    if who.is_empty() {
        return Ok(());
    }
    for person in &who {
        accounts::is_a_person(ctx, *person)?;
        let is_theirs = *person == by;
        let seat = SeatRow {
            by,
            since: ctx.env().time,
            moves: event.row.moves,
            answer: is_theirs.then_some(Answer::Yes),
            work: None,
        };
        SEATS.put(ctx, &(id, *person), &seat);
        if !is_theirs {
            INVITED.insert(ctx, &(*person, id));
        }
    }
    came_in(ctx, &mut event, &who)?;
    if event.row.is_private() {
        keys::opened_by(ctx, id, people(ctx, id)?)?;
    }
    for person in &who {
        talked::joined(ctx, &event, *person);
    }
    telling::edited(ctx, &event, by);
    telling::concerns(ctx, &event, by)
}

pub(crate) fn take_out(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    who: AccountNumber,
) -> Result<(), Error> {
    let mut event = Timed::get(ctx, id)?;
    rules::may_change(ctx, &event, by)?;
    if !SEATS.has(ctx, &(id, who)) {
        return Err(not_found(format!("account {who} isn't in event {id}")));
    }
    let is_the_last = event.row.in_it == 1;
    if is_the_last && event.row.is_private() {
        return Err(invalid(
            "nobody could open it without the last one in it: call it off instead",
        ));
    }
    SEATS.remove(ctx, &(id, who));
    INVITED.remove(ctx, &(who, id));
    filed::went_out(ctx, &event, &[who])?;
    count(ctx, &mut event)?;
    if is_the_last {
        filed::came_in(ctx, &event, &[EVERYONE])?;
    }
    if event.row.is_private() {
        keys::opened_by(ctx, id, people(ctx, id)?)?;
    }
    talked::left(ctx, &event, who);
    telling::edited(ctx, &event, by);
    telling::concerns(ctx, &event, by)
}

pub(crate) fn set_work(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    agent: AccountNumber,
    work: String,
) -> Result<(), Error> {
    let mut event = Timed::get(ctx, id)?;
    if event.row.is_private() {
        return Err(invalid(format!(
            "event {id} is private, and no agent can be in it: it opens nothing encrypted"
        )));
    }
    accounts::answers(ctx, agent, by)?;
    let does = work.trim().to_owned();
    if does.is_empty() {
        return Err(invalid(
            "an agent's work is what it is asked, and this is empty: take_out has it do nothing more",
        ));
    }
    let before = SEATS.get(ctx, &(id, agent))?;
    let seat = SeatRow {
        by: before.as_ref().map_or(by, |seat| seat.by),
        since: match &before {
            Some(seat) => seat.since,
            None => ctx.env().time,
        },
        moves: event.row.moves,
        answer: None,
        work: Some(Open::from(Work { does, by })),
    };
    SEATS.put(ctx, &(id, agent), &seat);
    if before.is_none() {
        came_in(ctx, &mut event, &[agent])?;
    }
    rules::fits(ctx, &event)?;
    talked::whose_changed(ctx, &event);
    telling::edited(ctx, &event, by);
    Ok(())
}

pub(crate) fn answer(
    ctx: &ExecCtx,
    by: AccountNumber,
    id: EventId,
    time: Option<Time>,
    answer: Answer,
) -> Result<(), Error> {
    let event = Timed::get(ctx, id)?;
    if let Answer::Other(_) = answer {
        return Err(invalid("an answer is yes, maybe or no"));
    }
    let key = (id, by);
    let Some(mut seat) = SEATS.get(ctx, &key)? else {
        return Err(invalid(format!("you aren't in event {id}")));
    };
    match time.filter(|_| !event.is_single()) {
        Some(time) => {
            event.time(ctx, time)?;
            ANSWERS.put(ctx, &(id, time.rule, time.n, by), &answer);
        }
        None => {
            seat.answer = Some(answer);
            SEATS.put(ctx, &key, &seat);
            INVITED.remove(ctx, &(by, id));
            telling::answered(ctx, &event, by)?;
        }
    }
    telling::said(ctx, &event, by, answer);
    Ok(())
}
