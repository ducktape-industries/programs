//! Everything the scheduler keeps: each entry by its id until it applies or is cancelled, the
//! entries still due by height or by time and id, whom a refused run is told to, the entries a call
//! booked, the last run, what each program a waiting entry names became, the line of work nobody
//! waits for with the entry whose turn it is, and the queues of who booked what.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, ProgramId};
use store::{Item, Map, Renamed, Set};

use crate::{Entry, EntryId, When};

pub const ENTRIES: Map<EntryId, Entry> = Map::new("entry/");
pub const DUE: Set<(u64, EntryId)> = Set::new("due/");
pub const TIMED: Set<(u64, EntryId)> = Set::new("timed/");
pub const TIMES: Map<EntryId, u64> = Map::new("time/");
pub const TOLD: Map<EntryId, Vec<u8>> = Map::new("told/");
pub const CALLED: Set<EntryId> = Set::new("called/");
pub const LAST_RUN: Item<(When, EntryId)> = Item::new("last-run");
pub const START: Item<Start> = Item::new("start");
pub const NEXT: Item<EntryId> = Item::new("next");
pub const NAMES: Renamed = Renamed::new("program-name/");
/// One row read whole, not a row each: a run takes the first out and puts one behind, and a scan for
/// the first would walk past each row taken out before.
pub const LINE: Item<Vec<InTurn>> = Item::new("line");
pub const TURN: Item<EntryId> = Item::new("turn");
pub const QUEUED: Map<EntryId, Queued> = Map::new("queued/");
pub const QUEUES: Set<(Option<AccountNumber>, u8, u64, EntryId)> = Set::new("queues/");
/// The oldest of each queue.
pub const HEADS: Map<(Option<AccountNumber>, u8), (u64, EntryId)> = Map::new("heads/");
/// The heads that have no turn yet.
pub const AHEAD: Set<(u8, u64, EntryId)> = Set::new("ahead/");
pub const TURNS: Map<u64, EntryId> = Map::new("turns/");
pub const GIVEN: Item<Given> = Item::new("given");
pub const NOTED: Item<Noted> = Item::new("noted");

/// By which clock a run comes, and when.
pub type Comes = (u8, u64);
pub const BY_HEIGHT: u8 = 0;
pub const BY_TIME: u8 = 1;

#[derive(Clone, Copy, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Queued {
    pub account: Option<AccountNumber>,
    pub comes: Comes,
    pub turn: Option<u64>,
}

#[derive(Clone, Copy, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Given {
    /// The last turn given, and the last one given by when a run last ended.
    pub last: u64,
    pub by_then: u64,
    /// The last turn a run had, and the block it ended in.
    pub had: u64,
    pub block: u64,
    /// In that block, the last run that came with no turn left (`queues::comes_last`).
    pub came_last: Option<(When, EntryId)>,
    /// No run waits with a turn up to this one.
    pub settled: u64,
    /// By each clock, the run up to which every head has a turn.
    pub came: [(u64, EntryId); 2],
}

/// Which entries stand in the queues.
#[derive(Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Noted {
    SinceTheWalkBegan,
    All,
}

/// Where this code began to run missed entries and to drop applied ones: at `height`, with the
/// entries below `entry` still to look through from `swept`.
#[derive(Clone, Copy, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Start {
    pub height: u64,
    pub entry: EntryId,
    pub swept: EntryId,
}

/// A program that waits for its turn, and the op of its own it runs then.
#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct InTurn {
    pub program: ProgramId,
    pub payload: Vec<u8>,
}
