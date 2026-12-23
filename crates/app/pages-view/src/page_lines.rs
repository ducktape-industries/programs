//! The open page as its list draws it: a line for each block, one for each line of a table and one
//! for the page's end, every line lowered so the app's reach spans the whole page; laid by the doc when
//! its shape changes, the list kept across renders and turned to where a reader or caret is sent.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use pages_contract::{BlockId, PageId};
use view::motion::Motion;
use view::prelude::*;

use crate::block::{Kind, Shape};
use crate::doc::Row;
use crate::slides::{Leaving, Placing, Slides, Spot};
use crate::{Cx, Pages};

/// One line of the page's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    /// A block, with the blocks a toggle holds.
    Block(BlockId),
    /// One line of a table; its header, line 0, carries the table's block.
    Table(BlockId, usize),
    /// The room after the last block, where a press writes at the end.
    End,
}

impl Line {
    pub(crate) fn key(self) -> String {
        match self {
            Line::Block(id) => format!("pages-line-{id}"),
            Line::Table(id, line) => format!("pages-line-{id}-{line}"),
            Line::End => "pages-line-end".to_owned(),
        }
    }
}

/// The page's lines, and the line each heading the contents list stands on.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Laid {
    pub(crate) lines: Vec<Line>,
    pub(crate) heads: BTreeMap<BlockId, usize>,
}

pub(crate) fn laid(rows: &[Row]) -> Laid {
    let mut lines = Vec::with_capacity(rows.len() + 1);
    let mut heads = BTreeMap::new();
    for row in rows {
        if matches!(row.block.kind, Kind::Heading(_)) {
            heads.insert(row.id, lines.len());
        }
        match row.block.kind.is_table() {
            true => lines.extend((0..row.cells.len().max(1)).map(|line| Line::Table(row.id, line))),
            false => lines.push(Line::Block(row.id)),
        }
    }
    lines.push(Line::End);
    Laid { lines, heads }
}

/// The line `block` is drawn on: its own, its toggle's, or for a table, a table line or a cell,
/// that line.
pub(crate) fn line_of(rows: &[Row], block: BlockId) -> Option<Line> {
    rows.iter().find_map(|row| line_in(row, block))
}

fn line_in(row: &Row, block: BlockId) -> Option<Line> {
    if !row.block.kind.is_table() {
        return holds(row, block).then_some(Line::Block(row.id));
    }
    let at = (row.lines.iter()).position(|(line, cells)| (*line == block) | cells.contains(&block));
    match (row.id == block, at) {
        (_, Some(line)) => Some(Line::Table(row.id, line)),
        (true, None) => Some(Line::Table(row.id, 0)),
        (false, None) => None,
    }
}

/// What a mark beside `block` is drawn at: a block, or one line of a table.
pub(crate) type Beside = (BlockId, usize);

pub(crate) fn beside(rows: &[Row], block: BlockId) -> Option<Beside> {
    rows.iter().find_map(|row| match line_in(row, block)? {
        Line::Table(table, line) => Some((table, line)),
        Line::Block(_) => Some((shown_in(row, block), 0)),
        Line::End => None,
    })
}

fn shown_in(row: &Row, block: BlockId) -> BlockId {
    let is_open = matches!(row.block.kind, Kind::Toggle { open: true });
    let inside = (row.children.iter()).find(|child| is_open && holds(child, block));
    match inside {
        Some(child) => shown_in(child, block),
        None => row.id,
    }
}

fn holds(row: &Row, block: BlockId) -> bool {
    (row.id == block) | row.children.iter().any(|child| holds(child, block))
}

/// The one splice that turns `was` into `now`: where it starts, how many lines it takes and how
/// many it puts.
pub(crate) fn splice(was: &[Line], now: &[Line]) -> (usize, usize, usize) {
    let start = (was.iter().zip(now))
        .take_while(|(was, now)| was == now)
        .count();
    let rest = was.len().min(now.len()) - start;
    let end = (was.iter().rev().zip(now.iter().rev()))
        .take(rest)
        .take_while(|(was, now)| was == now)
        .count();
    (start, was.len() - start - end, now.len() - start - end)
}

/// The list the open page is drawn in.
#[derive(Default)]
pub(crate) struct Listed(RefCell<Held>);

/// The list as last drawn: its page, the doc's lines it drew (shared with the doc, never copied),
/// its state, the line a reader was sent to before the list held it, and what slides in it.
#[derive(Default)]
struct Held {
    page: Option<PageId>,
    drawn: Option<Rc<Laid>>,
    state: Option<ListState>,
    aim: Option<Line>,
    slides: Slides,
}

/// The list to draw the page in, and the lines it holds.
pub(crate) struct Drawn {
    pub(crate) state: ListState,
    pub(crate) laid: Rc<Laid>,
    pub(crate) is_new: bool,
}

