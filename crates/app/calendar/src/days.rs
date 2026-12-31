//! What takes place from one day through another: the events of the accounts asked for and those that are
//! everyone's, each read once whoever of them is in it, and the things of other programs' lists beside them.
//! The days are read a fortnight at a time, and an answer goes on from the last thing it told by when that
//! begins and what it is called. Each answer begins with the lists that things are missing of.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use ::program::{AccountNumber, Error, QueryCtx, Range, invalid};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::ReadingAccount as _;
use recurring::{Clock, Date, Zone, days_from};

use crate::shown::{Reader, Seen, shown};
use crate::state::{Day, EVERYONE, NEVER, ONCE, OfTime, RUNS};
use crate::times::{Occasion, Timed, day, unread};
use crate::{AT_ONCE, EventId, Item, Listed, PageRequest, PageRows, Silent, Time, listed};

/// As many days as are read at a time.
const AT_A_TIME: i64 = 14;
/// As many as one answer looks through at most, though it found nothing.
const LOOKED_THROUGH: i64 = 400;
/// As many things as one answer tells where nobody said.
const LISTED: u64 = 50;
const MOST: u64 = 200;

pub(crate) fn zone(name: &str) -> Result<Zone, Error> {
    Zone::named(name).map_err(unread)
}

pub(crate) fn date(said: &str) -> Result<Date, Error> {
    match Clock::read(said).map_err(unread)? {
        Clock::Day(day) => Ok(day),
        Clock::At(_) => Err(invalid(format!("{said:?} is no date: write 2027-02-04"))),
    }
}

pub(crate) fn days(from: &str, to: &str) -> Result<(Date, Date), Error> {
    let (first, last) = (date(from)?, date(to)?);
    match first <= last {
        true => Ok((first, last)),
        false => Err(invalid(format!("{to} comes before {from}"))),
    }
}

pub(crate) fn midnight(zone: &Zone, day: Date) -> i64 {
    zone.moment(day.at(0, 0, 0, 0))
}

/// What an account is in: one time, or an event by its rule (time 0 of rule 0), from the day it came in
/// until the day it went out.
pub(crate) struct Filed {
    pub of: OfTime,
    since: Day,
    until: Day,
}

/// What an account is in that may touch these days on any clock.
pub(crate) fn filed(
    ctx: &QueryCtx,
    account: AccountNumber,
    first: Day,
    last: Day,
) -> Result<Vec<Filed>, Error> {
    let after_the_last = ONCE.key(&(account, last.saturating_add(1)));
    let once = Range::new(ONCE.key(&(account, first)), Some(after_the_last));
    let once: BTreeSet<OfTime> = ONCE.scan(ctx, once)?.into_iter().map(|key| key.2).collect();
    let once = once.into_iter().map(|of| Filed {
        of,
        since: 0,
        until: NEVER,
    });
    let mut found: Vec<Filed> = once.collect();
    let runs = Range::new(RUNS.key(&(account, first)), RUNS.prefix_of(&account).end);
    for ((_, until, of), since) in RUNS.scan(ctx, runs)? {
        if since <= last {
            found.push(Filed { of, since, until });
        }
    }
    Ok(found)
}

/// Each time of these accounts' events that may touch the days, once, whoever of them is in it. Two days
/// more are read on either side, since another zone's day may have come or be on still.
pub(crate) fn occasions(
    ctx: &QueryCtx,
    seen: &mut Seen,
    accounts: &[AccountNumber],
    zone: &Zone,
    (first, last): (Date, Date),
) -> Result<Occasions, Error> {
    let (first, last) = (days_from(first, -2), days_from(last, 2));
    let (from, to) = (midnight(zone, first), midnight(zone, last));
    let mut found = BTreeMap::new();
    for account in accounts {
        for filed in filed(ctx, *account, day(first), day(last))? {
            let (id, rule, n) = filed.of;
            let Some(event) = seen.events.event(ctx, id)? else {
                continue;
            };
            let is_by_its_rule = n == 0;
            if !is_by_its_rule {
                let time = Time { rule, n };
                if let Some(one) = event.occasion(ctx, time)? {
                    found.insert((id, time), (event, one));
                }
                continue;
            }
            for one in event.by_rule(ctx, from, to) {
                let one = one?;
                let (begins, ends) = one.dates();
                if day(ends) >= filed.since && day(begins) <= filed.until {
                    found.insert((id, one.time), (event.clone(), one));
                }
            }
        }
    }
    Ok(found)
}

/// Times of events by their names.
type Occasions = BTreeMap<(EventId, Time), (Rc<Timed>, Occasion)>;

enum Found {
    Event(Rc<Timed>, Box<Occasion>),
    Listed(Box<Listed>),
}

/// Where an answer goes on: past what begins then and is called so.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize)]
struct Past {
    at: i64,
    name: String,
}

#[derive(BorshSerialize, BorshSchema)]
pub(crate) struct Wanted {
    pub from: String,
    pub to: String,
    pub zone: String,
    pub of: Vec<AccountNumber>,
    pub lists: Vec<String>,
}

