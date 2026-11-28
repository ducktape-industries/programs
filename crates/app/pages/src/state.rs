//! Everything pages keeps, keyed by page first: pages, blocks and order, the log and feed, a place's
//! pages and tree, runs and versions over shared shapes, each block's runs and authors, cursors,
//! comment threads with whom each note answered, followers and removed pages.
use store::{Map, Set};

use crate::{
    AccountNumber, After, Before, Block, BlockId, Event, Hash, Marked, Note, Page, PageId,
    RunState, Shape, Splice, Thread, Version,
};

/// A comment thread as kept in the old rows, its resolved mark inside, until MoveThreads moves it.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct ResolvableThread {
    pub thread: u64,
    pub block: BlockId,
    pub by: AccountNumber,
    pub height: u64,
    pub resolved: bool,
    pub notes: u64,
}

/// A note as kept in the old rows, before notes kept their block's time, until MoveNotes moves it.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct KeptNote {
    pub n: u64,
    pub by: AccountNumber,
    pub height: u64,
    pub text: String,
    pub marks: Vec<Marked>,
}

/// The edits that made one revision of a block, and the height they landed at.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct Logged {
    pub height: u64,
    pub edits: Vec<Splice>,
}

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

/// An author's open run on a page and the seq of its latest edit.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct OpenRun {
    pub run: u64,
    pub to_seq: u64,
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
pub const BLOCKS: Map<(PageId, BlockId), Block> = Map::new("block/");
pub const ORDER: Map<(PageId, Option<BlockId>, Vec<u8>), BlockId> = Map::new("order/");
pub const LOG: Map<(PageId, BlockId, u64), Logged> = Map::new("log/");
pub const FEED: Map<(PageId, u64), Event> = Map::new("feed/");
pub const PLACED: Set<(Place, PageId)> = Set::new("placed/");
pub const SHAPES: Map<Hash, Shape> = Map::new("shape/");
pub const RUNS: Map<(PageId, u64), RunRow> = Map::new("run/");
pub const LATEST: Set<(PageId, u64, u64)> = Set::new("latest/");
pub const OPEN: Map<(PageId, AccountNumber), OpenRun> = Map::new("open/");
pub const OPEN_BLOCK: Map<(PageId, BlockId), AccountNumber> = Map::new("openblock/");
pub const FROZEN: Map<(PageId, u64), Version> = Map::new("frozen/");
pub const FROZEN_BLOCKS: Map<(PageId, u64, BlockId), Hash> = Map::new("frozenblock/");
pub const SEEN: Map<(AccountNumber, PageId), u64> = Map::new("seen/");
pub const RESOLVABLE_THREADS: Map<(PageId, u64), ResolvableThread> = Map::new("thread/");
pub const THREADS: Map<(PageId, u64), Thread> = Map::new("threads/");
pub const RESOLVED: Set<(PageId, u64)> = Set::new("resolved/");
pub const ON_BLOCK: Set<(PageId, BlockId, u64)> = Set::new("onblock/");
pub const KEPT_NOTES: Map<(PageId, u64, u64), KeptNote> = Map::new("note/");
pub const NOTES: Map<(PageId, u64, u64), Note> = Map::new("notes/");
pub const REMOVED: Map<PageId, Removed> = Map::new("removed/");
pub const BLOCK_RUNS: Map<(PageId, BlockId, u64), u64> = Map::new("blockrun/");
pub const AUTHORS: Map<(PageId, BlockId, AccountNumber), Authored> = Map::new("author/");
pub const TREE: Map<(Place, Option<PageId>, Vec<u8>), PageId> = Map::new("tree/");
pub const SPOT: Map<PageId, Vec<u8>> = Map::new("spot/");
pub const FOLLOWERS: Set<(PageId, AccountNumber)> = Set::new("follower/");
pub const ANSWERED: Map<(PageId, u64), Vec<AccountNumber>> = Map::new("answered/");

pub const TABLES: &[::program::schema::Table] = &[
    PAGES.table(),
    BLOCKS.table(),
    ORDER.table(),
    LOG.table(),
    FEED.table(),
    PLACED.table(),
    SHAPES.table(),
    RUNS.table(),
    LATEST.table(),
    OPEN.table(),
    OPEN_BLOCK.table(),
    FROZEN.table(),
    FROZEN_BLOCKS.table(),
    SEEN.table(),
    RESOLVABLE_THREADS.table(),
    THREADS.table(),
    RESOLVED.table(),
    ON_BLOCK.table(),
    KEPT_NOTES.table(),
    NOTES.table(),
    REMOVED.table(),
    BLOCK_RUNS.table(),
    AUTHORS.table(),
    TREE.table(),
    SPOT.table(),
    FOLLOWERS.table(),
    ANSWERED.table(),
];
