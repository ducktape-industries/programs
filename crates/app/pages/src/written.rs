//! What was written after the page seq a remover had read: a block someone has since put words in,
//! or put a block under, is not the block he meant to remove. Words go where the same op cuts and
//! joins their block to.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, QueryCtx, invalid, stale};

use crate::state::FEED;
use crate::{BlockEdit, BlockId, Change, Page};

#[derive(Default)]
struct Since {
    words_in: BTreeSet<BlockId>,
    placed: BTreeSet<BlockId>,
}

/// What was written after each seq an op's removals name.
pub(crate) struct Written(BTreeMap<u64, Since>);

impl Written {
    pub(crate) fn read(ctx: &QueryCtx, page: &Page, edits: &[BlockEdit]) -> Result<Self, Error> {
        let mut after = BTreeMap::new();
        for edit in edits {
            let BlockEdit::RemoveAsRead { seq, .. } = edit else {
                continue;
            };
            if !after.contains_key(seq) {
                after.insert(*seq, since(ctx, page, *seq)?);
            }
        }
        let mut written = Self(after);
        written.follow(edits);
        Ok(written)
    }

    fn follow(&mut self, edits: &[BlockEdit]) {
        for edit in edits {
            let (from, to) = match edit {
                BlockEdit::Split { block, new, .. } => (block, new),
                BlockEdit::Join { block, into } => (block, into),
                _ => continue,
            };
            for since in self.0.values_mut() {
                if since.words_in.contains(from) {
                    since.words_in.insert(*to);
                }
            }
        }
    }

    pub(crate) fn after(&self, seq: u64, going: &[BlockId]) -> bool {
        let Some(since) = self.0.get(&seq) else {
            return false;
        };
        let words = going.iter().any(|block| since.words_in.contains(block));
        words || (going.iter().skip(1)).any(|under| since.placed.contains(under))
    }
}

fn since(ctx: &QueryCtx, page: &Page, seq: u64) -> Result<Since, Error> {
    if seq > page.seq {
        return Err(invalid(format!(
            "page {} is at seq {}, not yet {seq}",
            page.id, page.seq
        )));
    }
    let mut since = Since::default();
    if seq == page.seq {
        return Ok(since);
    }
    if !FEED.has(ctx, &(page.id, seq + 1)) {
        return Err(stale(format!(
            "page {} no longer keeps the edits made since seq {seq}: read it again",
            page.id
        )));
    }
    let after = FEED.prefix_of(&page.id).after(FEED.key(&(page.id, seq)));
    for (_, event) in FEED.scan(ctx, after)? {
        for change in event.changes {
            match change {
                Change::Inserted(row) => {
                    since.words_in.insert(row.id);
                }
                Change::Text { block, edits, .. } => {
                    if edits.iter().any(|splice| !splice.insert.is_empty()) {
                        since.words_in.insert(block);
                    }
                }
                Change::Moved { block, .. } => {
                    since.placed.insert(block);
                }
                Change::Marked { .. }
                | Change::Removed { .. }
                | Change::Kind { .. }
                | Change::Checked { .. } => {}
            }
        }
    }
    Ok(since)
}
