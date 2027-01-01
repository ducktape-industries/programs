//! The entries with a date, for whoever shows days: a calendar, or a list whose items are due. Each is told
//! as its source writes it, so which moment that is and to which days a rule comes is worked out there.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Range};
use abi::open::Open;
use dated_trait::{Dated, Days, HasDates, List, Stage, Taken};
use store::standings::Tone;
use store::{PageRequest, PageRows};

use crate::state::{DATED, DATES, DAYS, DateRow, FEEDS, FeedId, FeedRow, STANDS, TITLES, named};
use crate::{Feeds, How, Stands, When, when};

/// What is kept of an entry's date, and none of one that can't be read.
pub(crate) fn date(id: &str, title: &str, at: &When, ends: Option<String>) -> Option<DateRow> {
    let (mut first, mut last) = when::days_of(at, ends.as_deref())?;
    if let Some((_, date)) = stands_in_for(id) {
        let day = day(&date).to_owned();
        first = first.min(day.clone());
        last = last.max(day);
    }
    Some(DateRow {
        id: id.to_owned(),
        title: title.to_owned(),
        ends,
        first,
        last,
    })
}

/// Files an entry under its days, or takes it from under them.
pub(crate) fn file(
    ctx: &ExecCtx,
    feed: FeedId,
    n: u64,
    date: Option<DateRow>,
) -> Result<(), Error> {
    let at = (feed, n);
    let was = DATES.get(ctx, &at)?;
    if was == date {
        return Ok(());
    }
    if let Some(was) = was {
        DAYS.remove(ctx, &(feed, was.last, n));
    }
    let Some(date) = date else {
        DATES.remove(ctx, &at);
        return Ok(());
    };
    if !DATED.has(ctx, &feed) {
        DATED.insert(ctx, &feed);
    }
    DAYS.put(ctx, &(feed, date.last.clone(), n), &date.first);
    DATES.put(ctx, &at, &date);
    Ok(())
}

/// The entries whose last day was no earlier than the day before a moment (ms).
pub(crate) fn on_since(ctx: &QueryCtx, feed: FeedId, since: u64) -> Result<Vec<u64>, Error> {
    let from = when::day_before(since).unwrap_or_default();
    let on = DAYS.scan(ctx, from_on(feed, from))?;
    Ok(on.into_iter().map(|((_, _, n), _)| n).collect())
}

fn from_on(feed: FeedId, day: String) -> Range {
    Range::new(DAYS.key(&(feed, day)), DAYS.prefix_of(&feed).end)
}

/// Of an entry that is one date of a series by itself, since that was moved or called off, the series and
/// the date: `reading::calendar` calls it by both.
fn stands_in_for(id: &str) -> Option<(&str, String)> {
    let (series, date) = id.rsplit_once('/')?;
    let when = when::there(date.trim_end_matches('Z'), "")?;
    Some((series, when.clock))
}

fn day(clock: &str) -> &str {
    clock.get(..10).unwrap_or(clock)
}

fn steps(name: &str) -> Vec<String> {
    name.split('/').map(str::to_owned).collect()
}

fn list(ctx: &QueryCtx, row: FeedRow) -> Result<Open<List>, Error> {
    let title = TITLES.get(ctx, &row.id)?;
    Ok(Open::from(List {
        path: steps(&row.name),
        name: title.unwrap_or(row.name),
        is_somebodys: false,
    }))
}

impl HasDates for Feeds {
    fn lists(
        ctx: &QueryCtx,
        _reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageRows<Open<List>>, Error> {
        let page = DATED.range(ctx, &page)?;
        let rows = page.try_map(|feed| FEEDS.get(ctx, &feed))?;
        let rows = rows.filter_map(|row| row);
        Ok(rows.try_map(|row| list(ctx, row))?.into())
    }

    fn between(
        ctx: &QueryCtx,
        list: Vec<String>,
        days: Days,
        _of: Vec<AccountNumber>,
        _reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageRows<Open<Dated>>, Error> {
        let Some(row) = named(ctx, &list.join("/"))? else {
            return Ok(PageRows {
                items: Vec::new(),
                next: None,
            });
        };
        let listing = page.listing(ctx, PageRequest::scope_of(&("dated", &list, &days)))?;
        let there = there(ctx, row.id, &days)?;
        let moved = moved_dates(&there);
        let rows = there.iter().filter_map(|(n, date, stands)| {
            let moved = moved.get(date.id.as_str());
            let dated = dated(&row, *n, date, stands, moved)?;
            may_be_on(&dated, &days).then(|| (n.to_be_bytes().to_vec(), Open::from(dated)))
        });
        Ok(listing.reply(rows).into())
    }

    fn takes(ctx: &QueryCtx, words: String, reader: AccountNumber) -> Result<Taken, Error> {
        crate::pasted::takes(ctx, &words, reader)
    }
}

/// The entries that matter on these days, by their numbers.
fn there(ctx: &QueryCtx, feed: FeedId, days: &Days) -> Result<Vec<(u64, DateRow, Stands)>, Error> {
    let (from, to) = when::around(&days.from, &days.to);
    let mut there = Vec::new();
    for ((_, _, n), first) in DAYS.scan(ctx, from_on(feed, from))? {
        if first > to {
            continue;
        }
        let at = (feed, n);
        if let (Some(date), Some(stood)) = (DATES.get(ctx, &at)?, STANDS.get(ctx, &at)?) {
            there.push((n, date, stood.stands));
        }
    }
    there.sort_by_key(|(n, ..)| *n);
    Ok(there)
}

/// Of each series, the dates of it that are entries of their own.
fn moved_dates(entries: &[(u64, DateRow, Stands)]) -> BTreeMap<&str, Vec<String>> {
    let mut moved: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (series, date) in { entries.iter() }.filter_map(|(_, date, _)| stands_in_for(&date.id)) {
        moved.entry(series).or_default().push(date);
    }
    moved
}

/// None for what was called off. What is over in its source's own word, such as a closed issue, stands
/// where it was due.
fn dated(
    row: &FeedRow,
    n: u64,
    date: &DateRow,
    stands: &Stands,
    moved: Option<&Vec<String>>,
) -> Option<Dated> {
    let at = stands.at.as_ref()?;
    let is_due = matches!(row.how, How::List(_)) & !stands.state.is_empty();
    if stands.over & !is_due {
        return None;
    }
    let word = stands.state.clone();
    let due = is_due.then_some(match stands.over {
        true => Stage::Over {
            word,
            tone: Tone::Good,
        },
        false => Stage::Unstarted { word },
    });
    let mut path = steps(&row.name);
    path.push(n.to_string());
    let has_a_clock = at.clock.contains(':');
    let zone = at.zone.clone();
    let zone = (has_a_clock & !zone.is_empty()).then_some(zone);
    let left_out = at.left_out.iter().chain(moved.into_iter().flatten());
    Some(Dated {
        ends: date.ends.clone(),
        repeats: Some(at.repeats.clone()).filter(|rule| !rule.is_empty()),
        left_out: left_out.cloned().collect(),
        due: due.map(Open::from),
        ..Dated::at(path, date.title.clone(), at.clock.clone(), zone)
    })
}

/// Whether it may stand on these days, by its dates as they are written.
fn may_be_on(dated: &Dated, days: &Days) -> bool {
    let ends = dated.ends.as_deref().unwrap_or(&dated.starts);
    let is_over = dated.repeats.is_none() & (day(ends) < days.from.as_str());
    (day(&dated.starts) <= days.to.as_str()) & !is_over
}
