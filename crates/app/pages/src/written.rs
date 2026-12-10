//! What a block of pages wrote of what a reader holds, each read again alone: the pages whose row,
//! title, removal or spot it wrote (SpotsOf), and the blocks of a page whose editor it wrote.
use std::collections::BTreeSet;

use crate::state::{BLOCKS, OPEN_BLOCK, PAGES, REMOVED, SPOT};
use crate::{BlockId, PageId, TITLE};

pub fn pages(keys: &[Vec<u8>]) -> BTreeSet<PageId> {
    let mut written = BTreeSet::new();
    for key in keys {
        written.extend(PAGES.key_of(key).ok());
        written.extend(REMOVED.key_of(key).ok());
        written.extend(SPOT.key_of(key).ok());
        let title = BLOCKS.key_of(key).ok().filter(|(_, block)| *block == TITLE);
        written.extend(title.map(|(page, _)| page));
    }
    written
}

pub fn editing(keys: &[Vec<u8>], page: PageId) -> BTreeSet<BlockId> {
    (keys.iter())
        .filter_map(|key| OPEN_BLOCK.key_of(key).ok())
        .filter(|(at, _)| *at == page)
        .map(|(_, block)| block)
        .collect()
}
