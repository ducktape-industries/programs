//! Every table the workspace keeps: folders, entries and each level's order, folders by name, each
//! filed entry's arrival, what programs register (by address, Ungrouped, per member, which register
//! every resource), each kept folder's owner, whom what ended in one is kept for, and keep hooks.
use ::program::Range;
pub(crate) use hierarchy_contract::{
    ARRIVED, ENDED_KEPT, ENTRIES, ENTRY, FOLDERS, Holder, KEPT_FOLDERS, LAST_ARRIVAL, ORDER,
    PERSONAL, UNGROUPED,
};
use store::{Item, Map, Set};

use crate::{FolderId, Hooks, Registered};

pub const NEXT: Item<FolderId> = Item::new("next");
pub const NAMED: Set<(Option<FolderId>, String, FolderId)> = Set::new("n/");
pub const ARRIVAL: Map<(String, String), u64> = Map::new("r/");
pub const REGISTERED: Map<(String, String), Registered> = Map::new("g/");
pub const LAST_REGISTERED: Item<u64> = Item::new("registered");
pub const REGISTERS: Set<String> = Set::new("s/");
pub const KEEPING: Map<String, Hooks> = Map::new("h/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    NEXT.table(),
    FOLDERS.table(),
    ENTRIES.table(),
    NAMED.table(),
    LAST_ARRIVAL.table(),
    ARRIVED.table(),
    ARRIVAL.table(),
    ORDER.table(),
    REGISTERED.table(),
    LAST_REGISTERED.table(),
    UNGROUPED.table(),
    PERSONAL.table(),
    REGISTERS.table(),
    KEPT_FOLDERS.table(),
    KEEPING.table(),
    ENDED_KEPT.table(),
];

pub(crate) fn held_by_entries_of(program: &str) -> Range {
    ORDER.prefix_of(&(ENTRY, program.to_owned()))
}

pub(crate) fn beneath(mut key: Vec<u8>) -> Range {
    let terminator = 2;
    key.truncate(key.len() - terminator);
    Range::prefix(key)
}
