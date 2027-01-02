//! A page's sections as their headings show them: who else is editing now between each heading and
//! the next one of its level or above; and its contents, the headings and subheadings with the one
//! being read.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::rc::Rc;

use pages_contract::{BlockId, Editor, PageId};
use view::Context;

use crate::Pages;
use crate::block::Kind;
use crate::doc::{Doc, Moved, Row};

/// One line of a page's contents: a heading, how far it stands below the page's shallowest one
/// and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) block: BlockId,
    pub(crate) depth: u8,
    pub(crate) words: String,
}

/// The lines of the open page its list shows, the heading the reader last went to from the
/// contents, and whether they float over a narrow page.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Contents {
    pub(crate) page: Option<PageId>,
    pub(crate) seen: Option<Range<usize>>,
    pub(crate) chosen: Option<BlockId>,
    floating: Floating,
}

/// Whether the contents float over a narrow page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Floating {
    /// Folded to the rail beside the page.
    #[default]
    Closed,
    /// Opened by a press over the page, which takes no press until they close.
    Open,
    /// Unfolded from the rail over the page while the mouse is on them.
    Peek,
    /// Folded by going to a heading while the pointer is still on the rail.
    Passed,
}

/// What the contents' place beside the page holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    /// The headings, docked where the margin has room.
    Docked,
    /// The rail they fold to where it has not.
    Rail,
    /// Nothing: the page has no headings.
    Empty,
}

impl Contents {
    fn on(&mut self, page: PageId) {
        if self.page != Some(page) {
            *self = Contents {
                page: Some(page),
                ..Contents::default()
            };
        }
    }

    pub(crate) fn heard_lines(
        &mut self,
        page: PageId,
        seen: Range<usize>,
        heads: &BTreeMap<BlockId, usize>,
    ) {
        self.on(page);
        self.seen = Some(seen);
        let chosen_left = (self.chosen).is_some_and(|chosen| !self.in_view(chosen, heads));
        if chosen_left {
            self.chosen = None;
        }
    }

    pub(crate) fn seen_of(&self, page: PageId) -> Option<Range<usize>> {
        self.seen.clone().filter(|_| self.page == Some(page))
    }

    pub(crate) fn open(&mut self) {
        self.floating = Floating::Open;
    }

    pub(crate) fn close(&mut self) {
        self.floating = Floating::Closed;
    }

    pub(crate) fn mouse_moved_on_rail(&mut self) -> bool {
        let unfolds = self.floating == Floating::Closed;
        if unfolds {
            self.floating = Floating::Peek;
        }
        unfolds
    }

    pub(crate) fn pointer_left_rail(&mut self) -> bool {
        let folds = matches!(self.floating, Floating::Peek | Floating::Passed);
        if folds {
            self.floating = Floating::Closed;
        }
        folds
    }

    pub(crate) fn went_to_heading(&mut self) {
        self.floating = match self.floating {
            Floating::Peek | Floating::Passed => Floating::Passed,
            Floating::Closed | Floating::Open => Floating::Closed,
        };
    }

    pub(crate) fn floats(&self) -> bool {
        self.floating == Floating::Open
    }

    pub(crate) fn peeks(&self) -> bool {
        self.floating == Floating::Peek
    }

    pub(crate) fn heard_slot(&mut self, slot: Slot) -> bool {
        let rail_gone = slot != Slot::Rail;
        rail_gone && self.pointer_left_rail()
    }

