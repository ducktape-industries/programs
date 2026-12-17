//! Current facts and immutable action rows. The navigation stacks index actions, not snapshots.
use crate::{Board, Change, Cursor, Object, Point, Receipt};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Delta {
    pub before: Option<Object>,
    pub after: Object,
}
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
pub const BOARDS: Map<u64, Board> = Map::new("b/");
pub const OBJECTS: Map<(u64, u64), Object> = Map::new("o/");
pub const VISIBLE: Set<(u64, u64)> = Set::new("v/");
pub const INK: Map<(u64, u64), Vec<Point>> = Map::new("ink/");
pub const WORDS: Set<(u64, String, u64)> = Set::new("w/");
pub const GROUPS: Set<(u64, String, u64)> = Set::new("g/");
pub const ATTACHED: Set<(u64, u64, u64)> = Set::new("a/");
pub const CLOCK: Item<u64> = Item::new("clock");
pub const TOUCHED: Map<(u64, u64), u64> = Map::new("t/");
pub const MINE: Set<(u64, u64, u64)> = Set::new("m/");
pub const RECEIPTS: Map<(u64, String), Receipt> = Map::new("r/");
pub const CHANGES: Map<(u64, u64), Change> = Map::new("c/");
pub const DELTAS: Map<(u64, u64, u64), Delta> = Map::new("d/");
pub const TITLES: Map<(u64, u64), Title> = Map::new("title/");
pub const CURSORS: Map<(u64, u64), Cursor> = Map::new("cursor/");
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
