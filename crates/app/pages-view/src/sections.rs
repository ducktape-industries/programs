//! A page's sections as their headings show them: each heading's blocks to the next heading of its
//! level or above, who else is editing in them now and the blocks others changed since the reader
//! read; and its contents, the headings and subheadings with the one being read.
use std::collections::{BTreeMap, BTreeSet};

use pages::{BlockId, Editor, PageId};

use crate::Pages;
use crate::doc::Row;
use crate::md::Kind;
use crate::sync::Authors;

/// One heading's section: its blocks, who else is editing in them now, and the blocks someone
/// else edited past the reader's cursor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Section {
    pub(crate) blocks: Vec<BlockId>,
    pub(crate) editing: Vec<u64>,
    pub(crate) unread: Vec<BlockId>,
}

/// One line of a page's contents: a heading, how far it stands below the page's shallowest one
/// and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) block: BlockId,
    pub(crate) depth: u8,
    pub(crate) words: String,
}

/// Where the open page's headings stand in its scrolled content, where that content and the view
/// it scrolls in stand in the window, the headings heard since the content last spoke, and the
/// heading the reader last went to from the contents, and whether they float over a narrow page.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Contents {
    pub(crate) page: Option<PageId>,
    pub(crate) top: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) content: Option<f32>,
    pub(crate) heard: BTreeMap<BlockId, f32>,
    pub(crate) heads: BTreeMap<BlockId, f32>,
    pub(crate) chosen: Option<BlockId>,
    floating: Floating,
}

/// Whether the contents float over a narrow page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Floating {
    /// Folded to the rail beside the page.
    #[default]
    Closed,
    /// Open over the page, which takes no press until they close.
    Open,
}

impl Contents {
    fn on(&mut self, page: PageId) {
        if self.page != Some(page) {
            *self = Contents {
                top: self.top,
                height: self.height,
                page: Some(page),
                ..Contents::default()
            };
        }
    }

    pub(crate) fn heard_head(&mut self, page: PageId, block: BlockId, y: f32) {
        self.on(page);
        self.heard.insert(block, y);
    }

    pub(crate) fn heard_content(&mut self, page: PageId, y: f32) {
        self.on(page);
        for (block, at) in std::mem::take(&mut self.heard) {
            self.heads.insert(block, at - y);
        }
        self.content = Some(y);
        let chosen_left = self.chosen.is_some_and(|chosen| !self.in_view(chosen));
        if chosen_left {
            self.chosen = None;
        }
    }

    pub(crate) fn open(&mut self) {
        self.floating = Floating::Open;
    }

    pub(crate) fn close(&mut self) {
        self.floating = Floating::Closed;
    }

    pub(crate) fn floats(&self) -> bool {
        self.floating == Floating::Open
    }

    pub(crate) fn heard_view(&mut self, top: f32, height: f32) {
        self.top = Some(top);
        self.height = Some(height);
    }

    fn shown(&self) -> Option<(f32, f32)> {
        let (top, height, content) = (self.top?, self.height?, self.content?);
        Some((top - content, height))
    }

    fn in_view(&self, block: BlockId) -> bool {
        let Some((from, height)) = self.shown() else {
            return false;
        };
        (self.heads.get(&block)).is_some_and(|at| (*at >= from) & (*at < from + height))
    }
}

pub(crate) fn unread_on_page(sections: &BTreeMap<BlockId, Section>) -> Vec<BlockId> {
    let unread: BTreeSet<BlockId> = (sections.values())
        .flat_map(|section| section.unread.iter().copied())
        .collect();
    unread.into_iter().collect()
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
    editors: &[Editor],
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
        found.insert(
            row.id,
            section_of(blocks, authors, editors, me, read_through),
        );
    }
    found
}

fn section_of(
    blocks: Vec<BlockId>,
    authors: &Authors,
    editors: &[Editor],
    me: Option<u64>,
    read_through: Option<u64>,
) -> Section {
    let mut unread = Vec::new();
    for block in &blocks {
        let Some(by_author) = authors.get(block) else {
            continue;
        };
        let past_the_cursor = |seq: &u64| read_through.is_some_and(|through| *seq > through);
        let changed_by_another =
            (by_author.iter()).any(|(by, seq)| (Some(*by) != me) & past_the_cursor(seq));
        if changed_by_another {
            unread.push(*block);
        }
    }
    let editing: BTreeSet<u64> = (editors.iter())
        .filter(|editor| Some(editor.by) != me)
        .filter(|editor| blocks.contains(&editor.block))
        .map(|editor| editor.by)
        .collect();
    Section {
        blocks,
        editing: editing.into_iter().collect(),
        unread,
    }
}