    fn in_view(&self, block: BlockId, heads: &BTreeMap<BlockId, usize>) -> bool {
        let Some(seen) = &self.seen else {
            return false;
        };
        (heads.get(&block)).is_some_and(|at| seen.contains(at))
    }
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

/// The headings whose sections the row at `at` is in, itself among them.
fn heads_over(rows: &[Row], at: usize) -> Vec<BlockId> {
    let mut above = None;
    let mut heads = Vec::new();
    for row in rows.iter().take(at + 1).rev() {
        let head = level(&row.block.kind).filter(|head| !ends(*head, above));
        if let Some(head) = head {
            above = Some(head);
            heads.push(row.id);
        }
    }
    heads
}

/// The headings in whose sections somebody else than `me` edits, and who does.
pub(crate) fn sections(
    doc: &Doc,
    editors: &[Editor],
    me: Option<u64>,
) -> BTreeMap<BlockId, BTreeSet<u64>> {
    let laid = doc.laid();
    let mut found: BTreeMap<BlockId, BTreeSet<u64>> = BTreeMap::new();
    for editor in editors.iter().filter(|editor| Some(editor.by) != me) {
        let place = laid.place(editor.block);
        let heads = place.map(|place| heads_over(&doc.rows, place.row));
        for head in heads.into_iter().flatten() {
            found.entry(head).or_default().insert(editor.by);
        }
    }
    found
}

fn contents(rows: &[Row]) -> Vec<Entry> {
    let heads = (rows.iter()).filter_map(|row| match row.block.kind {
        Kind::Heading(level) => Some((row, level)),
        _ => None,
    });
    let top = heads.clone().map(|(_, level)| level).min().unwrap_or(1);
    heads
        .map(|(row, level)| Entry {
            block: row.id,
            depth: level - top,
            words: row.field.text().trim().to_owned(),
        })
        .collect()
}

pub(crate) fn reading(
    entries: &[Entry],
    contents: &Contents,
    page: PageId,
    heads: &BTreeMap<BlockId, usize>,
) -> Option<BlockId> {
    let seen = contents.seen_of(page)?;
    if let Some(chosen) = (contents.chosen).filter(|chosen| contents.in_view(*chosen, heads)) {
        return Some(chosen);
    }
    let middle = seen.start + seen.len() / 2;
    (entries.iter().rev())
        .find(|entry| (heads.get(&entry.block)).is_some_and(|at| *at <= middle))
        .map(|entry| entry.block)
}

impl Pages {
    pub(crate) fn sections(&self) -> BTreeMap<BlockId, BTreeSet<u64>> {
        let Some(doc) = self.on_paper() else {
            return BTreeMap::new();
        };
        sections(doc, &self.people_editing(), self.me)
    }

    pub(crate) fn settle_headings(&mut self, moved: &Moved) {
        let Some(doc) = self.on_paper() else {
            return;
        };
        let laid = doc.laid();
        let is_moved = |head: &BlockId| moved.rows.contains(head);
        if !moved.shape & !laid.heads.keys().any(is_moved) {
            return;
        }
        let headings = contents(&doc.rows);
        if *self.open_page.headings != headings {
            self.open_page.headings = Rc::new(headings);
        }
    }

