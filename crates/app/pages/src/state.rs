//! Everything pages keeps, keyed by page first: pages, blocks and order, the log and feed, a place's
//! pages and tree, runs and versions over shared shapes, each block's runs and authors, each page's
//! writers, cursors, comment threads, followers, removed pages and the words search reads.
use hierarchy_contract::keeping::Keepers;
pub(crate) use pages_contract::{
    AUTHORS, Authored, BLOCK_RUNS, BLOCKS, FEED, FROZEN, FROZEN_BLOCKS, LATEST, NOTES, OPEN_BLOCK,
    PAGES, PLACED, REMOVED, RUNS, Removed, RunRow, SEEN, SHAPES, TITLE_WORDS, WORDS, WRITERS,
    WRITTEN_THROUGH,
};
use store::{Item, Map, Set};

use crate::{AccountNumber, BlockId, PageId, Splice, Thread};

/// The edits that made one revision of a block, and the height they landed at.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct Logged {
    pub height: u64,
    pub edits: Vec<Splice>,
}

/// An author's open run on a page and the seq of its latest edit.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct OpenRun {
    pub run: u64,
    pub to_seq: u64,
}

/// Where a writers pass stands: its page, that page's seq, its last run read, and whether every
/// page it has passed was whole already.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct WritersPass {
    pub page: PageId,
    pub seq: u64,
    pub after: Option<Vec<u8>>,
    pub every_page_was_whole: bool,
}
pub const ORDER: Map<(PageId, Option<BlockId>, Vec<u8>), BlockId> = Map::new("order/");
pub const LOG: Map<(PageId, BlockId, u64), Logged> = Map::new("log/");
pub const OPEN: Map<(PageId, AccountNumber), OpenRun> = Map::new("open/");
pub const THREADS: Map<(PageId, u64), Thread> = Map::new("threads/");
pub const RESOLVED: Set<(PageId, u64)> = Set::new("resolved/");
pub const ON_BLOCK: Set<(PageId, BlockId, u64)> = Set::new("onblock/");
pub const ALONE: Set<PageId> = Set::new("alone/");
pub const FOLLOWERS: Set<(PageId, AccountNumber)> = Set::new("follower/");
pub const ANSWERED: Map<(PageId, u64), Vec<AccountNumber>> = Map::new("answered/");
pub const HIGHEST_BLOCK: Map<PageId, BlockId> = Map::new("highest/");
pub const WRITERS_PASS: Item<WritersPass> = Item::new("writers-pass");

pub(crate) const KEEPERS: Keepers = Keepers {
    kept: Map::new("keeper/"),
    learned: Item::new("keepers-learned"),
};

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
    THREADS.table(),
    RESOLVED.table(),
    ON_BLOCK.table(),
    NOTES.table(),
    REMOVED.table(),
    ALONE.table(),
    BLOCK_RUNS.table(),
    AUTHORS.table(),
    FOLLOWERS.table(),
    ANSWERED.table(),
    HIGHEST_BLOCK.table(),
    TITLE_WORDS.table(),
    WORDS.table(),
    WRITERS.table(),
    WRITTEN_THROUGH.table(),
    WRITERS_PASS.table(),
    crate::held::HANDED_THROUGH.table(),
    KEEPERS.kept.table(),
    KEEPERS.learned.table(),
];
