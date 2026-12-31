//! Every table calendar keeps: each event with who is in it, what was changed of one time and what came of
//! it, and the indexes that a question reads: whose days an event is on, what is about a thing, what comes
//! after what, and the words of titles. A date is a number here, `20270204`, so that dates sort.
use ::program::schema::Table;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, not_found};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use crate::{Answer, EventId, Said, Sealed, Stamp, Stretch, Time, Work};

pub type Day = u32;

/// The last date of what goes on.
pub const NEVER: Day = u32::MAX;

/// Under whom an event stands that nobody is in: it is everyone's.
pub const EVERYONE: AccountNumber = 0;

/// The run that is booked for the next moment something of an event is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Booked {
    pub entry: u64,
    pub at: u64,
}

/// The time its agents were asked for last, and when it began. What was before it takes no more posts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub time: Time,
    pub from: u64,
    /// It was said that this time is over.
    pub is_told: bool,
}

/// While an event was called off as a whole, until somebody brought it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Gap {
    pub from: u64,
    pub to: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EventRow {
    pub said: Open<Said>,
    pub revision: u32,
    pub worded: Stamp,
    pub made: Stamp,
    pub from: Option<String>,
    pub stretches: Vec<Open<Stretch>>,
    /// When the last of them was written.
    pub stretched: u64,
    /// How many rules it had, so that none of their numbers is given again.
    pub rules: u32,
    pub off: Option<Stamp>,
    /// The times that began within one of these didn't take place, though it goes on by now.
    pub gaps: Vec<Gap>,
    pub is_due: bool,
    /// The link of the thing that has to be done, as its program calls it itself.
    pub with: Option<String>,
    /// The addresses of the things its links lead to, `with` left out.
    pub things: Vec<String>,
    pub after: Vec<EventId>,
    pub in_it: u32,
    /// How many times were made outside of any rule.
    pub extras: u32,
    /// The times that stand elsewhere than their rule has them, or in none, and are still to come.
    pub elsewhere: Vec<Time>,
    /// Up to which moment everything due was done.
    pub looked: u64,
    pub booked: Option<Booked>,
    pub asked: Option<Asked>,
    /// How often it was moved or called off as a whole, and which of these came last: what its people are
    /// told.
    pub moves: u32,
    pub how: How,
}

abi::words! {
    /// What became of an event, or of one time of it.
    #[derive(Default)]
    pub enum How {
        #[default]
        Moved = 0,
        CalledOff = 1,
        OnAgain = 2,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SeatRow {
    pub by: AccountNumber,
    /// Since when they are in it, or do there what they do.
    pub since: u64,
    /// `EventRow::moves` as they came in.
    pub moves: u32,
    pub answer: Option<Answer>,
    pub work: Option<Open<Work>>,
}

/// Where a time stands that isn't where its rule has it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Place {
    pub starts: String,
    pub ends: Option<String>,
    pub zone: Option<String>,
}

/// What was changed of one time.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TimeRow {
    pub at: Option<Place>,
    /// Who called it off.
    pub off: Option<Stamp>,
    /// Who changed it last, and what they did.
    pub changed: Stamp,
    pub how: How,
}

/// The first line of what somebody posted, and which post it is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Line {
    pub text: String,
    pub seq: u64,
}

/// What came of asking an agent for one time.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CameRow {
    pub asked: u64,
    /// How often it was asked for this time.
    pub times: u32,
    pub said: Option<Line>,
    /// Somebody else spoke since, so what it says from then on is part of a talk.
    pub is_settled: bool,
    /// Why nothing came of it.
    pub ended: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ShownRow {
    pub shown: Option<Stamp>,
    pub hidden: Option<Stamp>,
}

/// Which events a thing is in, by what it has to do with them. The order is the one it is answered in.
pub const DUE: u8 = 0;
pub const ABOUT_IT: u8 = 1;
pub const DONE_BY: u8 = 2;

pub type OfTime = (EventId, u32, u32);

