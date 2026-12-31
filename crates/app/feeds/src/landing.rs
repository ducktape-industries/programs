//! What becomes of a page: each entry nobody has seen before is kept under the next number of its feed's
//! name, and is news unless it stood there as the feed was first read. One that is known is news again
//! where its source says how it stands and that is otherwise than before.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, Range};

use crate::dated;
use crate::fetching::Page;
use crate::reading::{self, Holds, Item, Read};
use crate::state::{
    COUNTED, Counted, DATED, DATES, ENTRIES, EntryRow, FeedId, FeedRow, HeadRow, KNOWN, Known,
    LATEST, MOVES, SAMPLES, STANDS, Stood, TITLES,
};
use crate::telling::{self, Moved};
use crate::{ENTRIES_KEPT, How, REMOVED, Stands, When, Why, text, when};

/// An entry of a list that was made longer before the last look than this (ms) only came up in it again.
const DAY: u64 = 86_400_000;

/// Why a page can't be read may quote what a stranger wrote in it.
const WHY_LETTERS: usize = 500;

/// Says what the look came to, or why there is nothing to read in the page it brought.
pub(crate) fn landed(
    ctx: &ExecCtx,
    row: &mut FeedRow,
    how: &How,
    page: Option<Page>,
) -> Result<Result<String, Why>, Error> {
    let nothing_new = format!("{} was read: nothing new", row.name);
    let Some(page) = page else {
        return Ok(Ok(nothing_new));
    };
    let read = match reading::read(how, &page.text) {
        Ok(read) => read,
        Err(said) => {
            let said = text::cut(&said, WHY_LETTERS);
            return Ok(Err(Why::NoFeed { said }));
        }
    };
    row.tag = page.tag;
    let holds = read.holds;
    let brought = brought(ctx, row, how, read)?;
    if row.read.is_none() {
        return Ok(Ok(first_read(ctx, row, &brought)));
    }
    if holds == Holds::Newest && brought.is_torn_off() {
        row.overflowed = Some(ctx.env().time);
    }
    let came = (!brought.came.is_empty()).then(|| telling::came(ctx, row, &brought.came));
    let moved = match brought.moved.is_empty() {
        true => None,
        false => Some(telling::moved(ctx, row, brought.moved)?),
    };
    let told: Vec<String> = came.into_iter().chain(moved).collect();
    Ok(Ok(match told.is_empty() {
        true => nothing_new,
        false => told.join(". "),
    }))
}

/// What whoever began to follow a feed, or confirmed it, hears of its first page.
fn first_read(ctx: &ExecCtx, row: &FeedRow, brought: &Brought) -> String {
    let name = &row.name;
    let stand = match brought.on_the_page() {
        1 => "1 entry stands".to_owned(),
        n => format!("{n} entries stand"),
    };
    match SAMPLES.has(ctx, &row.id) {
        true => format!(
            "{name} was read once, as a sample: {stand} there. Show whoever asked for it its `entries`: \
             what comes after it is told to nobody until somebody sends `confirm`"
        ),
        false => format!("{name} is followed: {stand} there, and what comes after them is news"),
    }
}

/// What a page changed of what is kept.
#[derive(Default)]
struct Brought {
    unseen: usize,
    as_they_were: usize,
    /// The titles of the unseen that are news.
    came: Vec<String>,
    moved: Vec<Moved>,
}

impl Brought {
    /// How many entries a page held whose changes were not told, as the first of a feed.
    fn on_the_page(&self) -> usize {
        self.unseen + self.as_they_were
    }

    /// Whether nothing on the page ties it to the one before, so that some may have come and gone between.
    fn is_torn_off(&self) -> bool {
        self.as_they_were == 0 && self.unseen > 0
    }
}

