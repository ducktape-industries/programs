use crate::{
    AccountNumber, After, Before, BlockId, Event, Hash, Note, Page, PageBlock, PageId, RunState,
    Shape, Version,
};
use store::{Map, Set};

/// One run as kept: its author, where it opened, whether it is open, and its blocks' shapes.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct RunRow {
    pub by: AccountNumber,
    pub from_seq: u64,
    pub height: u64,
    pub state: RunState,
    pub blocks: Vec<(BlockId, Before, After)>,
}

/// An author's last edit to a block: the page seq it landed at and the run it was in.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct Authored {
    pub to_seq: u64,
    pub run: u64,
}

/// Who removed a page, and the height it was removed at.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct Removed {
    pub by: AccountNumber,
    pub height: u64,
}

pub type Place = Option<crate::AccountNumber>;

pub const PAGES: Map<PageId, Page> = Map::new("page/");
pub const BLOCKS: Map<(PageId, BlockId), PageBlock> = Map::new("block/");
pub const FEED: Map<(PageId, u64), Event> = Map::new("feed/");
pub const PLACED: Set<(Place, PageId)> = Set::new("placed/");
pub const SHAPES: Map<Hash, Shape> = Map::new("shape/");
pub const RUNS: Map<(PageId, u64), RunRow> = Map::new("run/");
pub const LATEST: Set<(PageId, u64, u64)> = Set::new("latest/");
pub const OPEN_BLOCK: Map<(PageId, BlockId), AccountNumber> = Map::new("openblock/");
pub const FROZEN: Map<(PageId, u64), Version> = Map::new("frozen/");
pub const FROZEN_BLOCKS: Map<(PageId, u64, BlockId), Hash> = Map::new("frozenblock/");
pub const SEEN: Map<(AccountNumber, PageId), u64> = Map::new("seen/");
pub const NOTES: Map<(PageId, u64, u64), Note> = Map::new("notes/");
pub const REMOVED: Map<PageId, Removed> = Map::new("removed/");
pub const BLOCK_RUNS: Map<(PageId, BlockId, u64), u64> = Map::new("blockrun/");
pub const AUTHORS: Map<(PageId, BlockId, AccountNumber), Authored> = Map::new("author/");
pub const TITLE_WORDS: Set<(Place, String, u64, PageId)> = Set::new("title-word/");
pub const WORDS: Set<(Place, String, (u64, PageId, BlockId))> = Set::new("word/");
pub const WRITERS: Set<(PageId, AccountNumber)> = Set::new("writer/");
pub const WRITTEN_THROUGH: Map<PageId, u64> = Map::new("written-through/");
