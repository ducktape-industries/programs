//! Everything pages keeps, each table keyed by page first: pages, their blocks, each parent's
//! children in order, each block's recent text edits, each page's feed, and the pages of a place.
use store::{Map, Set};

use crate::{Block, BlockId, Event, Page, PageId, Splice};

/// The edits that made one revision of a block, and the height they landed at.
#[derive(
    Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema,
)]
pub struct Logged {
    pub height: u64,
    pub edits: Vec<Splice>,
}

pub type Place = Option<crate::AccountNumber>;

pub const PAGES: Map<PageId, Page> = Map::new("page/");
pub const BLOCKS: Map<(PageId, BlockId), Block> = Map::new("block/");
pub const ORDER: Map<(PageId, Option<BlockId>, Vec<u8>), BlockId> = Map::new("order/");
pub const LOG: Map<(PageId, BlockId, u64), Logged> = Map::new("log/");
pub const FEED: Map<(PageId, u64), Event> = Map::new("feed/");
pub const PLACED: Set<(Place, PageId)> = Set::new("placed/");

pub const TABLES: &[::program::schema::Table] = &[
    PAGES.table(),
    BLOCKS.table(),
    ORDER.table(),
    LOG.table(),
    FEED.table(),
    PLACED.table(),
];