fn brought(ctx: &ExecCtx, row: &FeedRow, how: &How, read: Read) -> Result<Brought, Error> {
    let mut counted = COUNTED.get(ctx, &row.name)?.unwrap_or_default();
    let mut steps = Steps::after_the_last(ctx, row.id)?;
    let mut brought = Brought::default();
    let mut on_the_page = BTreeSet::new();
    let mut unseen = Vec::new();
    if let Some(called) = &read.called {
        TITLES.put(ctx, &row.id, called);
    }
    for item in read.items {
        let id = (row.id, item.id.clone());
        let known = KNOWN.get(ctx, &id)?;
        let n = known.as_ref().map_or(counted.entries + 1, |known| known.n);
        if !on_the_page.insert(n) {
            continue;
        }
        if known.is_none() {
            counted.entries = n;
            KNOWN.put(ctx, &id, &Known { n });
            unseen.push((n, item));
            continue;
        }
        dates(ctx, row.id, n, &item)?;
        match moved(ctx, row, n, item, &mut steps)? {
            Some(moved) => brought.moved.push(moved),
            None => brought.as_they_were += 1,
        }
    }
    if read.holds == Holds::Everything && row.read.is_some() {
        let taken_away = taken_away(ctx, row, &on_the_page, &mut steps)?;
        brought.moved.extend(taken_away);
    }
    brought.unseen = unseen.len();
    let last_let_go = counted.entries.saturating_sub(ENTRIES_KEPT);
    for (n, item) in unseen {
        if is_news(row, how, &item) {
            brought.came.push(item.title.clone());
        }
        dates(ctx, row.id, n, &item)?;
        write(ctx, row.id, n, item, n > last_let_go, &mut steps);
    }
    steps.keep_the_latest(ctx)?;
    count(ctx, row, counted, &brought)?;
    Ok(brought)
}

fn count(
    ctx: &ExecCtx,
    row: &FeedRow,
    mut counted: Counted,
    brought: &Brought,
) -> Result<(), Error> {
    counted.came += brought.came.len() as u64;
    COUNTED.put(ctx, &row.name, &counted);
    if !brought.moved.is_empty() {
        let moves = MOVES.get(ctx, &row.name)?.unwrap_or_default();
        MOVES.put(ctx, &row.name, &(moves + brought.moved.len() as u64));
    }
    Ok(())
}

/// Whether an entry nobody has seen before is one that came since the last look. A list that begins with
/// what was touched last also brings up old ones.
fn is_news(row: &FeedRow, how: &How, item: &Item) -> bool {
    let Some(read) = row.read else {
        return false;
    };
    let is_old = |written: u64| written.saturating_add(DAY) < read;
    !(matches!(how, How::List(_)) && item.written.is_some_and(is_old))
}

/// The steps at which entries of a feed came or moved, by which the latest of them come first.
struct Steps {
    feed: FeedId,
    last: u64,
    before: u64,
}

impl Steps {
    fn after_the_last(ctx: &ExecCtx, feed: FeedId) -> Result<Steps, Error> {
        let whole = LATEST.prefix_of(&feed);
        let last = Range::new(whole.start, whole.end).reverse().limit(1);
        let last = LATEST.scan(ctx, last)?.pop();
        let last = last.map_or(0, |(_, step, _)| step);
        Ok(Steps {
            feed,
            last,
            before: last,
        })
    }

    /// Writes how an entry stands from this step on.
    fn stands(&mut self, ctx: &ExecCtx, n: u64, stood: Stood) {
        LATEST.remove(ctx, &(self.feed, stood.step, n));
        self.last += 1;
        let step = self.last;
        LATEST.insert(ctx, &(self.feed, step, n));
        STANDS.put(ctx, &(self.feed, n), &Stood { step, ..stood });
    }

    /// Lets the words go of what neither came nor moved for longest. An entry that somebody still works on
    /// outlasts the many that only came, whatever its number.
    fn keep_the_latest(&self, ctx: &ExecCtx) -> Result<(), Error> {
        if self.last == self.before {
            return Ok(());
        }
        let steps = LATEST.scan(ctx, LATEST.prefix_of(&self.feed))?;
        let mut kept = steps.len() as u64;
        for step in steps {
            if kept <= ENTRIES_KEPT {
                break;
            }
            kept -= 1;
            ENTRIES.remove(ctx, &(self.feed, step.2));
            LATEST.remove(ctx, &step);
        }
        Ok(())
    }
}

