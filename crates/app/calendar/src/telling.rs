//! Whom calendar tells of what it does: whoever listens at an event's address or at a time's hears it
//! announced, each in a run of its own, so what a listener spends never undoes the act; and the people in an
//! event have it among their notices, worded in `notices`. Whoever did it is told quietly.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use identity_role::AsksAccount as _;
use notifications_trait::{Noted, Relation, Report, Strength};
use notifier_trait::{Actor, Object, Reason};
use scheduler_role::run_apart;
use subscriptions_trait::{Announced, announcement, is_heard};

use crate::announced::{
    ANSWERED, CALLED_OFF, CHANGED, DONE, MADE, MOVED, NOT_DONE, ON_AGAIN, OVER,
};
use crate::state::{ANSWERS, How, INVITED, seats};
use crate::times::{Occasion, Timed, moment};
use crate::{Address, Answer, EVENT, EventId, TIME, Time, id_of, said};

pub(crate) const INVITATION: &str = "invited";
pub(crate) const BEGINS: &str = "begins";

/// The whole link of an event or of one time of it, its network's name and salt included.
pub(crate) fn link(ctx: &QueryCtx, event: EventId, time: Option<Time>) -> Option<String> {
    let address = address(ctx, event, time)?;
    let chain = crosspond_trait::this_chain(ctx)?;
    ducklink::on_chain(&chain.authority(), &address)
}

pub(crate) fn path(event: EventId, time: Option<Time>) -> Vec<String> {
    match time {
        Some(time) => Address::Time { event, time }.path(),
        None => Address::Event(event).path(),
    }
}

/// The path of a link without its network, as notices and announcements name what they are about.
fn address(ctx: &QueryCtx, event: EventId, time: Option<Time>) -> Option<String> {
    let path = path(event, time);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::path(&ctx.env().program, &path)
}

fn announce(
    ctx: &ExecCtx,
    event: &Timed,
    time: Option<Time>,
    kind: &str,
    by: Option<AccountNumber>,
    text: String,
) {
    // one time's address stands under its event's, so whoever hears the event hears of it too
    let Some(address) = address(ctx, event.id, time) else {
        return;
    };
    let is_an_end = [DONE, CALLED_OFF, OVER].contains(&kind);
    let said = Announced {
        addresses: vec![address],
        kind: kind.to_owned(),
        by,
        text,
        settles: is_an_end,
        asks: false,
        closed: is_an_end,
        related: Vec::new(),
        event: Vec::new(),
    };
    if let Some((subscriptions, announce)) = announcement(ctx, said) {
        run_apart(ctx, subscriptions, announce);
    }
}

pub(crate) fn made(ctx: &ExecCtx, event: &Timed) {
    let text = format!("On the calendar: {}", said::title(event));
    announce(ctx, event, None, MADE, Some(event.row.made.by), text);
}

pub(crate) fn edited(ctx: &ExecCtx, event: &Timed, by: AccountNumber) {
    let text = format!("Changed: {}", said::title(event));
    announce(ctx, event, None, CHANGED, Some(by), text);
}

pub(crate) fn said(ctx: &ExecCtx, event: &Timed, by: AccountNumber, answer: Answer) {
    let answer = match answer {
        Answer::Yes => "Yes",
        Answer::Maybe => "Maybe",
        Answer::No => "No",
        _ => "An answer",
    };
    let text = format!("{answer} to {}", said::title(event));
    announce(ctx, event, None, ANSWERED, Some(by), text);
}

pub(crate) fn finished(ctx: &ExecCtx, event: &Timed, time: Time, by: AccountNumber, done: bool) {
    let title = said::title(event);
    let (kind, text) = match done {
        true => (DONE, format!("Done: {title}")),
        false => (NOT_DONE, format!("Not done after all: {title}")),
    };
    announce(ctx, event, Some(time), kind, Some(by), text);
}

fn is_listened_at(ctx: &QueryCtx, event: EventId, time: Option<Time>) -> bool {
    let address = address(ctx, event, time);
    address.is_some_and(|address| is_heard(ctx, address, None).unwrap_or(false))
}

/// A time came to its end. Only who listens at it or at its event is told, for a room that hears the whole
/// calendar wants no line as each meeting ends.
pub(crate) fn over(ctx: &ExecCtx, event: &Timed, time: Time) {
    if is_listened_at(ctx, event.id, Some(time)) || is_listened_at(ctx, event.id, None) {
        let text = format!("Over: {}", said::title(event));
        announce(ctx, event, Some(time), OVER, None, text);
    }
}

