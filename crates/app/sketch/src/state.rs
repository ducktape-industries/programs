//! Current facts and immutable action rows. The navigation stacks index actions, not snapshots.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub(crate) use sketch_contract::{
    ATTACHED, BOARDS, CHANGES, CURSORS, DELTAS, Delta, GROUPS, INK, MINE, OBJECTS, RECEIPTS,
    VISIBLE, WORDS,
};

use store::{Item, Map};

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Title {
    pub before: String,
    pub after: String,
    pub origin: u64,
}
#[derive(Clone, Debug, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Entry {
    pub previous: Option<u64>,
    pub next: Option<u64>,
    pub undone: bool,
}

pub const LAST: Item<u64> = Item::new("last");
pub const CLOCK: Item<u64> = Item::new("clock");
pub const TOUCHED: Map<(u64, u64), u64> = Map::new("t/");
pub const TITLES: Map<(u64, u64), Title> = Map::new("title/");
pub const ENTRIES: Map<(u64, u64), Entry> = Map::new("e/");

pub const TABLES: &[program::schema::Table] = &[
    LAST.table(),
    BOARDS.table(),
    OBJECTS.table(),
    VISIBLE.table(),
    INK.table(),
    WORDS.table(),
    GROUPS.table(),
    ATTACHED.table(),
    CLOCK.table(),
    TOUCHED.table(),
    MINE.table(),
    RECEIPTS.table(),
    CHANGES.table(),
    DELTAS.table(),
    TITLES.table(),
    CURSORS.table(),
    ENTRIES.table(),
];
