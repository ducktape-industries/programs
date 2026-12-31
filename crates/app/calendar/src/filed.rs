//! Where an event is filed, so that a question reads a few rows of whom and what it is about: under each
//! account in it by the dates it touches, under each thing it holds, under what it comes after, and by the
//! words of its title. Whoever changes an event files it anew here.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use recurring::{Date, on_each_day};
use subscriptions_trait::Hears;

use crate::EventId;
use crate::links;
use crate::state::{
    ABOUT, ABOUT_IT, CALLED, DONE, DONE_BY, DUE, Day, EVERYONE, ONCE, OfTime, RUNS, SEATS, of_time,
};
use crate::times::{Occasion, Timed, day, of_moment};

/// A time of more days than this stands as one row, by its last.
const EACH_DAY: usize = 7;

/// Those it stands under: the accounts in it, or everyone where nobody is.
pub(crate) fn whose(ctx: &QueryCtx, event: EventId) -> Result<Vec<AccountNumber>, Error> {
    let seats = SEATS.scan(ctx, SEATS.prefix_of(&event))?.into_iter();
    let accounts: Vec<AccountNumber> = seats.map(|((_, account), _)| account).collect();
    Ok(match accounts.is_empty() {
        true => vec![EVERYONE],
        false => accounts,
    })
}

enum Under {
    Each(Vec<Day>),
    One { first: Day, last: Day },
}

fn under(first: Date, last: Date) -> Under {
    let days = on_each_day(first).take_while(|day| *day <= last);
    let days: Vec<Day> = days.take(EACH_DAY + 1).map(day).collect();
    match days.len() > EACH_DAY {
        true => Under::One {
            first: day(first),
            last: day(last),
        },
        false => Under::Each(days),
    }
}

/// The row of an event by its rule, for as long as it goes on.
fn whole(event: EventId) -> OfTime {
    (event, 0, 0)
}

fn put_time(ctx: &ExecCtx, accounts: &[AccountNumber], of: OfTime, occasion: &Occasion) {
    let (first, last) = occasion.dates();
    let under = under(first, last);
    for account in accounts {
        match &under {
            Under::Each(days) => {
                for day in days {
                    ONCE.insert(ctx, &(*account, *day, of));
                }
            }
            Under::One { first, last } => RUNS.put(ctx, &(*account, *last, of), first),
        }
    }
}

fn take_time(ctx: &ExecCtx, accounts: &[AccountNumber], of: OfTime, occasion: &Occasion) {
    let (first, last) = occasion.dates();
    let under = under(first, last);
    for account in accounts {
        match &under {
            Under::Each(days) => {
                for day in days {
                    ONCE.remove(ctx, &(*account, *day, of));
                }
            }
            Under::One { last, .. } => RUNS.remove(ctx, &(*account, *last, of)),
        }
    }
}

/// Files the times of the pattern for these accounts. One who came in later has it from that date on.
fn put_rule(
    ctx: &ExecCtx,
    event: &Timed,
    accounts: &[(AccountNumber, Option<Day>)],
) -> Result<(), Error> {
    if event.is_single() {
        let time = event.only_time()?;
        if let Some(occasion) = event.occasion(ctx, time)? {
            let accounts: Vec<AccountNumber> = accounts.iter().map(|(one, _)| *one).collect();
            put_time(ctx, &accounts, of_time(event.id, time), &occasion);
        }
        return Ok(());
    }
    let (first, last) = event.dates();
    for (account, since) in accounts {
        let first = since.map_or(first, |since| since.max(first));
        RUNS.put(ctx, &(*account, last, whole(event.id)), &first);
    }
    Ok(())
}