impl Listed {
    /// The list for `page` laid as `laid`: the one held, spliced to it when the doc laid its lines
    /// again since and none of them waits to slide, else a new one, whose scroll is to be heard.
    pub(crate) fn list(&self, page: PageId, laid: Rc<Laid>) -> Drawn {
        let held = &mut *self.0.borrow_mut();
        let same_page = held.page == Some(page);
        let kept = (held.state.take().zip(held.drawn.take())).filter(|_| same_page);
        let is_new = kept.is_none();
        let (state, laid) = match kept {
            Some((state, drawn)) if Rc::ptr_eq(&drawn, &laid) => (state, drawn),
            Some((state, drawn)) => match held.slides.splice(&state, &drawn.lines, &laid.lines) {
                true => (state, laid),
                false => (state, drawn),
            },
            None => {
                held.slides = Slides::default();
                let count = laid.lines.len();
                let state = ListState::new(count, ListAlignment::Top, px(0.)).lower_every_row();
                (state, laid)
            }
        };
        let aimed = (held.aim.take()).and_then(|aim| position(&laid, aim));
        if let Some(at) = aimed {
            state.scroll_to_reveal_item(at);
        }
        held.page = Some(page);
        held.drawn = Some(laid.clone());
        held.state = Some(state.clone());
        Drawn {
            state,
            laid,
            is_new,
        }
    }

    /// Turns the list to `line`; a line the list doesn't hold yet waits for its next drawing.
    pub(crate) fn aim(&self, line: Line) {
        let mut held = self.0.borrow_mut();
        let at = (held.drawn.as_ref()).and_then(|laid| position(laid, line));
        match (held.state.clone(), at) {
            (Some(state), Some(at)) => state.scroll_to_reveal_item(at),
            _ => held.aim = Some(line),
        }
    }

    fn turns(&self, ticked: BlockId, line: Line, laid: &Laid) {
        let held = &mut *self.0.borrow_mut();
        let Some(drawn) = held.drawn.as_ref() else {
            return;
        };
        match line == Line::Block(ticked) {
            true => held.slides.begin(line, &drawn.lines, &laid.lines),
            false => held.slides.begin_within_a_line(),
        }
    }

    pub(crate) fn told(&self, asked: u64, spot: Spot, place: Bounds<Pixels>) -> bool {
        self.0.borrow_mut().slides.told(asked, spot, place)
    }

    fn is_scrolled(&self, seen: Range<usize>) -> bool {
        let held = &mut *self.0.borrow_mut();
        let top = held.state.as_ref().map(ListState::logical_scroll_top);
        held.slides.is_scrolled(seen, top.unwrap_or_default())
    }

    pub(crate) fn stop(&self) -> bool {
        self.0.borrow_mut().slides.stop()
    }

    pub(crate) fn placing(&self, line: usize) -> Placing {
        self.0.borrow().slides.placing(line)
    }

    pub(crate) fn asks_the_paper(&self) -> Option<u64> {
        self.0.borrow().slides.asks_the_paper()
    }

    pub(crate) fn lets_go(&self) -> bool {
        self.0.borrow().slides.lets_go()
    }

    pub(crate) fn motion(&self) -> Motion {
        self.0.borrow().slides.motion()
    }

    pub(crate) fn leaving(&self) -> Vec<Leaving> {
        self.0.borrow().slides.leaving().to_vec()
    }
}

pub(crate) fn position(laid: &Laid, line: Line) -> Option<usize> {
    laid.lines.iter().position(|each| *each == line)
}

impl Pages {
    pub(crate) fn lines_seen(&mut self, seen: Range<usize>, cx: Cx) {
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        let (page, laid) = (doc.page.id, doc.laid());
        let was = self.contents.clone();
        let has_stopped = self.listed.is_scrolled(seen.clone()) && self.stops_moving();
        self.contents.heard_lines(page, seen, &laid.heads);
        self.settle_here(cx);
        self.forget_undrawn();
        let reads_another_heading = self.contents != was;
        if has_stopped | reads_another_heading {
            cx.notify();
        }
    }

    pub(crate) fn line_told(&mut self, asked: u64, spot: Spot, place: Bounds<Pixels>, cx: Cx) {
        if self.listed.told(asked, spot, place) {
            cx.notify();
        }
    }

    pub(crate) fn stops_moving(&mut self) -> bool {
        let struck = std::mem::take(&mut self.struck);
        self.listed.stop() || !struck.is_empty()
    }