pub(crate) fn contents(rows: &[Row]) -> Vec<Entry> {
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

pub(crate) fn reading(entries: &[Entry], contents: &Contents, page: PageId) -> Option<BlockId> {
    if contents.page != Some(page) {
        return None;
    }
    let (from, height) = contents.shown()?;
    if let Some(chosen) = contents.chosen.filter(|chosen| contents.in_view(*chosen)) {
        return Some(chosen);
    }
    let middle = from + height / 2.;
    (entries.iter().rev())
        .find(|entry| (contents.heads.get(&entry.block)).is_some_and(|at| *at <= middle))
        .map(|entry| entry.block)
}

impl Pages {
    pub(crate) fn sections(&self) -> BTreeMap<BlockId, Section> {
        let Some(doc) = &self.doc else {
            return BTreeMap::new();
        };
        let through = self.history.read_through;
        let editors = self.editing.ready().map(Vec::as_slice).unwrap_or_default();
        sections(&doc.rows, &doc.sync.authors, editors, self.me, through)
    }

    pub(crate) fn go_to_heading(&mut self, block: BlockId) {
        self.contents.chosen = Some(block);
        self.contents.close();
        self.reveal_block(block);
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
            .map(|(at, (id, kind))| pages::PageBlock {
                id: *id,
                parent: None,
                pos: vec![at as u8 + 1],
                kind: kind.clone(),
                text: format!("words {id}"),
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
        let found = sections(&doc.rows, &Authors::new(), &[], Some(15), Some(0));
        let blocks = |head: BlockId| found[&head].blocks.clone();
        assert_eq!(found.len(), 5);
        assert_eq!(blocks(pages::TITLE), [pages::TITLE, 1]);
        assert_eq!(blocks(2), [2, 3, 4, 5, 6]);
        assert_eq!(blocks(4), [4, 5, 6]);
        assert_eq!(blocks(7), [7, 8]);
    }

    #[test]
    fn a_section_names_whoever_else_edits_in_it_now_and_only_others_edits_past_the_cursor_are_unread()
     {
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
        let editors = [
            Editor { block: 2, by: 17 },
            Editor { block: 1, by: 17 },
            Editor { block: 3, by: 15 },
            Editor { block: 99, by: 18 },
        ];
        let found = sections(&doc.rows, &authors, &editors, Some(15), Some(4));
        let title = &found[&pages::TITLE];
        assert_eq!(title.editing, [17]);
        assert_eq!(title.unread, [2]);
        let no_cursor_yet = sections(&doc.rows, &authors, &[], Some(15), None);
        assert!(no_cursor_yet[&pages::TITLE].unread.is_empty());
        assert!(no_cursor_yet[&pages::TITLE].editing.is_empty());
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
    fn the_heading_read_follows_the_content_through_a_jump_and_a_chosen_one_holds_while_in_view() {
        let doc = headed();
        let entries = contents(&doc.rows);
        let mut contents = Contents::default();
        contents.heard_view(100., 400.);
        contents.heard_head(1, 2, 150.);
        contents.heard_content(1, 100.);
        assert_eq!(reading(&entries, &contents, 1), Some(2));
        assert_eq!(reading(&entries, &contents, 2), None);
        contents.heard_head(1, 4, 100.);
        contents.heard_content(1, -900.);
        assert_eq!(reading(&entries, &contents, 1), Some(4));
        contents.heard_head(1, 7, 300.);
        contents.heard_content(1, -1700.);
        assert_eq!(contents.heads, [(2, 50.), (4, 1000.), (7, 2000.)].into());
        assert_eq!(reading(&entries, &contents, 1), Some(7));
        contents.chosen = Some(7);
        contents.heard_head(1, 7, 350.);
        contents.heard_content(1, -1650.);
        assert_eq!(reading(&entries, &contents, 1), Some(7));
        contents.heard_head(1, 4, 100.);
        contents.heard_content(1, -900.);
        assert_eq!(contents.chosen, None);
        assert_eq!(reading(&entries, &contents, 1), Some(4));
        contents.heard_content(1, 100.);
        assert_eq!(reading(&entries, &contents, 1), Some(2));
        contents.heard_content(2, 100.);
        assert!(contents.heads.is_empty());
    }

    #[test]
    fn the_unread_on_a_page_is_every_sections_unread_once() {
        let doc = headed();
        let authors: Authors = [
            (1, [(17, 5)].into()),
            (3, [(17, 6)].into()),
            (8, [(18, 7)].into()),
        ]
        .into();
        let found = sections(&doc.rows, &authors, &[], Some(15), Some(4));
        assert_eq!(unread_on_page(&found), [1, 3, 8]);
    }
}