pub const LAST: Item<EventId> = Item::new("last");
pub const EVENTS: Map<EventId, EventRow> = Map::new("events/");
pub const SEATS: Map<(EventId, AccountNumber), SeatRow> = Map::new("seats/");
pub const MOVED: Map<OfTime, TimeRow> = Map::new("moved/");
pub const ANSWERS: Map<(EventId, u32, u32, AccountNumber), Answer> = Map::new("answers/");
pub const CAME: Map<(EventId, u32, u32, AccountNumber), CameRow> = Map::new("came/");
/// For which start the people of a time were told that it begins.
pub const TOLD: Map<OfTime, u64> = Map::new("told/");
pub const DONE: Map<OfTime, Stamp> = Map::new("done/");
/// The times somebody spoke at, whose people hear what is said there.
pub const TALKED: Set<OfTime> = Set::new("talked/");

/// The times an account is in that take place once, by each date they touch.
pub const ONCE: Set<(AccountNumber, Day, OfTime)> = Set::new("once/");
/// What an account is in for longer: an event that repeats (as its time 0 of rule 0) or one time of many
/// days, by its last date, with the first.
pub const RUNS: Map<(AccountNumber, Day, OfTime), Day> = Map::new("runs/");

/// By a thing's address, what it has to do with the event, and the event's last date.
pub const ABOUT: Set<(String, u8, Day, EventId)> = Set::new("about/");
/// Which events come after one.
pub const LATER: Set<(EventId, EventId)> = Set::new("later/");
/// The words of titles that stand in the open.
pub const CALLED: Set<(String, EventId)> = Set::new("called/");
/// The events somebody was asked into and hasn't answered.
pub const INVITED: Set<(AccountNumber, EventId)> = Set::new("invited/");

pub const ZONES: Map<AccountNumber, String> = Map::new("zones/");
pub const SHOWN: Map<String, ShownRow> = Map::new("shown/");

pub const TABLES: &[Table] = &[
    LAST.table(),
    EVENTS.table(),
    SEATS.table(),
    MOVED.table(),
    ANSWERS.table(),
    CAME.table(),
    TOLD.table(),
    DONE.table(),
    TALKED.table(),
    ONCE.table(),
    RUNS.table(),
    ABOUT.table(),
    LATER.table(),
    CALLED.table(),
    INVITED.table(),
    ZONES.table(),
    SHOWN.table(),
];

pub(crate) fn of_time(event: EventId, time: Time) -> OfTime {
    (event, time.rule, time.n)
}

pub(crate) fn event(ctx: &QueryCtx, id: EventId) -> Result<EventRow, Error> {
    EVENTS.get(ctx, &id)?.ok_or_else(|| no_event(id))
}

pub(crate) fn no_event(id: EventId) -> Error {
    not_found(format!(
        "there is no event {id}: days answers what is on, each with its number"
    ))
}

pub(crate) fn seats(
    ctx: &QueryCtx,
    event: EventId,
) -> Result<Vec<(AccountNumber, SeatRow)>, Error> {
    let seats = SEATS.scan(ctx, SEATS.prefix_of(&event))?.into_iter();
    Ok(seats.map(|((_, account), seat)| (account, seat)).collect())
}

pub(crate) fn numbered(ctx: &ExecCtx) -> Result<EventId, Error> {
    let id = LAST.get(ctx)?.unwrap_or(0) + 1;
    LAST.put(ctx, &id);
    Ok(id)
}

impl EventRow {
    pub(crate) fn words(&self) -> Option<crate::Words> {
        match self.said.read()? {
            Said::Open(words) => Some(words),
            Said::Private(_) => None,
        }
    }

    /// Whether others are told only when its people are busy. What a later version wrote reads as so.
    pub(crate) fn is_private(&self) -> bool {
        self.words().is_none()
    }

    pub(crate) fn sealed(&self) -> Option<Sealed> {
        match self.said.read()? {
            Said::Private(words) => words,
            Said::Open(_) => None,
        }
    }

    /// Empty where it is private.
    pub(crate) fn title(&self) -> String {
        self.words().map(|words| words.title).unwrap_or_default()
    }
}

impl SeatRow {
    /// What an agent does there.
    pub(crate) fn work(&self) -> Option<Work> {
        self.work.as_ref()?.read()
    }
}
