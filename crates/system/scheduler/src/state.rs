//! Everything the scheduler keeps: each entry by its id, kept after it runs with its receipt,
//! the entries still due by height or by time and id, the time of each booked for one, whom a refused
//! run is told to, the id the next entry takes, and the entries not yet run that name each program.
use store::{Item, Map, Mentions, Set};

use crate::{Entry, EntryId};

pub const ENTRIES: Map<EntryId, Entry> = Map::new("entry/");
pub const DUE: Set<(u64, EntryId)> = Set::new("due/");
pub const TIMED: Set<(u64, EntryId)> = Set::new("timed/");
pub const TIMES: Map<EntryId, u64> = Map::new("time/");
pub const TOLD: Map<EntryId, Vec<u8>> = Map::new("told/");
pub const NEXT: Item<EntryId> = Item::new("next");
pub const NAMING: Mentions<EntryId> = Mentions::new("named/", "named-walk");
