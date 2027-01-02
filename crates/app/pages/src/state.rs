//! Everything pages keeps, keyed by page first: pages, blocks, the log and feed, a place's pages and
//! tree, runs and versions, writers, cursors, removed pages, the words
//! search reads, who keeps their place on a page to themselves and each page in other languages.
use personal_trait::keeping::Keepers;
use store::{Indexed, Item, Map, Set};

use crate::{
    AccountNumber, After, Before, BlockId, Event, Hash, Page, PageBlock, PageId, RunState, Shape,
    Splice, TranslatedWords, TranslationAsked, Version,
};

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

/// Who removed a page, and the height it was removed at.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct Removed {
    pub by: AccountNumber,
    pub height: u64,
}

/// A block in another language: the hash of the words it stands for, who put it so, and its words
/// there, none where they read the same.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct TranslatedRow {
    pub of: Hash,
    pub by: AccountNumber,
    pub words: Option<TranslatedWords>,
}

/// A page in another language: the last ask for it, how many there were, whether it is still under
/// way, and when nothing was left last, in milliseconds.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    borsh::BorshSerialize,
    borsh::BorshDeserialize,
    borsh::BorshSchema,
)]
pub struct TranslationRow {
    pub asked: Option<TranslationAsked>,
    pub times: u64,
    pub is_under_way: bool,
    pub whole: Option<u64>,
}

pub type Place = Option<crate::AccountNumber>;

pub const PAGES: Map<PageId, Page> = Map::new("page/");
pub const BLOCKS: Map<(PageId, BlockId), PageBlock> = Map::new("block/");
pub const ORDER: Map<(PageId, Option<BlockId>, Vec<u8>), BlockId> = Map::new("order/");
pub const LOG: Map<(PageId, BlockId, u64), Logged> = Map::new("log/");
pub const FEED: Map<(PageId, u64), Event> = Map::new("feed/");
pub const PLACED: Set<(Place, PageId)> = Set::new("placed/");
pub const PLACED_NEWEST_FIRST: Set<(Place, u64, PageId)> = Set::new("placed-newest/");
pub const NEWEST_FIRST_NOTED: Indexed = Indexed::new("placed-newest-noted");
pub const TREE: Map<(Place, Option<PageId>, Vec<u8>), PageId> = Map::new("tree/");
pub const SPOT: Map<PageId, Vec<u8>> = Map::new("spot/");
pub const SHAPES: Map<Hash, Shape> = Map::new("shape/");
pub const RUNS: Map<(PageId, u64), RunRow> = Map::new("run/");
pub const LATEST: Set<(PageId, u64, u64)> = Set::new("latest/");
pub const OPEN: Map<(PageId, AccountNumber), OpenRun> = Map::new("open/");
pub const OPEN_BLOCK: Map<(PageId, BlockId), AccountNumber> = Map::new("openblock/");
pub const FROZEN: Map<(PageId, u64), Version> = Map::new("frozen/");
pub const FROZEN_BLOCKS: Map<(PageId, u64, BlockId), Hash> = Map::new("frozenblock/");
pub const SEEN: Map<(AccountNumber, PageId), u64> = Map::new("seen/");
pub const REMOVED: Map<PageId, Removed> = Map::new("removed/");
pub const ALONE: Set<PageId> = Set::new("alone/");
pub const REMOVED_NEWEST_FIRST: Map<(AccountNumber, u64, PageId), Option<u64>> =
    Map::new("removed-newest/");
pub const BLOCK_RUNS: Map<(PageId, BlockId, u64), u64> = Map::new("blockrun/");
pub const AUTHORS: Map<(PageId, BlockId, AccountNumber), Authored> = Map::new("author/");
pub const HIGHEST_BLOCK: Map<PageId, BlockId> = Map::new("highest/");
pub const TITLE_WORDS: Set<(Place, String, u64, PageId)> = Set::new("title-word/");
pub const WORDS: Set<(Place, String, (u64, PageId, BlockId))> = Set::new("word/");
pub const WRITERS: Set<(PageId, AccountNumber)> = Set::new("writer/");
pub const WRITTEN_THROUGH: Map<PageId, u64> = Map::new("written-through/");
pub const WRITERS_PASS: Item<WritersPass> = Item::new("writers-pass");
pub const HIDDEN: Set<AccountNumber> = Set::new("hidden/");
pub const TRANSLATED: Map<(PageId, String, BlockId), TranslatedRow> = Map::new("translated/");
pub const TRANSLATIONS: Map<(PageId, String), TranslationRow> = Map::new("translation/");

pub(crate) const KEEPERS: Keepers = Keepers {
    kept: Map::new("keeper/"),
    learned: Item::new("keepers-learned"),
};

pub const TABLES: &[::program::schema::Table] = &[
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
    PAGES.table(),
    BLOCKS.table(),
    ORDER.table(),
    LOG.table(),
    FEED.table(),
    PLACED.table(),
    PLACED_NEWEST_FIRST.table(),
    NEWEST_FIRST_NOTED.table(),
    TREE.table(),
    SPOT.table(),
    SHAPES.table(),
    RUNS.table(),
    LATEST.table(),
    OPEN.table(),
    OPEN_BLOCK.table(),
    FROZEN.table(),
    FROZEN_BLOCKS.table(),
    SEEN.table(),
    REMOVED.table(),
    ALONE.table(),
    REMOVED_NEWEST_FIRST.table(),
    BLOCK_RUNS.table(),
    AUTHORS.table(),
    HIGHEST_BLOCK.table(),
    TITLE_WORDS.table(),
    WORDS.table(),
    WRITERS.table(),
    WRITTEN_THROUGH.table(),
    WRITERS_PASS.table(),
    HIDDEN.table(),
    TRANSLATED.table(),
    TRANSLATIONS.table(),
    KEEPERS.kept.table(),
    KEEPERS.learned.table(),
];