/// A time was to come and doesn't, now that all of its event is otherwise. Whoever listens at the event heard
/// of that already.
pub(crate) fn no_more(ctx: &ExecCtx, event: &Timed, time: Time, by: AccountNumber) {
    if is_listened_at(ctx, event.id, Some(time)) {
        let text = format!("No longer takes place then: {}", said::title(event));
        announce(ctx, event, Some(time), OVER, Some(by), text);
    }
}

pub(crate) fn word(how: How) -> &'static str {
    match how {
        How::CalledOff => CALLED_OFF,
        How::OnAgain => ON_AGAIN,
        _ => MOVED,
    }
}

/// All of an event takes place otherwise by now, was called off or is on again.
pub(crate) fn set(ctx: &ExecCtx, event: &Timed, by: AccountNumber) {
    let how = event.row.how;
    let title = said::title(event);
    let text = match how {
        How::CalledOff => format!("Called off: {title}"),
        How::OnAgain => format!("On again: {title}"),
        _ => format!("Moved: {title}"),
    };
    announce(ctx, event, None, word(how), Some(by), text);
}

/// One time of an event was moved, called off or brought back.
pub(crate) fn moved(
    ctx: &ExecCtx,
    event: &Timed,
    time: Time,
    by: AccountNumber,
) -> Result<(), Error> {
    let one = event.time(ctx, time)?;
    let Some(row) = &one.row else {
        return Ok(());
    };
    let title = said::title(event);
    let when = said::when(&one);
    let text = match row.how {
        How::CalledOff => format!("Called off: {title}, {when}"),
        How::OnAgain => format!("On again: {title}, {when}"),
        _ => format!("Moved to {when}: {title}"),
    };
    announce(ctx, event, Some(time), word(row.how), Some(by), text);
    let detail = row.changed.at;
    report_time(ctx, event, &one, Actor::Account(by), word(row.how), detail)
}

/// The people of a meeting are told that it begins.
pub(crate) fn begins(ctx: &ExecCtx, event: &Timed, one: &Occasion) -> Result<(), Error> {
    let me = Actor::Program(ctx.env().program.clone());
    report_time(ctx, event, one, me, BEGINS, moment(one.span.from))
}

fn relation(recipient: AccountNumber, word: &str, detail: u64, actor: &Actor) -> Noted {
    let is_theirs = *actor == Actor::Account(recipient);
    let strength = match is_theirs {
        true => Strength::Quiet,
        false => Strength::Alert,
    };
    let relation = Relation {
        recipient,
        reason: Reason::Defined(word.to_owned()),
        detail: abi::encode(&detail),
    };
    relation.noted(Some(strength))
}

fn report(
    ctx: &ExecCtx,
    kind: &str,
    id: String,
    actor: Actor,
    relations: Vec<Noted>,
) -> Result<(), Error> {
    let object = Object::new(kind, id)?;
    let report = Report {
        object,
        actor,
        relations,
    };
    notifications_trait::try_report(ctx, vec![report]);
    Ok(())
}

/// Tells the people in an event of one time of it, those who don't come to it aside.
fn report_time(
    ctx: &ExecCtx,
    event: &Timed,
    one: &Occasion,
    actor: Actor,
    word: &str,
    detail: u64,
) -> Result<(), Error> {
    let mut relations = Vec::new();
    for (person, seat) in seats(ctx, event.id)? {
        let key = (event.id, one.time.rule, one.time.n, person);
        let answer = ANSWERS.get(ctx, &key)?.or(seat.answer);
        let doesnt_come = answer == Some(Answer::No);
        if seat.work().is_some() || doesnt_come || ctx.is_an_agent(person)? {
            continue;
        }
        relations.push(relation(person, word, detail, &actor));
    }
    report(ctx, TIME, id_of(event.id, one.time), actor, relations)
}

/// Whom an event concerns as a whole by now: who is asked in and hasn't answered, and who was in it as it
/// moved or was called off.
pub(crate) fn concerns(ctx: &ExecCtx, event: &Timed, by: AccountNumber) -> Result<(), Error> {
    let actor = Actor::Account(by);
    let mut relations = Vec::new();
    for (person, seat) in seats(ctx, event.id)? {
        if seat.work().is_some() {
            continue;
        }
        let was_there = event.row.moves > seat.moves;
        if was_there {
            let detail = u64::from(event.row.moves);
            relations.push(relation(person, word(event.row.how), detail, &actor));
        } else if INVITED.has(ctx, &(person, event.id)) {
            relations.push(relation(person, INVITATION, seat.since, &actor));
        }
    }
    report(ctx, EVENT, event.id.to_string(), actor, relations)
}

/// Somebody answered, so nothing waits for them.
pub(crate) fn answered(ctx: &ExecCtx, event: &Timed, by: AccountNumber) -> Result<(), Error> {
    concerns(ctx, event, by)
}
