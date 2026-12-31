//! Every table feeds keeps: each feed under a number of its own, by its name and by when it falls
//! behind, what came of each, and what is to be taken away of those nobody follows any more.
use ::program::schema::Table;
use ::program::{Error, ExecCtx, QueryCtx, not_found};
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use crate::{AccountNumber, Entry, Found, HandedIn, Headline, How, Stands, Trouble, behind_from};

/// A feed's rows are under its number and not its name, so what is taken away of one that ended is
/// never of the next one of that name.
pub type FeedId = u64;

pub(crate) const MINUTE: u64 = 60_000;

/// What a server said a page is known by, to be told it when the page is asked for again.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Tag {
    Etag(String) = 0,
    LastModified(String) = 1,
}

/// A look that has had no answer yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Look {
    pub n: u64,
    /// The look somebody waits to hear the end of: this one, or the one it was begun in place of.
    pub asked: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FeedRow {
    pub id: FeedId,
    pub name: String,
    pub url: String,
    pub how: How,
    pub every: u32,
    pub by: AccountNumber,
    pub followed: u64,
    /// When the page at `url` was last read whole. Until it was, nothing there is news.
    pub read: Option<u64>,
    pub tag: Option<Tag>,
    pub looks: u64,
    pub look: Option<Look>,
    /// The booking `Due` answers for, and its time. An older booking does nothing as it comes.
    pub booked: u64,
    pub next: Option<u64>,
    pub trouble: Option<Trouble>,
    pub overflowed: Option<u64>,
}

impl FeedRow {
    pub(crate) fn between(&self) -> u64 {
        u64::from(self.every).saturating_mul(MINUTE)
    }
}

/// How far the entries of a name are counted. It outlives the feed: the next one of that name counts on,
/// so that a link to an entry never comes to mean another.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Counted {
    pub entries: u64,
    /// How many of them were news.
    pub came: u64,
}

/// An entry as it was read. How it stands is kept beside it, in `STANDS`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EntryRow {
    pub id: String,
    pub text: String,
    pub head: HeadRow,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeadRow {
    pub n: u64,
    pub title: String,
    pub author: String,
    pub link: String,
    pub written: Option<u64>,
    pub came: u64,
}

impl EntryRow {
    pub(crate) fn standing(self, stands: Option<Stands>) -> Entry {
        Entry {
            id: self.id,
            text: self.text,
            head: self.head.standing(stands),
        }
    }
}