    pub(crate) fn shows_tick(&mut self, id: BlockId, is_done: bool) {
        match is_done {
            true => self.struck.insert(id),
            false => self.struck.remove(&id),
        };
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        if let Some(line) = line_of(&doc.rows, id) {
            self.listed.turns(id, line, &doc.laid());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};

    fn block(id: BlockId, parent: Option<BlockId>, kind: pages::Kind, pos: u8) -> pages::PageBlock {
        pages::PageBlock {
            id,
            parent,
            pos: vec![pos],
            kind,
            text: format!("words {id}"),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        }
    }

    fn doc() -> Doc {
        let table = pages::Kind::Table {
            aligns: vec![String::new(); 2],
        };
        let blocks = vec![
            block(pages::TITLE, None, pages::Kind::Title, 1),
            block(2, None, pages::Kind::Heading(1), 2),
            block(3, None, table, 3),
            block(4, Some(3), pages::Kind::Row, 1),
            block(5, Some(4), pages::Kind::Cell, 1),
            block(6, Some(4), pages::Kind::Cell, 2),
            block(7, Some(3), pages::Kind::Row, 2),
            block(8, Some(7), pages::Kind::Cell, 1),
            block(9, Some(7), pages::Kind::Cell, 2),
            block(10, None, pages::Kind::Paragraph, 4),
        ];
        doc_of(Tree::of(blocks))
    }

    fn doc_of(tree: Tree) -> Doc {
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        Doc::of(page, Sync::of(1, 0, tree), 100)
    }

    #[test]
    fn a_table_lays_a_line_for_each_of_its_lines_every_other_block_one_and_the_end_comes_last() {
        let laid = doc().laid();
        assert_eq!(
            laid.lines,
            [
                Line::Block(pages::TITLE),
                Line::Block(2),
                Line::Table(3, 0),
                Line::Table(3, 1),
                Line::Block(10),
                Line::End,
            ]
        );
        assert_eq!(laid.heads, [(2, 1)].into());
    }

    #[test]
    fn the_doc_lays_its_lines_again_only_when_its_shape_changes_and_always_as_its_rows_stand() {
        let mut doc = doc();
        let first = doc.laid();
        doc.row_mut(10).expect("the paragraph").block.inline = crate::inline::Inline::plain("x");
        assert!(
            Rc::ptr_eq(&first, &doc.laid()),
            "words alone lay nothing again"
        );
        doc.turn_into(10, Kind::Heading(2));
        assert_eq!(doc.laid().heads, [(2, 1), (10, 4)].into());
        doc.split(10, 0).expect("the heading splits");
        assert_eq!(*doc.laid(), laid(&doc.rows));
        doc.remove_row(3).expect("the table goes");
        assert_eq!(*doc.laid(), laid(&doc.rows));
        assert!(!doc.laid().lines.contains(&Line::Table(3, 0)));
    }

    #[test]
    fn a_block_is_found_on_its_line_a_table_line_or_cell_on_its_own_and_a_table_on_its_head() {
        let doc = doc();
        assert_eq!(line_of(&doc.rows, 10), Some(Line::Block(10)));
        assert_eq!(line_of(&doc.rows, 3), Some(Line::Table(3, 0)));
        assert_eq!(line_of(&doc.rows, 7), Some(Line::Table(3, 1)));
        assert_eq!(line_of(&doc.rows, 9), Some(Line::Table(3, 1)));
        assert_eq!(line_of(&doc.rows, 99), None);
    }

    #[test]
    fn a_mark_stands_beside_its_block_the_closed_toggle_that_hides_it_or_its_tables_line() {
        let toggled = |open| {
            let blocks = vec![
                block(pages::TITLE, None, pages::Kind::Title, 1),
                block(2, None, pages::Kind::Toggle { open }, 2),
                block(3, Some(2), pages::Kind::Toggle { open: false }, 1),
                block(4, Some(3), pages::Kind::Paragraph, 1),
            ];
            Tree::of(blocks)
        };
        let shown = |open, id| beside(&doc_of(toggled(open)).rows, id);
        assert_eq!(shown(false, 4), Some((2, 0)));
        assert_eq!(shown(true, 4), Some((3, 0)));
        assert_eq!(shown(true, 3), Some((3, 0)));
        assert_eq!(shown(true, 9), None);
        let rows = doc().rows;
        assert_eq!(beside(&rows, 3), Some((3, 0)));
        assert_eq!(beside(&rows, 7), Some((3, 1)));
        assert_eq!(beside(&rows, 9), Some((3, 1)));
    }

    #[test]
    fn one_splice_turns_the_lines_drawn_into_the_lines_now() {
        use Line::{Block, End};
        let was = [Block(1), Block(2), Block(3), End];
        assert_eq!(splice(&was, &was), (4, 0, 0));
        assert_eq!(
            splice(&was, &[Block(1), Block(9), Block(2), Block(3), End]),
            (1, 0, 1)
        );
        assert_eq!(splice(&was, &[Block(1), Block(3), End]), (1, 1, 0));
        assert_eq!(
            splice(&was, &[Block(1), Block(8), Block(3), End]),
            (1, 1, 1)
        );
        assert_eq!(splice(&was, &[End]), (0, 3, 0));
    }

    #[test]
    fn a_table_slides_sideways_between_its_start_and_its_last_column() {
        assert_eq!(crate::columns::slid(0., -3., 10.), 0.);
        assert_eq!(crate::columns::slid(4., 3., 10.), 7.);
        assert_eq!(crate::columns::slid(9., 3., 10.), 10.);
        assert_eq!(crate::columns::slid(5., 1., 0.), 0.);
    }
}