/// Takes them off again, with since when each account had it.
fn take_rule(
    ctx: &ExecCtx,
    event: &Timed,
    accounts: &[AccountNumber],
) -> Result<Vec<(AccountNumber, Option<Day>)>, Error> {
    if event.is_single() {
        let time = event.only_time()?;
        if let Some(occasion) = event.occasion(ctx, time)? {
            take_time(ctx, accounts, of_time(event.id, time), &occasion);
        }
        return Ok(accounts.iter().map(|account| (*account, None)).collect());
    }
    let (start, last) = event.dates();
    let mut had = Vec::new();
    for account in accounts {
        let key = (*account, last, whole(event.id));
        let first = RUNS.get(ctx, &key)?;
        RUNS.remove(ctx, &key);
        had.push((*account, first.filter(|first| *first > start)));
    }
    Ok(had)
}

/// A new event, whose seats are written already.
pub(crate) fn made(ctx: &ExecCtx, event: &Timed) -> Result<(), Error> {
    let accounts = whose(ctx, event.id)?.into_iter();
    let accounts: Vec<_> = accounts.map(|account| (account, None)).collect();
    put_rule(ctx, event, &accounts)?;
    about(ctx, None, Some(event))?;
    called(ctx, None, Some(event));
    Ok(())
}

/// The pattern of an event, or when it ends, is another now.
pub(crate) fn again(ctx: &ExecCtx, before: &Timed, now: &Timed) -> Result<(), Error> {
    let accounts = whose(ctx, now.id)?;
    let had = take_rule(ctx, before, &accounts)?;
    put_rule(ctx, now, &had)?;
    about(ctx, Some(before), Some(now))
}

/// A time stands elsewhere now than its rule has it, or in no rule.
pub(crate) fn put(ctx: &ExecCtx, event: EventId, occasion: &Occasion) -> Result<(), Error> {
    let accounts = whose(ctx, event)?;
    put_time(ctx, &accounts, of_time(event, occasion.time), occasion);
    Ok(())
}

pub(crate) fn take(ctx: &ExecCtx, event: EventId, occasion: &Occasion) -> Result<(), Error> {
    let accounts = whose(ctx, event)?;
    take_time(ctx, &accounts, of_time(event, occasion.time), occasion);
    Ok(())
}

fn today(ctx: &QueryCtx, event: &Timed) -> Day {
    let zone = event.patterns.last().map(|pattern| pattern.series.zone());
    let zone = zone.cloned().unwrap_or_else(recurring::Zone::utc);
    day(zone.clock(of_moment(ctx.env().time)).date())
}

/// Those times that stand by themselves and aren't past.
fn by_themselves(ctx: &QueryCtx, event: &Timed, today: Day) -> Result<Vec<Occasion>, Error> {
    let times = event.by_themselves(ctx)?.into_iter();
    Ok(times.filter(|one| day(one.dates().1) >= today).collect())
}

/// Somebody is in it from now on, or nobody is any more and it is everyone's.
pub(crate) fn came_in(
    ctx: &ExecCtx,
    event: &Timed,
    accounts: &[AccountNumber],
) -> Result<(), Error> {
    let today = today(ctx, event);
    let with_since: Vec<_> = accounts.iter().map(|one| (*one, Some(today))).collect();
    put_rule(ctx, event, &with_since)?;
    for occasion in by_themselves(ctx, event, today)? {
        put_time(ctx, accounts, of_time(event.id, occasion.time), &occasion);
    }
    Ok(())
}

/// Somebody is in it no more. What they were in stays on their days.
pub(crate) fn went_out(
    ctx: &ExecCtx,
    event: &Timed,
    accounts: &[AccountNumber],
) -> Result<(), Error> {
    let today = today(ctx, event);
    for occasion in by_themselves(ctx, event, today)? {
        take_time(ctx, accounts, of_time(event.id, occasion.time), &occasion);
    }
    if event.is_single() {
        let occasion = event.occasion(ctx, event.only_time()?)?;
        if occasion.is_some_and(|one| day(one.dates().1) >= today) {
            take_rule(ctx, event, accounts)?;
        }
        return Ok(());
    }
    let (start, last) = event.dates();
    if last < today {
        return Ok(());
    }
    for (account, since) in take_rule(ctx, event, accounts)? {
        let first = since.unwrap_or(start);
        if first < today {
            // no date is the one before it, but it sorts there
            let until_today = today - 1;
            RUNS.put(ctx, &(account, until_today, whole(event.id)), &first);
        }
    }
    Ok(())
}