impl HeadRow {
    pub(crate) fn standing(self, stands: Option<Stands>) -> Headline {
        Headline {
            n: self.n,
            title: self.title,
            author: self.author,
            link: self.link,
            written: self.written,
            came: self.came,
            stands: Later(stands),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Known {
    pub n: u64,
}

/// How an entry stands, the step at which it last came or moved, and when it came.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stood {
    pub stands: Stands,
    pub step: u64,
    pub came: u64,
}

/// What whoever shows days is told of an entry, beside its date in `STANDS`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DateRow {
    pub id: String,
    pub title: String,
    /// By when it is over, as its source writes that in the zone it begins in: of whole days the last one.
    pub ends: Option<String>,
    /// The days between which it matters, `2027-02-04`: of one that stands in for a date of a series also
    /// that date, which the series leaves out.
    pub first: String,
    pub last: String,
}

pub const LAST: Item<FeedId> = Item::new("last-feed");
pub const FEEDS: Map<FeedId, FeedRow> = Map::new("feed/");
pub const NAMED: Map<String, FeedId> = Map::new("named/");
/// The feeds that were read or whose page is waited for, by when each is two looks behind.
pub const LATE: Set<(u64, FeedId)> = Set::new("late/");
/// Which look a message to this program itself is.
pub const SENT: Map<u64, (FeedId, u64)> = Map::new("sent/");

pub const COUNTED: Map<String, Counted> = Map::new("counted/");
pub const ENTRIES: Map<(FeedId, u64), EntryRow> = Map::new("entry/");
/// Every id that ever came of a feed, also of an entry that is kept no longer: one that a page still
/// holds after that would be news again.
pub const KNOWN: Map<(FeedId, String), Known> = Map::new("known/");
pub const ENDED: Set<FeedId> = Set::new("ended/");
/// What those were called, for whoever waits at an entry of one.
pub const CALLED: Map<FeedId, String> = Map::new("called/");

/// What is read in place of a feed's address.
pub const FOUND: Map<FeedId, Found> = Map::new("found/");
/// The feeds read by a description nobody has said is right yet.
pub const SAMPLES: Set<FeedId> = Set::new("sample/");
pub const HANDED_IN: Map<FeedId, HandedIn> = Map::new("handed-in/");
/// How each entry stands, of the feeds whose source says so. It outlives the entry's words, so that an
/// issue that was open for years is told as it closes.
pub const STANDS: Map<(FeedId, u64), Stood> = Map::new("stands/");
/// Those of them that are kept whole, by the step at which each last came or moved.
pub const LATEST: Set<(FeedId, u64, u64)> = Set::new("latest/");
/// How often an entry of a name moved. It outlives the feed, as `COUNTED` does.
pub const MOVES: Map<String, u64> = Map::new("times-moved/");
/// The feeds of which some entry has a date.
pub const DATED: Set<FeedId> = Set::new("dated/");
/// When each entry with a date takes place, beside how it stands. It outlives the entry's words, so that a
/// calendar stands on its days whole however many entries it has.
pub const DATES: Map<(FeedId, u64), DateRow> = Map::new("dates/");
/// The same by the last day on which each matters, with the first.
pub const DAYS: Map<(FeedId, String, u64), String> = Map::new("days/");
/// What a calendar calls itself.
pub const TITLES: Map<FeedId, String> = Map::new("title/");

pub const TABLES: &[Table] = &[
    LAST.table(),
    FEEDS.table(),
    NAMED.table(),
    LATE.table(),
    SENT.table(),
    COUNTED.table(),
    ENTRIES.table(),
    KNOWN.table(),
    ENDED.table(),
    CALLED.table(),
    FOUND.table(),
    SAMPLES.table(),
    HANDED_IN.table(),
    STANDS.table(),
    LATEST.table(),
    MOVES.table(),
    DATED.table(),
    DATES.table(),
    DAYS.table(),
    TITLES.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];

pub(crate) fn numbered(ctx: &ExecCtx) -> Result<FeedId, Error> {
    let id = LAST.get(ctx)?.unwrap_or(0) + 1;
    LAST.put(ctx, &id);
    Ok(id)
}

pub(crate) fn named(ctx: &QueryCtx, name: &str) -> Result<Option<FeedRow>, Error> {
    let id = NAMED.get(ctx, &name.to_owned())?;
    let row = id.map(|id| FEEDS.get(ctx, &id)).transpose()?;
    Ok(row.flatten())
}

pub(crate) fn followed(ctx: &QueryCtx, name: &str) -> Result<FeedRow, Error> {
    named(ctx, name)?.ok_or_else(|| {
        not_found(format!(
            "nobody follows a feed `{name}`: feeds lists those there are"
        ))
    })
}

/// Since when nothing was read of a feed. None for one that is looked at from here and never was read.
pub(crate) fn quiet_since(ctx: &QueryCtx, row: &FeedRow) -> Result<Option<u64>, Error> {
    let handed_in = HANDED_IN.get(ctx, &row.id)?;
    Ok(match handed_in {
        Some(handed_in) => Some(handed_in.quiet_since()),
        None => row.read,
    })
}

fn late(ctx: &QueryCtx, row: &FeedRow) -> Result<Option<u64>, Error> {
    let since = quiet_since(ctx, row)?;
    Ok(since.map(|since| behind_from(since, row.every)))
}

/// Writes a feed, and beside it when it falls behind.
pub(crate) fn keep(ctx: &ExecCtx, row: &FeedRow) -> Result<(), Error> {
    late_no_more(ctx, row.id)?;
    if let Some(late) = late(ctx, row)? {
        LATE.insert(ctx, &(late, row.id));
    }
    FEEDS.put(ctx, &row.id, row);
    Ok(())
}

/// Writes how a feed's page is handed in. That decides when the feed falls behind, so its row is kept after.
pub(crate) fn keep_handed_in(ctx: &ExecCtx, id: FeedId, handed_in: &HandedIn) -> Result<(), Error> {
    late_no_more(ctx, id)?;
    HANDED_IN.put(ctx, &id, handed_in);
    Ok(())
}

pub(crate) fn forget(ctx: &ExecCtx, row: &FeedRow) -> Result<(), Error> {
    late_no_more(ctx, row.id)?;
    FEEDS.remove(ctx, &row.id);
    FOUND.remove(ctx, &row.id);
    SAMPLES.remove(ctx, &row.id);
    HANDED_IN.remove(ctx, &row.id);
    NAMED.remove(ctx, &row.name);
    ENDED.insert(ctx, &row.id);
    CALLED.put(ctx, &row.id, &row.name);
    Ok(())
}

fn late_no_more(ctx: &ExecCtx, id: FeedId) -> Result<(), Error> {
    let before = FEEDS.get(ctx, &id)?;
    let late = before.map(|before| late(ctx, &before)).transpose()?;
    if let Some(late) = late.flatten() {
        LATE.remove(ctx, &(late, id));
    }
    Ok(())
}
