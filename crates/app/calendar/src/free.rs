//! When several people are free at once: between two hours of each day, but for what they are in. What
//! somebody said No to, whole days, what is due and what takes no time leave them free.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, QueryCtx, invalid};
use abi::open::Open;
use recurring::{Clock, Date, Zone, days_from};

use crate::days::{days, occasions, zone};
use crate::shown::Seen;
use crate::state::{ANSWERS, SEATS};
use crate::times::{moment, of_moment, unread};
use crate::{AT_ONCE, Answer, PageRequest, PageRows, Slot};

/// As many days as one question looks through.
const MOST: i64 = 92;
const A_MINUTE: i64 = 60_000;

/// From when to when each of these people has something, whoever of them it is, in no order.
pub(crate) fn busy(
    ctx: &QueryCtx,
    seen: &mut Seen,
    people: &[AccountNumber],
    zone: &Zone,
    days: (Date, Date),
) -> Result<Vec<(AccountNumber, i64, i64)>, Error> {
    let mut busy = Vec::new();
    for person in people {
        let there = occasions(ctx, seen, &[*person], zone, days)?;
        for ((id, time), (event, one)) in there {
            let takes_time = !one.is_whole_days() && !one.has_no_end() && !event.row.is_due;
            if !takes_time || !one.is_on() {
                continue;
            }
            let said = ANSWERS.get(ctx, &(id, time.rule, time.n, *person))?;
            let for_all = SEATS.get(ctx, &(id, *person))?.and_then(|seat| seat.answer);
            if said.or(for_all) != Some(Answer::No) {
                busy.push((*person, one.span.from, one.span.to));
            }
        }
    }
    Ok(busy)
}

pub(crate) struct Asked {
    pub people: Vec<AccountNumber>,
    pub minutes: u32,
    pub from: String,
    pub to: String,
    pub zone: String,
    pub open: String,
    pub close: String,
    pub weekends: bool,
}

/// An hour of a day, as it is written: `09:00`. The end of the day may be `24:00`.
fn on(day: Date, hour: &str, zone: &Zone) -> Result<i64, Error> {
    let hour = hour.trim();
    if hour == "24:00" {
        return Ok(zone.moment(days_from(day, 1).at(0, 0, 0, 0)));
    }
    match Clock::read(&format!("{day} {hour}")).map_err(unread)? {
        Clock::At(at) => Ok(zone.moment(at)),
        Clock::Day(_) => Err(invalid(format!("{hour:?} is no hour: write 09:00"))),
    }
}

fn is_weekend(day: Date) -> bool {
    matches!(
        day.weekday(),
        recurring::Weekday::Saturday | recurring::Weekday::Sunday
    )
}

/// What is left of a stretch once those that touch it are taken out.
fn left(from: i64, to: i64, busy: &[(AccountNumber, i64, i64)]) -> Vec<(i64, i64)> {
    let mut taken: Vec<(i64, i64)> = busy
        .iter()
        .filter(|(_, begins, ends)| *begins < to && *ends > from)
        .map(|(_, begins, ends)| (*begins, *ends))
        .collect();
    taken.sort_unstable();
    let mut left = Vec::new();
    let mut free_from = from;
    for (begins, ends) in taken {
        if begins > free_from {
            left.push((free_from, begins));
        }
        free_from = free_from.max(ends);
    }
    if free_from < to {
        left.push((free_from, to));
    }
    left
}

pub(crate) fn answer(
    ctx: &QueryCtx,
    asked: Asked,
    page: &PageRequest,
) -> Result<PageRows<Open<Slot>>, Error> {
    let zone = zone(&asked.zone)?;
    let (first, last) = days(&asked.from, &asked.to)?;
    if days_from(first, MOST) < last {
        return Err(invalid(format!("free looks through {MOST} days at most")));
    }
    let people: BTreeSet<AccountNumber> = asked.people.iter().copied().collect();
    if people.is_empty() || people.len() > AT_ONCE {
        return Err(invalid(format!("name 1 to {AT_ONCE} people")));
    }
    let people: Vec<AccountNumber> = people.into_iter().collect();
    let mut seen = Seen::default();
    let busy = busy(ctx, &mut seen, &people, &zone, (first, last))?;
    let long = i64::from(asked.minutes.max(1)) * A_MINUTE;
    let mut slots = Vec::new();
    for day in recurring::on_each_day(first).take_while(|day| *day <= last) {
        if is_weekend(day) && !asked.weekends {
            continue;
        }
        let (opens, closes) = (on(day, &asked.open, &zone)?, on(day, &asked.close, &zone)?);
        // no time that is past is offered, and today's begins with the next minute
        let now = of_moment(ctx.env().time);
        let next_minute = (now + A_MINUTE - 1) / A_MINUTE * A_MINUTE;
        let opens = opens.max(next_minute);
        for (from, to) in left(opens, closes, &busy) {
            if to - from >= long {
                slots.push(Slot {
                    starts: Clock::At(zone.clock(from)).to_string(),
                    ends: Clock::At(zone.clock(to)).to_string(),
                    from: moment(from),
                    to: moment(to),
                });
            }
        }
    }
    let scope = PageRequest::scope_of(&(
        ("free", &asked.from, &asked.to, &asked.zone),
        (&asked.open, &asked.close, asked.weekends, asked.minutes),
        people,
    ));
    let page = page.listing(ctx, scope)?.slice(&slots)?;
    Ok(page.map(Open::from).into())
}