/// What an event has to do with each thing it is about, by the thing's address.
fn things(event: &Timed, is_done: bool) -> Vec<(String, u8)> {
    let due = match is_done {
        true => DONE_BY,
        false => DUE,
    };
    let with = event.row.with.as_deref().and_then(links::address);
    let with = with.map(|thing| match event.row.is_due {
        true => (thing, due),
        false => (thing, ABOUT_IT),
    });
    let about = event.row.things.iter().cloned();
    with.into_iter()
        .chain(about.map(|thing| (thing, ABOUT_IT)))
        .collect()
}

fn is_done(ctx: &QueryCtx, event: &Timed) -> bool {
    let time = event.only_time().ok().filter(|_| event.is_single());
    time.is_some_and(|time| DONE.has(ctx, &of_time(event.id, time)))
}

fn last_of(event: &Timed) -> Day {
    match event.row.off {
        Some(_) => event.dates().0,
        None => event.dates().1,
    }
}

/// Whether something is due with a thing and wasn't marked done, so that calendar has to hear when the thing
/// is over.
fn is_due_with(ctx: &QueryCtx, thing: &str) -> Result<bool, Error> {
    let first = ABOUT.prefix_of(&(thing.to_owned(), DUE)).limit(1);
    Ok(!ABOUT.scan(ctx, first)?.is_empty())
}

fn hear(ctx: &ExecCtx, thing: String, hears: bool) -> Result<(), Error> {
    if subscriptions_trait::seated(ctx).is_none() {
        return Ok(());
    }
    match hears {
        true => subscriptions_trait::subscribe(ctx, thing, Hears::All).map(drop),
        false => {
            subscriptions_trait::unsubscribe(ctx, thing);
            Ok(())
        }
    }
}

/// What an event is about, when it is, or whether it was marked done, is another now.
pub(crate) fn about(
    ctx: &ExecCtx,
    before: Option<&Timed>,
    now: Option<&Timed>,
) -> Result<(), Error> {
    let with = [before, now].into_iter().flatten();
    let with = with.filter_map(|event| event.row.with.as_deref().and_then(links::address));
    let with = with.map(|thing| Ok((thing.clone(), is_due_with(ctx, &thing)?)));
    let was: BTreeMap<String, bool> = with.collect::<Result<_, Error>>()?;
    if let Some(before) = before {
        let last = last_of(before);
        for is_done in [true, false] {
            for (thing, how) in things(before, is_done) {
                ABOUT.remove(ctx, &(thing, how, last, before.id));
            }
        }
    }
    if let Some(now) = now {
        let is_done = is_done(ctx, now);
        for (thing, how) in things(now, is_done) {
            ABOUT.insert(ctx, &(thing, how, last_of(now), now.id));
        }
    }
    for (thing, was) in was {
        let is = is_due_with(ctx, &thing)?;
        if is != was {
            hear(ctx, thing, is)?;
        }
    }
    Ok(())
}

/// The words of a text, as they are looked for.
pub(crate) fn words(text: &str) -> Vec<String> {
    let words = text.split(store::found::is_between_words);
    let mut words: Vec<String> = words
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.sort();
    words.dedup();
    words
}

/// Its title is another now.
pub(crate) fn called(ctx: &ExecCtx, before: Option<&Timed>, now: Option<&Timed>) {
    if let Some(before) = before {
        for word in words(&before.row.title()) {
            CALLED.remove(ctx, &(word, before.id));
        }
    }
    if let Some(now) = now {
        for word in words(&now.row.title()) {
            CALLED.insert(ctx, &(word, now.id));
        }
    }
}
