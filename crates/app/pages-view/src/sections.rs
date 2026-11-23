//! A page's sections as their headings show them: each heading's blocks to the next heading of its
//! level or above, everyone who wrote in them and the blocks others changed since the reader read.
use std::collections::BTreeMap;

use pages::BlockId;

use crate::Pages;
use crate::doc::Row;
use crate::md::Kind;
use crate::sync::Authors;

/// One heading's section: its blocks, who wrote in them (the latest edit first) and the blocks
/// someone else edited past the reader's cursor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Section {
    pub(crate) blocks: Vec<BlockId>,
    pub(crate) writers: Vec<u64>,
    pub(crate) unread: Vec<BlockId>,
}

fn level(kind: &Kind) -> Option<u8> {
    match kind {
        Kind::Title => Some(0),
        Kind::Heading(level) => Some(*level),
        _ => None,
    }
}

fn ends(head: u8, next: Option<u8>) -> bool {
    match (head, next) {
        (_, None) => false,
        (0, Some(_)) => true,
        (head, Some(next)) => next <= head,
    }
}

fn with_children(row: &Row, into: &mut Vec<BlockId>) {
    into.push(row.id);
    for child in &row.children {
        with_children(child, into);
    }
}

pub(crate) fn sections(
    rows: &[Row],
    authors: &Authors,
    me: Option<u64>,
    read_through: Option<u64>,
) -> BTreeMap<BlockId, Section> {
    let mut found = BTreeMap::new();
    for (at, row) in rows.iter().enumerate() {
        let Some(head) = level(&row.block.kind) else {
            continue;
        };
        let mut blocks = Vec::new();
        with_children(row, &mut blocks);
        for next in &rows[at + 1..] {
            if ends(head, level(&next.block.kind)) {
                break;
            }
            with_children(next, &mut blocks);
        }
        found.insert(row.id, section_of(blocks, authors, me, read_through));
    }
    found
}

fn section_of(
    blocks: Vec<BlockId>,
    authors: &Authors,
    me: Option<u64>,
    read_through: Option<u64>,
) -> Section {
    let mut latest: BTreeMap<u64, u64> = BTreeMap::new();
    let mut unread = Vec::new();
    for block in &blocks {
        let Some(by_author) = authors.get(block) else {
            continue;
        };
        for (by, seq) in by_author {
            let kept = latest.entry(*by).or_default();
            *kept = (*kept).max(*seq);
        }
        let past_the_cursor = |seq: &u64| read_through.is_some_and(|through| *seq > through);
        let changed_by_another =
            (by_author.iter()).any(|(by, seq)| (Some(*by) != me) & past_the_cursor(seq));
        if changed_by_another {
            unread.push(*block);
        }
    }
    let mut writers: Vec<(u64, u64)> = latest.into_iter().collect();
    writers.sort_by_key(|(by, seq)| (std::cmp::Reverse(*seq), *by));
    Section {
        blocks,
        writers: writers.into_iter().map(|(by, _)| by).collect(),
        unread,
    }
}

impl Pages {
    pub(crate) fn sections(&self) -> BTreeMap<BlockId, Section> {
        let Some(doc) = &self.doc else {
            return BTreeMap::new();
        };
        let through = self.history.read_through;
        sections(&doc.rows, &doc.sync.authors, self.me, through)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};

    fn doc(kinds: &[(BlockId, pages::Kind)]) -> Doc {
        let blocks = kinds
            .iter()
            .enumerate()
            .map(|(at, (id, kind))| pages::Block {
                id: *id,
                parent: None,
                pos: vec![at as u8 + 1],
                kind: kind.clone(),
                text: "words".into(),
                marks: Vec::new(),
                checked: false,
                rev: 1,
                by: 15,
            });
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        Doc::of(page, Sync::of(1, 0, Tree::of(blocks.collect())), 100)
    }

    #[test]
    fn a_section_runs_to_the_next_heading_of_its_level_or_above_and_the_title_to_the_first() {
        let doc = doc(&[
            (pages::TITLE, pages::Kind::Title),
            (1, pages::Kind::Paragraph),
            (2, pages::Kind::Heading(1)),
            (3, pages::Kind::Paragraph),
            (4, pages::Kind::Heading(2)),
            (5, pages::Kind::Paragraph),
            (6, pages::Kind::Heading(1)),
            (7, pages::Kind::Paragraph),
        ]);
        let found = sections(&doc.rows, &Authors::new(), Some(15), Some(0));
        let blocks = |head: BlockId| found[&head].blocks.clone();
        assert_eq!(found.len(), 4);
        assert_eq!(blocks(pages::TITLE), [pages::TITLE, 1]);
        assert_eq!(blocks(2), [2, 3, 4, 5]);
        assert_eq!(blocks(4), [4, 5]);
        assert_eq!(blocks(6), [6, 7]);
    }

    #[test]
    fn writers_come_latest_first_and_only_others_edits_past_the_cursor_are_unread() {
        let doc = doc(&[
            (pages::TITLE, pages::Kind::Title),
            (1, pages::Kind::Paragraph),
            (2, pages::Kind::Paragraph),
            (3, pages::Kind::Paragraph),
        ]);
        let authors: Authors = [
            (1, [(15, 9), (17, 2)].into()),
            (2, [(17, 5)].into()),
            (3, [(18, 4)].into()),
        ]
        .into();
        let found = sections(&doc.rows, &authors, Some(15), Some(4));
        let title = &found[&pages::TITLE];
        assert_eq!(title.writers, [15, 17, 18]);
        assert_eq!(title.unread, [2]);
        let no_cursor_yet = sections(&doc.rows, &authors, Some(15), None);
        assert!(no_cursor_yet[&pages::TITLE].unread.is_empty());
    }
}
