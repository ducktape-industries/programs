use crate::{Board, Change, Cursor, Object, Point, Receipt};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Set};

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Delta {
    pub before: Option<Object>,
    pub after: Object,
}
pub const BOARDS: Map<u64, Board> = Map::new("b/");
pub const OBJECTS: Map<(u64, u64), Object> = Map::new("o/");
pub const VISIBLE: Set<(u64, u64)> = Set::new("v/");
pub const INK: Map<(u64, u64), Vec<Point>> = Map::new("ink/");
pub const WORDS: Set<(u64, String, u64)> = Set::new("w/");
pub const GROUPS: Set<(u64, String, u64)> = Set::new("g/");
pub const ATTACHED: Set<(u64, u64, u64)> = Set::new("a/");
pub const MINE: Set<(u64, u64, u64)> = Set::new("m/");
pub const RECEIPTS: Map<(u64, String), Receipt> = Map::new("r/");
pub const CHANGES: Map<(u64, u64), Change> = Map::new("c/");
pub const DELTAS: Map<(u64, u64, u64), Delta> = Map::new("d/");
pub const CURSORS: Map<(u64, u64), Cursor> = Map::new("cursor/");
