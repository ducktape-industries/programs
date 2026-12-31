//! On which days a thing of another program stands: by when it is due, which meetings are about it, and what
//! comes after the day it is due. The screen of a task or a page shows this beside the thing itself.
use ::program::{AccountNumber, Error, QueryCtx, Range};
use abi::open::Open;
use calendar_trait::{AT_MOST, Day, Days};
use recurring::Zone;

use crate::shown::Seen;
use crate::state::{self, ABOUT, ABOUT_IT, DONE_BY, DUE};
use crate::times::{Occasion, Timed, day, moment, of_moment};
use crate::{Address, EventId, links, rules, telling};

/// The events a thing is in one way or another, from a last date on or up to it.
fn events(
    ctx: &QueryCtx,
    thing: &str,
    how: u8,
    range: impl FnOnce(state::Day) -> Range,
    today: state::Day,
    room: usize,
) -> Result<Vec<EventId>, Error> {
    let range = range(today).limit(room as u64 + 1);
    let keys = ABOUT.scan(ctx, range)?.into_iter();
    let of_it = keys.filter(|(of, by, _, _)| of == thing && *by == how);
    Ok(of_it.map(|(_, _, _, event)| event).collect())
}

fn address(ctx: &QueryCtx, path: &[String]) -> String {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::path(&ctx.env().program, &path).unwrap_or_default()
}

fn one_day(
    ctx: &QueryCtx,
    seen: &mut Seen,
    event: &Timed,
    one: &Occasion,
    comes_after: bool,
) -> Result<Day, Error> {
    let time = (!event.is_single()).then_some(one.time);
    let zone = one.zone(&Zone::utc());
    let (from, to) = one.moments(&zone);
    let due = seen.due(ctx, event, one)?;
    Ok(Day {
        address: address(ctx, &telling::path(event.id, time)),
        title: event.row.title(),
        starts: one.span.starts.to_string(),
        zone: one.zone.clone().filter(|_| !one.is_whole_days()),
        from: moment(from),
        to: moment(to),
        due: due.map(|due| due.stands).filter(|_| !comes_after),
        comes_after,
    })
}

fn of(ctx: &QueryCtx, seen: &mut Seen, thing: &str) -> Result<Days, Error> {
    let utc = Zone::utc();
    let now = of_moment(ctx.env().time);
    // a day early, since it may be yesterday still where the event is
    let today = day(utc.clock(now - 24 * 60 * 60_000).date());
    let key = |how: u8| (thing.to_owned(), how);
    let every = |how: u8| move |_: state::Day| ABOUT.prefix_of(&key(how));
    let from_today = |how: u8| {
        move |today: state::Day| {
            let start = ABOUT.key(&(thing.to_owned(), how, today));
            Range::new(start, ABOUT.prefix_of(&key(how)).end)
        }
    };
    let before_today = |how: u8| {
        move |today: state::Day| {
            let end = ABOUT.key(&(thing.to_owned(), how, today));
            Range::new(ABOUT.key(&key(how)), Some(end)).reverse()
        }
    };
    let due = events(ctx, thing, DUE, every(DUE), today, AT_MOST)?;
    let to_come = events(ctx, thing, ABOUT_IT, from_today(ABOUT_IT), today, AT_MOST)?;
    let mut after = Vec::new();
    for event in &due {
        after.extend(rules::later(ctx, *event)?);
    }
    let past = events(ctx, thing, ABOUT_IT, before_today(ABOUT_IT), today, AT_MOST)?;
    let reversed = |how: u8| move |_: state::Day| ABOUT.prefix_of(&key(how)).reverse();
    let done = events(ctx, thing, DONE_BY, reversed(DONE_BY), today, AT_MOST)?;

    let mut days: Vec<Open<Day>> = Vec::new();
    let mut told: Vec<EventId> = Vec::new();
    let mut more = false;
    let direct = due.into_iter().chain(to_come).map(|event| (event, false));
    let after = after.into_iter().map(|event| (event, true));
    let over = past.into_iter().chain(done).map(|event| (event, false));
    for (id, comes_after) in direct.chain(after).chain(over) {
        if told.contains(&id) {
            continue;
        }
        if days.len() == AT_MOST {
            more = true;
            break;
        }
        told.push(id);
        let Some(event) = seen.events.event(ctx, id)? else {
            continue;
        };
        let Some(one) = event.nearest(ctx)?.filter(Occasion::is_on) else {
            continue;
        };
        days.push(Open::from(one_day(ctx, seen, &event, &one, comes_after)?));
    }
    Ok(Days {
        days,
        more,
        begin: address(ctx, &Address::New(Some(thing.to_owned())).path()),
    })
}

/// A private event says of nothing what it is about, so whoever asks is told the same.
pub(crate) fn answer(
    ctx: &QueryCtx,
    things: Vec<String>,
    _reader: Option<AccountNumber>,
) -> Result<Vec<Open<Days>>, Error> {
    let mut seen = Seen::default();
    let answers = things.into_iter().map(|link| {
        let asked = links::things(ctx, std::slice::from_ref(&link))?;
        let on = match asked.first() {
            Some(thing) => of(ctx, &mut seen, thing)?,
            None => Days {
                days: Vec::new(),
                more: false,
                begin: address(ctx, &Address::New(None).path()),
            },
        };
        Ok(Open::from(on))
    });
    answers.collect()
}
