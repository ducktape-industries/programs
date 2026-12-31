//! What tables keeps: of each table what it is made of (`HEADS`) apart from how far it is (`STANDS`),
//! which every write moves; its rows as they stand; and of each change what stood before, so that any
//! can be taken back and a client that holds the table reads only what moved. A value that stands inside
//! another is kept in an `Open`, so that it can gain a field.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::AccountNumber;
use store::{Item, Map, Set};

use crate::{Cell, Change, Column, Each, Made, Note, Row, View};

/// What a table is made of. Its columns and views name each other by number.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Head {
    pub name: String,
    pub by: AccountNumber,
    pub made: u64,
    pub columns: Each<Column>,
    pub gone: Each<Column>,
    pub last_column: u32,
    pub views: Each<View>,
    pub last_view: u64,
    /// The change that took it off.
    pub removed: Option<u64>,
}

/// How far a table is.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stand {
    pub change: u64,
    pub rows: u64,
    pub last_row: u64,
    pub at: u64,
    pub by: AccountNumber,
}

/// What became of a row in a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum How {
    Added = 0,
    Wrote = 1,
    Deleted = 2,
}

/// A cell as it was before a change.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Was {
    pub column: u32,
    pub cell: Cell,
    pub note: Option<Open<Note>>,
}

/// What a change wrote over in a row.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Before {
    pub how: How,
    /// The change that had added a row this one deleted.
    pub made: u64,
    pub cells: Vec<Was>,
}

/// A part of what a table is made of, before a change and after it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Piece {
    Name {
        was: String,
        now: String,
    } = 0,
    /// Its place among the columns, and none while it is not there.
    Place {
        column: u32,
        was: Option<u32>,
        now: Option<u32>,
    } = 1,
    Column {
        was: Open<Column>,
        now: Open<Column>,
    } = 2,
    View {
        view: u64,
        was: Option<Open<View>>,
        now: Option<Open<View>>,
    } = 3,
    /// Whether the table is off every list.
    Removed {
        was: bool,
    } = 4,
}

pub const LAST: Item<u64> = Item::new("last");
pub const HEADS: Map<u64, Head> = Map::new("t/");
pub const STANDS: Map<u64, Stand> = Map::new("s/");
/// The words of the names of the tables that stand.
pub const NAMES: Set<(String, u64)> = Set::new("w/");
/// The tables that stand and those somebody took off, the one made last first (`newest_first`).
pub const STANDING: Set<u64> = Set::new("on/");
pub const REMOVED: Set<u64> = Set::new("off/");
pub const ROWS: Map<(u64, u64), Row> = Map::packed("r/", "rs/");
/// Where a cell is from, by its table, row and column.
pub const NOTES: Map<(u64, u64, u32), Note> = Map::packed("n/", "ns/");
/// The change that wrote a cell last, by its table, row and column. A cell without one came with its
/// row.
pub const WROTE: Map<(u64, u64, u32), u64> = Map::packed("l/", "ls/");
/// A table's changes, the newest first (`newest_first`).
pub const CHANGES: Map<(u64, u64), Change> = Map::packed("c/", "cs/");
/// By table, change and row.
pub const BEFORE: Map<(u64, u64, u64), Before> = Map::packed("b/", "bs/");
/// The changes of one row that did not add it with others, the newest first.
pub const OF_ROW: Set<(u64, u64, u64)> = Set::packed("o/", "os/");
/// The changes one link asked for, the newest first.
pub const ASKED: Set<(u64, String, u64)> = Set::packed("a/", "as/");
pub const PIECES: Map<(u64, u64), Vec<Piece>> = Map::new("p/");
/// The screens somebody made, by their table and the change that wrote them.
pub const SCREENS: Map<(u64, u64), String> = Map::new("d/");
pub const LAST_KIND: Item<u64> = Item::new("last_kind");
/// The kinds of column somebody made.
pub const KINDS: Map<u64, Made> = Map::new("k/");
/// The kinds that new columns pick from and those taken out of that list, the newest first.
pub const OFFERED: Set<u64> = Set::new("ko/");
pub const WITHDRAWN: Set<u64> = Set::new("kw/");

pub const TABLES: &[program::schema::Table] = &[
    LAST.table(),
    HEADS.table(),
    STANDS.table(),
    NAMES.table(),
    STANDING.table(),
    REMOVED.table(),
    ROWS.table(),
    ROWS.packs_table(),
    NOTES.table(),
    NOTES.packs_table(),
    WROTE.table(),
    WROTE.packs_table(),
    CHANGES.table(),
    CHANGES.packs_table(),
    BEFORE.table(),
    BEFORE.packs_table(),
    OF_ROW.table(),
    OF_ROW.packs_table(),
    ASKED.table(),
    ASKED.packs_table(),
    PIECES.table(),
    SCREENS.table(),
    LAST_KIND.table(),
    KINDS.table(),
    OFFERED.table(),
    WITHDRAWN.table(),
];

/// A number that is counted up, a change's or a table's, in a key whose rows are read from the newest
/// on, and back.
pub fn newest_first(number: u64) -> u64 {
    u64::MAX - number
}
