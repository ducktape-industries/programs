//! What calendar takes and answers: when something takes place, who is in it, and one time of it as it
//! stands. A clock crosses as people write it, `2027-02-04 15:00`, and a moment beside it in Unix ms.
use abi::AccountNumber;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use encryption_role::Sealed;
use store::standings::Stage;

pub type EventId = u64;

/// One of an event's times: the rule it takes place by and its number under it, both from 1. Rule 0 has
/// the times that were made outside of any rule, by `do_now`. A name is never used for another occasion.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct Time {
    pub rule: u32,
    pub n: u32,
}

/// Rule 0.
pub const OUTSIDE: u32 = 0;

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct When {
    /// `2027-02-04 15:00`, or `2027-02-04` for whole days.
    pub starts: String,
    /// As `starts`; for whole days the last one. Left out for what takes no time of its own.
    pub ends: Option<String>,
    /// The zone that clock is of, such as `Pacific/Auckland`. Left out, the one its sender told.
    pub zone: Option<String>,
    /// The rule it takes place again by, as calendars write it: `FREQ=WEEKLY;BYDAY=TH`.
    pub repeats: Option<String>,
}

/// An agent and what it does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Does {
    pub agent: AccountNumber,
    pub work: String,
}

/// Where one time of an event goes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Moved {
    pub event: EventId,
    pub time: Time,
    pub starts: String,
    pub ends: Option<String>,
    /// Whose clock that is: where it is left out, that of the event's own zone, which it keeps.
    pub zone: Option<String>,
}

/// A text somebody writes at length, and the whole of what it was written over.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Rewritten {
    pub text: String,
    pub over: String,
}

abi::words! {
    pub enum Answer {
        Yes = 0,
        Maybe = 1,
        No = 2,
    }
}

/// A pattern and the numbers it covers: from its first time's on, up to where the next one goes on. One
/// that goes until its first covers none: another took its place before that time came, and it still says
/// what its numbers stood for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stretch {
    pub rule: u32,
    pub first: u32,
    pub when: When,
    pub until: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Words {
    pub title: String,
    pub about: String,
    /// A duck:// link to a room, or where it is in words.
    pub place: String,
    /// What the event is about: duck:// links, and plain web addresses.
    pub links: Vec<String>,
}

pub fn is_link(text: &str) -> bool {
    text.starts_with("duck://")
}

/// The distinct addresses in an event, the thing it is about first and the room last.
pub fn in_event<'a>(with: Option<&'a str>, links: &'a [String], place: &'a str) -> Vec<&'a str> {
    let room = Some(place).filter(|place| is_link(place));
    let mut all = Vec::new();
    for link in with
        .into_iter()
        .chain(links.iter().map(String::as_str))
        .chain(room)
    {
        if !all.contains(&link) {
            all.push(link);
        }
    }
    all
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Said {
    Open(Words) = 0,
    /// Of a private event: the bytes its people's devices open, and none before one of them wrote any.
    Private(Option<Sealed>) = 1,
}

/// Who did something, and when (Unix ms).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Stamp {
    pub by: AccountNumber,
    pub at: u64,
}

/// What an agent does in an event, and who wrote that.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Work {
    pub does: String,
    pub by: AccountNumber,
}

/// Somebody in an event.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Seat {
    pub account: AccountNumber,
    /// Who brought them in.
    pub by: AccountNumber,
    /// What they said for every time.
    pub answer: Option<Answer>,
    pub work: Option<Open<Work>>,
    /// The zone they told others.
    pub zone: Option<String>,
}

/// How far what has to be done by an event is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Due {
    /// The link of the thing it is about.
    pub with: Option<String>,
    /// How far that thing is, as its own program says, where that is what ends it; else over once
    /// somebody marked it done. Over is no promise that it was done: a task may be cancelled.
    pub stands: Open<Stage>,
    /// It is over with the thing, so nobody marks it.
    pub by_the_thing: bool,
    /// Who marked it done.
    pub marked: Option<Stamp>,
}

/// An event that comes before another or after it, by what it is at a glance.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Step {
    pub event: EventId,
    pub time: Time,
    /// Empty where it is private.
    pub title: String,
    pub starts: String,
    pub from: u64,
    pub to: u64,
    pub is_whole_days: bool,
    /// How far it is, where it is something due.
    pub due: Option<Open<Due>>,
    /// It holds nothing back: it is past or called off, or what was due is over.
    pub is_over: bool,
    /// The first of those in it.
    pub people: Vec<AccountNumber>,
}

/// An event, whichever of its times is meant.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Event {
    pub event: EventId,
    pub said: Open<Said>,
    /// How often its words were written, which `seal` takes as `over`.
    pub revision: u32,
    /// Who wrote them last.
    pub worded: Stamp,
    pub made: Stamp,
    /// The link of what asked for it.
    pub from: Option<String>,
    pub stretches: Vec<Open<Stretch>>,
    /// Who called all of it off, and from when on.
    pub off: Option<Stamp>,
    /// The first of them; `people` has everyone.
    pub people: Vec<Open<Seat>>,
    pub in_it: u32,
    /// It is something due, and has no end.
    pub is_due: bool,
    /// The link of the thing that has to be done.
    pub with: Option<String>,
    /// The events it comes after, and those that come after it.
    pub after: Vec<EventId>,
    pub later: Vec<EventId>,
}

abi::words! {
    /// How far an agent is with what it was asked for one time of an event.
    pub enum Far {
        /// It was asked, and nothing says what became of that.
        Asked = 0,
        Works = 1,
        /// It goes on once something else is done, which `why` names.
        Waits = 2,
        /// It said something: `said`.
        Said = 3,
        /// Nothing came of it: `why`.
        NotDone = 4,
    }
}

