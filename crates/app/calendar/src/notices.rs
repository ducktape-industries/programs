//! What calendar's notices say, made as somebody reads one, on the clock of the zone they told; and the
//! invitations somebody hasn't answered, among all that waits for them.
use ::program::{AccountNumber, Error, QueryCtx};
use abi::open::Later;
use identity_role::CallsAccount as _;
use notifier_trait::{
    Actor, Change, Drawn, PanelClear, PanelMark, PanelRow, PanelsFor, Reason, Unanswered, Words,
};
use recurring::Zone;

use crate::announced::{CALLED_OFF, MOVED, ON_AGAIN};
use crate::state::{INVITED, SEATS, ZONES};
use crate::telling::{BEGINS, INVITATION};
use crate::times::{Occasion, Timed};
use crate::{Answer, EVENT, EventId, Op, TIME, of_id, said, telling};

/// The zone whose clock somebody goes by.
fn zone_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Zone>, Error> {
    let zone = ZONES.get(ctx, &account)?;
    Ok(zone.and_then(|zone| Zone::named(&zone).ok()))
}

fn at(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<(Timed, Occasion)>, Error> {
    let event: Option<EventId> = match kind {
        TIME => of_id(id).map(|(event, _)| event),
        EVENT => id.parse().ok(),
        _ => None,
    };
    let Some(event) = event else {
        return Ok(None);
    };
    let Some(event) = Timed::find(ctx, event)? else {
        return Ok(None);
    };
    let one = match of_id(id).filter(|_| kind == TIME) {
        Some((_, time)) => event.occasion(ctx, time)?,
        None => event.nearest(ctx)?,
    };
    Ok(one.map(|one| (event, one)))
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
    let object = &change.source.object;
    let Some((event, one)) = at(ctx, object.kind(), object.id())? else {
        return Ok(None);
    };
    let Reason::Defined(word) = &change.reason else {
        return Ok(None);
    };
    let when = said::when_for(&one, zone_of(ctx, change.recipient)?.as_ref());
    let who = match change.actor {
        Actor::Account(account) => ctx.called(account)?,
        _ => String::new(),
    };
    let repeats = match event.repeats() && object.kind() == EVENT {
        true => ", and again after that",
        false => "",
    };
    let body = match word.as_str() {
        INVITATION => format!("{who} asks you to come: {when}{repeats}"),
        MOVED => format!("{who} moved it to {when}{repeats}"),
        CALLED_OFF if object.kind() == EVENT => format!("{who} called it off"),
        CALLED_OFF => format!("{who} called it off: {when}"),
        ON_AGAIN => format!("{who} has it take place after all: {when}{repeats}"),
        BEGINS => format!("Begins: {when}"),
        _ => return Ok(None),
    };
    let time = (object.kind() == TIME).then_some(one.time);
    let path = telling::path(event.id, time);
    let title = said::title(&event);
    let program = &ctx.env().program;
    let words = Words {
        waits: word == INVITATION,
        ..Words::of(program, &path, title.clone(), title, body)
    };
    Ok(Some(Drawn::from(words)))
}

pub(crate) fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
    let zone = zone_of(ctx, of.account)?;
    let mut rows = Vec::new();
    for (_, id) in INVITED.scan(ctx, INVITED.prefix_of(&of.account))? {
        if rows.len() >= usize::from(of.rows) {
            break;
        }
        let Some((event, one)) = at(ctx, EVENT, &id.to_string())? else {
            continue;
        };
        let is_past = one.span.to < crate::times::of_moment(ctx.env().time);
        let Some(seat) = SEATS.get(ctx, &(id, of.account))?.filter(|_| !is_past) else {
            continue;
        };
        if event.row.off.is_some() || !one.is_on() {
            continue;
        }
        let no = Op::Answer {
            event: id,
            time: None,
            answer: Answer::No,
        };
        let path = telling::path(id, None);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        rows.push(PanelRow {
            who: Some(seat.by),
            text: said::title(&event),
            mark: PanelMark::Due,
            link: ducklink::path(&ctx.env().program, &path),
            line: Later(said::when_for(&one, zone.as_ref())),
            at: Later(Some(seat.since)),
            more: Later(0),
            press: Later(None),
            clears: Later(Some(PanelClear {
                leaves_it: Unanswered::Declined,
                op: abi::encode(&no),
            })),
        });
    }
    Ok(rows)
}