struct Window<'a> {
    zone: &'a Zone,
    of: &'a [AccountNumber],
    lists: &'a [String],
    /// The first day that was asked for, where what began before it stands.
    start: i64,
    days: (Date, Date),
    reader: Option<AccountNumber>,
}

impl Window<'_> {
    /// When something stands on these days, by the moment it stands there from. What began on days before
    /// them stands there alone, but for the first of all.
    fn holds(&self, from: i64, to: i64) -> Option<i64> {
        let (first, last) = self.days;
        let first = midnight(self.zone, first);
        let end = midnight(self.zone, days_from(last, 1));
        let at = from.max(self.start);
        let is_there = to > self.start || from >= self.start;
        (is_there && at >= first && at < end).then_some(at)
    }

    fn found(
        &self,
        ctx: &QueryCtx,
        seen: &mut Seen,
        silent: &mut BTreeMap<String, String>,
    ) -> Result<BTreeMap<Past, Found>, Error> {
        let mut accounts = self.of.to_vec();
        accounts.push(EVERYONE);
        let mut found = BTreeMap::new();
        for ((id, time), (event, one)) in occasions(ctx, seen, &accounts, self.zone, self.days)? {
            let (from, to) = one.moments(self.zone);
            let Some(at) = self.holds(from, to) else {
                continue;
            };
            if one.stands == crate::Stands::NoLonger {
                continue;
            }
            let name = format!("{id}/{}/{}", time.rule, time.n);
            found.insert(Past { at, name }, Found::Event(event, Box::new(one)));
        }
        let wanted = listed::Wanted {
            days: self.days,
            of: self.of,
            zone: self.zone,
            reader: self.reader,
        };
        for list in self.lists {
            let (things, why) = listed::between(ctx, list, &wanted);
            if let Some(why) = why {
                silent.entry(list.clone()).or_insert(why);
            }
            for thing in things {
                let (from, to) = (thing.from, thing.to);
                let from = crate::times::of_moment(from);
                let Some(at) = self.holds(from, crate::times::of_moment(to)) else {
                    continue;
                };
                let name = format!("{} {}", thing.address, thing.from);
                found.insert(Past { at, name }, Found::Listed(Box::new(thing)));
            }
        }
        Ok(found)
    }
}

pub(crate) fn answer(
    ctx: &QueryCtx,
    wanted: Wanted,
    page: PageRequest,
) -> Result<PageRows<Open<Item>>, Error> {
    if wanted.of.len() > AT_ONCE || wanted.lists.len() > AT_ONCE {
        return Err(invalid(format!(
            "one question reads {AT_ONCE} accounts and {AT_ONCE} lists at most"
        )));
    }
    let zone = zone(&wanted.zone)?;
    let (first, last) = days(&wanted.from, &wanted.to)?;
    let page = PageRequest {
        limit: Some(page.limit.unwrap_or(LISTED).min(MOST)),
        ..page
    };
    let listing = page.listing(ctx, PageRequest::scope_of(&wanted))?;
    let past = listing
        .after()
        .and_then(|past| abi::decode::<Past>(past).ok());
    let limit = listing.limit() as usize;
    let mut on = match &past {
        Some(past) => zone.clock(past.at).date().max(first),
        None => first,
    };
    let looked_through = days_from(on, LOOKED_THROUGH).min(last);
    let start = midnight(&zone, first);
    let reader = ctx.reading()?.account();
    // the lists that some things are missing of, and why
    let mut silent = BTreeMap::new();
    let mut seen = Seen::default();
    let mut told: Vec<(Past, Found)> = Vec::new();
    let mut next = None;
    while on <= looked_through && next.is_none() {
        let until = days_from(on, AT_A_TIME - 1).min(looked_through);
        let window = Window {
            zone: &zone,
            of: &wanted.of,
            lists: &wanted.lists,
            start,
            days: (on, until),
            reader,
        };
        for (name, found) in window.found(ctx, &mut seen, &mut silent)? {
            if past.as_ref().is_some_and(|past| name <= *past) {
                continue;
            }
            if told.len() == limit {
                next = told.last().map(|(name, _)| name.clone());
                break;
            }
            told.push((name, found));
        }
        on = days_from(until, 1);
    }
    if next.is_none() && looked_through < last {
        // nothing more here, and there are days left to look through
        next = Some(Past {
            at: midnight(&zone, on),
            name: String::new(),
        });
    }
    let events = told.iter().filter_map(|(_, found)| match found {
        Found::Event(event, _) => Some(event.clone()),
        Found::Listed(_) => None,
    });
    let events: Vec<Rc<Timed>> = events.collect();
    seen.look(ctx, &events)?;
    let reader = Reader::at_a_glance(&zone, &wanted.of);
    let silent = silent.into_iter();
    let silent = silent.map(|(list, why)| Open::from(Item::Silent(Silent { list, why })));
    let mut items: Vec<Open<Item>> = silent.collect();
    for (_, found) in told {
        items.push(Open::from(match found {
            Found::Event(event, one) => Item::Event(shown(ctx, &mut seen, &event, &one, &reader)?),
            Found::Listed(thing) => Item::Listed(*thing),
        }));
    }
    let next = next.map(|past| abi::encode(&past));
    Ok(listing.page(items, next).into())
}