/// Files an entry under the days it takes place on, or lets go of those where it has no date any more. That
/// it goes on for longer is no news.
fn dates(ctx: &ExecCtx, feed: FeedId, n: u64, item: &Item) -> Result<(), Error> {
    let at = item.stands.as_ref().and_then(|stands| stands.at.as_ref());
    let date = at.and_then(|at| dated::date(&item.id, &item.title, at, item.ends.clone()));
    if date.is_none() && !DATED.has(ctx, &feed) {
        return Ok(());
    }
    dated::file(ctx, feed, n, date)
}

fn entry(item: Item, n: u64, came: u64) -> EntryRow {
    EntryRow {
        id: item.id,
        text: item.text,
        head: HeadRow {
            n,
            title: item.title,
            author: item.author,
            link: item.link,
            written: item.written,
            came,
        },
    }
}

fn write(
    ctx: &ExecCtx,
    feed: FeedId,
    n: u64,
    mut item: Item,
    is_kept_whole: bool,
    steps: &mut Steps,
) {
    let came = ctx.env().time;
    let stood = item.stands.take().map(|stands| Stood {
        stands,
        step: 0,
        came,
    });
    match stood {
        Some(stood) if is_kept_whole => steps.stands(ctx, n, stood),
        Some(stood) => STANDS.put(ctx, &(feed, n), &stood),
        None => ENTRIES.remove(ctx, &(feed, n.saturating_sub(ENTRIES_KEPT))),
    }
    if is_kept_whole {
        ENTRIES.put(ctx, &(feed, n), &entry(item, n, came));
    }
}

/// Keeps a known entry as it stands now, and says what is otherwise than before. While its feed is a
/// sample, that is told to nobody.
fn moved(
    ctx: &ExecCtx,
    row: &FeedRow,
    n: u64,
    mut item: Item,
    steps: &mut Steps,
) -> Result<Option<Moved>, Error> {
    let at = (row.id, n);
    let Some(mut stands) = item.stands.take() else {
        return Ok(None);
    };
    let Some(stood) = STANDS.get(ctx, &at)? else {
        return Ok(None);
    };
    let kept = ENTRIES.get(ctx, &at)?;
    let now = entry(item, n, stood.came);
    let title = now.head.title.clone();
    let was_called = kept.as_ref().map(|kept| &kept.head.title);
    let mut said = otherwise(&stood.stands, &stands);
    if let Some(was) = was_called.filter(|was| **was != title) {
        said.insert(0, format!("it was called {was}"));
    }
    let is_kept_from_now = kept.is_some() || !said.is_empty();
    if is_kept_from_now && kept.as_ref() != Some(&now) {
        ENTRIES.put(ctx, &at, &now);
    }
    if said.is_empty() {
        return Ok(None);
    }
    let is_told = row.read.is_some();
    stands.moved = match is_told {
        true => Some(ctx.env().time),
        false => stood.stands.moved,
    };
    let ends = !stands.is_open() && (stood.stands.is_open() || stands.over);
    steps.stands(ctx, n, Stood { stands, ..stood });
    Ok(is_told.then(|| Moved {
        n,
        said: format!("{title}: {}", said.join(", ")),
        ends,
    }))
}