/// What came of asking an agent for one time of an event.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Came {
    pub asked: u64,
    pub far: Far,
    /// The first line of what it posted there last, before anybody else spoke.
    pub said: Option<String>,
    /// The number of that post at the time's conversation.
    pub seq: Option<u64>,
    pub why: Option<String>,
    /// The instant (Unix ms) named by `why` for a wait until a booked time.
    pub booked_for: Later<Option<u64>>,
}

/// Somebody in one time of an event.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct There {
    pub account: AccountNumber,
    /// What they said for this time, else for all of them.
    pub answer: Option<Answer>,
    /// What an agent does there.
    pub does: Option<String>,
    pub came: Option<Open<Came>>,
}

abi::words! {
    pub enum Stands {
        /// It takes place, or took place.
        On = 0,
        CalledOff = 1,
        /// Its rule was changed before it came, or the event was called off as a whole.
        NoLonger = 2,
    }
}

/// One time of an event as it stands, on the clock of the zone that was asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shown {
    pub event: EventId,
    pub time: Time,
    /// Empty where it is private.
    pub title: String,
    pub is_private: bool,
    /// Of a private event: its words, for the devices of its people to open. None before one of them
    /// wrote any.
    pub sealed: Option<Sealed>,
    pub starts: String,
    /// Of whole days the last.
    pub ends: String,
    pub from: u64,
    pub to: u64,
    pub is_whole_days: bool,
    pub repeats: bool,
    /// It isn't where its rule has it.
    pub is_moved: bool,
    pub stands: Stands,
    /// It takes no more posts: the talk goes on at a later time.
    pub is_over: bool,
    pub place: String,
    /// The first of them, those that were asked for before the others.
    pub people: Vec<Open<There>>,
    pub in_it: u32,
    pub due: Option<Open<Due>>,
    /// The events it comes after, how many of them are over, and whether it begins before one of them
    /// is.
    pub after: Vec<EventId>,
    pub over: u32,
    pub is_early: bool,
    /// How many distinct links it holds, including its room and what has to be done. Zero for private events.
    pub holds: u32,
}

/// A thing of another program that has a date, on the clock of the zone that was asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    /// The address of the list it is of.
    pub list: String,
    pub address: String,
    pub title: String,
    pub starts: String,
    pub ends: String,
    pub from: u64,
    pub to: u64,
    pub is_whole_days: bool,
    /// It can be moved: `Moves` of its program (the trait `dated`) gives the op.
    pub moves: bool,
    /// What can't be read of when it takes place, where it stands on its first date alone.
    pub unread: Option<String>,
    /// Whose it is, where its list keeps what is somebody's.
    pub whose: Vec<AccountNumber>,
    /// How far it is, where it has to be done by its date.
    pub due: Option<Open<Stage>>,
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Item {
    Event(Shown) = 0,
    Listed(Listed) = 1,
    Silent(Silent) = 2,
}

/// A list that things on these days are missing of, and why.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Silent {
    pub list: String,
    pub why: String,
}

/// One time with the event it is of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Whole {
    pub shown: Shown,
    pub event: Event,
    /// Who changed when this one time takes place, or called it off.
    pub changed: Option<Stamp>,
    /// What comes before it and after it, in the order it takes place.
    pub before: Vec<Open<Step>>,
    pub later: Vec<Open<Step>>,
    /// When this time takes place by its rule, and the rule as it goes on from there: what `set_when`
    /// takes, from this time on, to leave all of it as it is. None for a time in no rule in force.
    pub goes_on: Option<When>,
}

/// Where a time would go that comes too early once another moves.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shift {
    /// As `move` takes it, on the clock of the zone that was asked with, else of its event's.
    pub to: Moved,
    /// Empty where it is private.
    pub title: String,
    /// Where it is now, on the same clock.
    pub starts: String,
    pub from: u64,
    /// When it would begin.
    pub at: u64,
    pub is_whole_days: bool,
    /// The first of those in it.
    pub people: Vec<AccountNumber>,
    /// Who of them has something else then.
    pub busy: Vec<AccountNumber>,
    /// The agent whose work it is that doesn't answer whoever asks, so they can't move it.
    pub kept_by: Option<AccountNumber>,
}

/// What would come too early, the soonest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shifted {
    pub shifts: Vec<Open<Shift>>,
    /// There are more than one `move` takes; ask again once these are moved.
    pub more: bool,
}

/// When everyone asked about is free.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Slot {
    pub starts: String,
    pub ends: String,
    pub from: u64,
    pub to: u64,
}

/// The zones whose clock is alike, and the release of the table they are read from.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Zones {
    pub names: Vec<String>,
    pub release: String,
}

/// What a program makes of words somebody pasted, such as the address of a public calendar.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Takes {
    /// It brings what the address leads to here once the reader sends it this op of its own.
    ByOp {
        program: String,
        op: Vec<u8>,
    } = 0,
    Here(Brought) = 1,
    /// It reads such an address, and doesn't take this one, for this reason.
    Not {
        program: String,
        why: String,
    } = 2,
}

/// What an address led to, which a program of this network keeps.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    pub program: String,
    /// The list its dates are, once anything in it has one.
    pub list: Option<Open<List>>,
    /// Why nothing of it was read yet, where that is so.
    pub silent: Option<String>,
    /// The program's op by which the reader has it brought no more, where they may.
    pub lets_go: Option<Vec<u8>>,
}

/// A list of another program's things, and whether it stands on everyone's calendar.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct List {
    pub address: String,
    pub name: String,
    /// Its things are somebody's: it stands wherever their owners are asked for, until it is hidden.
    pub is_somebodys: bool,
    pub shown: Option<Stamp>,
    pub hidden: Option<Stamp>,
    /// Why its program answers nothing of it now.
    pub silent: Later<Option<String>>,
}