    pub(crate) fn go_to_heading(&mut self, block: BlockId, cx: &mut Context<Self>) {
        self.open_page.contents.chosen = Some(block);
        self.open_page.contents.went_to_heading();
        self.reveal_block(block, cx);
        self.tops_the_page(block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};

    fn doc(kinds: &[(BlockId, pages::Kind)]) -> Doc {
        let blocks = (kinds.iter().enumerate())
            .map(|(at, (id, kind))| block(*id, None, at as u8 + 1, kind.clone()));
        doc_of(blocks.collect())
    }

    fn block(id: BlockId, parent: Option<BlockId>, at: u8, kind: pages::Kind) -> pages::PageBlock {
        pages::PageBlock {
            id,
            parent,
            pos: vec![at],
            kind,
            text: format!("words {id}"),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        }
    }

    fn doc_of(blocks: Vec<pages::PageBlock>) -> Doc {
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        Doc::of(page, Sync::of(1, 0, Tree::of(blocks)), 100)
    }

    fn headed() -> Doc {
        doc(&[
            (pages::TITLE, pages::Kind::Title),
            (1, pages::Kind::Paragraph),
            (2, pages::Kind::Heading(1)),
            (3, pages::Kind::Paragraph),
            (4, pages::Kind::Heading(2)),
            (5, pages::Kind::Paragraph),
            (6, pages::Kind::Heading(3)),
            (7, pages::Kind::Heading(1)),
            (8, pages::Kind::Paragraph),
        ])
    }

    #[test]
    fn a_section_runs_to_the_next_heading_of_its_level_or_above_and_the_title_to_the_first() {
        let doc = headed();
        let edited: [(BlockId, &[BlockId]); 9] = [
            (pages::TITLE, &[pages::TITLE]),
            (1, &[pages::TITLE]),
            (2, &[2]),
            (3, &[2]),
            (4, &[2, 4]),
            (5, &[2, 4]),
            (6, &[2, 4, 6]),
            (7, &[7]),
            (8, &[7]),
        ];
        for (block, heads) in edited {
            let found = sections(&doc, &[Editor { block, by: 17 }], Some(15));
            assert!(found.keys().eq(heads), "{block}: {found:?}");
        }
    }

    #[test]
    fn a_section_names_whoever_else_edits_in_it_now() {
        let doc = doc(&[
            (pages::TITLE, pages::Kind::Title),
            (1, pages::Kind::Paragraph),
            (2, pages::Kind::Paragraph),
            (3, pages::Kind::Paragraph),
        ]);
        let editors = [
            Editor { block: 2, by: 17 },
            Editor { block: 1, by: 17 },
            Editor { block: 3, by: 15 },
            Editor { block: 99, by: 18 },
        ];
        let found = sections(&doc, &editors, Some(15));
        let someone = BTreeMap::from([(pages::TITLE, BTreeSet::from([17]))]);
        assert_eq!(found, someone);
        assert!(sections(&doc, &[], Some(15)).is_empty());
    }

    #[test]
    fn whoever_edits_a_cell_edits_in_the_section_its_table_stands_in() {
        let table = pages::Kind::Table {
            aligns: vec![String::new()],
        };
        let doc = doc_of(vec![
            block(pages::TITLE, None, 1, pages::Kind::Title),
            block(1, None, 2, pages::Kind::Heading(1)),
            block(2, None, 3, pages::Kind::Toggle { open: true }),
            block(3, Some(2), 1, table),
            block(4, Some(3), 1, pages::Kind::Row),
            block(5, Some(4), 1, pages::Kind::Cell),
        ]);
        let found = sections(&doc, &[Editor { block: 5, by: 17 }], Some(15));
        assert_eq!(found, BTreeMap::from([(1, BTreeSet::from([17]))]));
    }

    #[test]
    fn the_contents_list_every_heading_in_page_order_by_its_depth_and_never_the_title() {
        let doc = headed();
        let listed: Vec<(BlockId, u8, String)> = (contents(&doc.rows).into_iter())
            .map(|entry| (entry.block, entry.depth, entry.words))
            .collect();
        assert_eq!(
            listed,
            [
                (2, 0, "words 2".to_owned()),
                (4, 1, "words 4".to_owned()),
                (6, 2, "words 6".to_owned()),
                (7, 0, "words 7".to_owned()),
            ]
        );
        let from_two = self::doc(&[
            (pages::TITLE, pages::Kind::Title),
            (1, pages::Kind::Heading(2)),
            (2, pages::Kind::Heading(3)),
        ]);
        let depths: Vec<u8> = (contents(&from_two.rows).into_iter())
            .map(|entry| entry.depth)
            .collect();
        assert_eq!(depths, [0, 1]);
    }

    #[test]
    fn the_heading_read_is_the_last_above_the_middle_line_seen_or_a_chosen_one_in_view() {
        let doc = headed();
        let entries = contents(&doc.rows);
        let laid = doc.laid();
        let heads = &laid.heads;
        let mut contents = Contents::default();
        assert_eq!(reading(&entries, &contents, 1, heads), None);
        contents.heard_lines(1, 0..5, heads);
        assert_eq!(reading(&entries, &contents, 1, heads), Some(2));
        assert_eq!(reading(&entries, &contents, 2, heads), None);
        contents.heard_lines(1, 3..7, heads);
        assert_eq!(reading(&entries, &contents, 1, heads), Some(4));
        contents.heard_lines(1, 6..10, heads);
        assert_eq!(reading(&entries, &contents, 1, heads), Some(7));
        contents.chosen = Some(6);
        contents.heard_lines(1, 5..10, heads);
        assert_eq!(reading(&entries, &contents, 1, heads), Some(6));
        contents.heard_lines(1, 0..5, heads);
        assert_eq!(contents.chosen, None);
        assert_eq!(reading(&entries, &contents, 1, heads), Some(2));
        contents.chosen = Some(2);
        contents.heard_lines(2, 0..5, &BTreeMap::new());
        assert_eq!((contents.page, contents.chosen), (Some(2), None));
    }

    #[test]
    fn the_mouse_unfolds_folded_contents_only_and_they_fold_when_it_leaves_or_the_rail_goes() {
        let mut contents = Contents::default();
        assert!(contents.mouse_moved_on_rail());
        assert!(contents.peeks());
        assert!(!contents.mouse_moved_on_rail());
        contents.went_to_heading();
        assert!(!contents.peeks());
        assert!(!contents.mouse_moved_on_rail());
        assert!(contents.pointer_left_rail());
        assert!(!contents.pointer_left_rail());
        assert!(contents.mouse_moved_on_rail());
        contents.heard_slot(Slot::Rail);
        assert!(contents.peeks());
        contents.heard_slot(Slot::Docked);
        assert!(!contents.peeks());
        assert!(contents.mouse_moved_on_rail());
        contents.went_to_heading();
        contents.heard_slot(Slot::Empty);
        assert!(contents.mouse_moved_on_rail());
    }

    #[test]
    fn pressed_contents_hold_through_the_pointer_and_the_rail_and_a_heading_closes_them() {
        let mut contents = Contents::default();
        contents.open();
        assert!(!contents.mouse_moved_on_rail());
        assert!(!contents.pointer_left_rail());
        contents.heard_slot(Slot::Docked);
        assert!(contents.floats());
        assert!(!contents.peeks());
        contents.went_to_heading();
        assert!(!contents.floats());
        assert!(contents.mouse_moved_on_rail());
        contents.close();
        assert!(!contents.peeks());
    }
}