/// The entries that were still ahead and that a page which holds all of them no longer does, whether they
/// are kept whole or not. One whose date is over leaves it unsaid, but to whoever waits at one that was
/// still open.
fn taken_away(
    ctx: &ExecCtx,
    row: &FeedRow,
    on_the_page: &BTreeSet<u64>,
    steps: &mut Steps,
) -> Result<Vec<Moved>, Error> {
    let now = ctx.env().time;
    let is_ahead = |at: &Option<When>| at.as_ref().is_some_and(|at| when::is_surely_ahead(at, now));
    let latest = LATEST.scan(ctx, LATEST.prefix_of(&row.id))?;
    let mut known: Vec<u64> = latest.into_iter().map(|(_, _, n)| n).collect();
    let kept_whole: BTreeSet<u64> = known.iter().copied().collect();
    let on_since = dated::on_since(ctx, row.id, row.read.unwrap_or(now))?;
    known.extend(on_since.into_iter().filter(|n| !kept_whole.contains(n)));
    let mut taken = Vec::new();
    for n in known.into_iter().filter(|n| !on_the_page.contains(n)) {
        let at = (row.id, n);
        let Some(stood) = STANDS.get(ctx, &at)?.filter(|stood| !stood.stands.over) else {
            continue;
        };
        if !is_ahead(&stood.stands.at) {
            if stood.stands.is_open() {
                let stands = Stands {
                    over: true,
                    ..stood.stands.clone()
                };
                STANDS.put(ctx, &at, &Stood { stands, ..stood });
                telling::heard_no_more(ctx, &row.name, n)?;
            }
            continue;
        }
        let title = match ENTRIES.get(ctx, &at)? {
            Some(entry) => entry.head.title,
            None => DATES
                .get(ctx, &at)?
                .map_or_else(String::new, |date| date.title),
        };
        let was_at = stood.stands.at.as_ref().map(When::to_string);
        let was_at = was_at.unwrap_or_default();
        let stands = Stands {
            state: REMOVED.to_owned(),
            over: true,
            moved: Some(now),
            ..stood.stands.clone()
        };
        let stood = Stood { stands, ..stood };
        match kept_whole.contains(&n) {
            true => steps.stands(ctx, n, stood),
            false => STANDS.put(ctx, &at, &stood),
        }
        dated::file(ctx, row.id, n, None)?;
        taken.push(Moved {
            n,
            said: format!("{title}: {REMOVED}, was at {was_at}"),
            ends: true,
        });
    }
    Ok(taken)
}

/// A state as a word, which `true` and `false` are not.
fn word(stands: &Stands) -> &str {
    match stands.state.as_str() {
        "true" | "false" => "",
        state => state,
    }
}

/// What is said of an entry that stood one way and stands another.
fn otherwise(was: &Stands, is: &Stands) -> Vec<String> {
    let state = match (word(was), word(is)) {
        (was_so, is_so) if was_so != is_so => Some(match (was_so, is_so) {
            ("", is_so) => is_so.to_owned(),
            (was_so, "") => format!("no longer {was_so}"),
            (was_so, is_so) => format!("{is_so}, was {was_so}"),
        }),
        _ if was.over != is.over => Some(match is.over {
            true => "over".to_owned(),
            false => "no longer over".to_owned(),
        }),
        _ => None,
    };
    let at = match (&was.at, &is.at) {
        (was, is) if was == is => None,
        (None, Some(is)) => Some(format!("at {is}")),
        (Some(was), None) => Some(format!("no longer at {was}")),
        (Some(was), Some(is)) if was.to_string() != is.to_string() => {
            Some(format!("at {is}, was at {was}"))
        }
        (Some(was), Some(is)) => Some(not_on(was, is)),
        (None, None) => None,
    };
    state.into_iter().chain(at).collect()
}

/// What is said of an event that begins when it did and repeats otherwise.
fn not_on(was: &When, is: &When) -> String {
    let before: BTreeSet<&String> = was.left_out.iter().collect();
    let left_out = { is.left_out.iter() }.filter(|clock| !before.contains(clock));
    let left_out: Vec<&str> = left_out.map(String::as_str).collect();
    match left_out.is_empty() || was.repeats != is.repeats {
        true => "it repeats otherwise".to_owned(),
        false => format!("not on {}", left_out.join(", ")),
    }
}
