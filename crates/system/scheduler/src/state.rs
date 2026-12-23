//! Everything the scheduler keeps: each entry by its id until it applies or is cancelled, the
//! entries still due by height or by time and id, whom a refused run is told to, the last run, and
//! the entries not yet run that name each program.
use store::{Item, Map, Mentions, Set};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{Entry, EntryId, When};

pub const ENTRIES: Map<EntryId, Entry> = Map::new("entry/");
pub const DUE: Set<(u64, EntryId)> = Set::new("due/");
pub const TIMED: Set<(u64, EntryId)> = Set::new("timed/");
pub const TIMES: Map<EntryId, u64> = Map::new("time/");
pub const TOLD: Map<EntryId, Vec<u8>> = Map::new("told/");
pub const LAST_RUN: Item<(When, EntryId)> = Item::new("last-run");
pub const START: Item<Start> = Item::new("start");
pub const NEXT: Item<EntryId> = Item::new("next");
pub const NAMING: Mentions<EntryId> = Mentions::new("named/", "named-walk");

/// Where this code began to run missed entries and to drop applied ones: at `height`, with the
/// entries below `entry` still to look through from `swept`.
#[derive(Clone, Copy, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Start {
    pub height: u64,
    pub entry: EntryId,
    pub swept: EntryId,
}
