//! The open page as its list draws it: a line for each block, one for each line of a table and one
//! for the page's end, every line lowered so the app's reach spans the whole page; laid by the doc when
//! its shape changes, the list brought to it then and turned to where a reader or caret is sent.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use pages_contract::{BlockId, PageId};
use view::motion::Motion;
use view::prelude::*;

use crate::block::{Kind, Shape};
use crate::doc::{Row, TableLine};
use crate::sight::Owed;
use crate::slides::{Leaving, Placing, Slides, Spot};
use crate::{Cx, Pages};

/// One line of the page's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    /// A block, with the blocks inside it.
    Block(BlockId),
    /// One line of a table, by the table and the line's own block; its header carries the table's,
    /// and a table without lines is drawn as one of its own.
    Table(BlockId, BlockId),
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
        lay(row, &mut lines);
    }
    lines.push(Line::End);
    Laid { lines, heads }
}

fn lay(row: &Row, lines: &mut Vec<Line>) {
    if !row.block.kind.is_table() {
        return lines.push(Line::Block(row.id));
    }
    let count = row.lines.len().max(1);
    lines.extend((0..count).map(|at| Line::Table(row.id, row.line_id(at))));
    for child in &row.children {
        lay(child, lines);
    }
}

/// The line `block` is drawn on: its own, that of the block it is inside, or for a table, a table
/// line or a cell, that line.
pub(crate) fn line_of(rows: &[Row], block: BlockId) -> Option<Line> {
    rows.iter().find_map(|row| line_in(row, block))
}

fn line_in(row: &Row, block: BlockId) -> Option<Line> {
    if !row.block.kind.is_table() {
        return holds(row, block).then_some(Line::Block(row.id));
    }
    match table_line(row, block) {
        Some(at) => Some(Line::Table(row.id, row.line_id(at))),
        None => line_of(&row.children, block),
    }
}

fn table_line(table: &Row, block: BlockId) -> Option<usize> {
    let is_it = |line: &TableLine| {
        let mut cells = line.cells.iter();
        (line.id == block) || cells.any(|cell| cell.id == block)
    };
    let at = table.lines.iter().position(is_it);
    at.or((table.id == block).then_some(0))
}

/// What a mark beside `block` is drawn at: a block, or one line of a table.
pub(crate) type Beside = (BlockId, usize);

pub(crate) fn beside(rows: &[Row], block: BlockId) -> Option<Beside> {
    rows.iter().find_map(|row| match row.block.kind.is_table() {
        true => match table_line(row, block) {
            Some(at) => Some((row.id, at)),
            None => beside(&row.children, block),
        },
        false => holds(row, block).then(|| (shown_in(row, block), 0)),
    })
}

fn shown_in(row: &Row, block: BlockId) -> BlockId {
    let inside = (row.children.iter()).find(|child| !row.is_folded() && holds(child, block));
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

/// The list the open page is drawn in: its page, the doc's lines it holds (shared with the doc,
/// never copied), its state, the line a reader was sent to before the list held it, and what slides
/// in it.
#[derive(Default)]
pub(crate) struct Listed {
    page: Option<PageId>,
    drawn: Option<Drawn>,
    aim: Option<Aim>,
    slides: Slides,
}

/// Where the list turns once it holds the line.
#[derive(Clone, Copy)]
enum Aim {
    Into(Line),
    AtTop(Top),
}

/// The line at the top of the page, and how far of it is above.
#[derive(Clone, Copy)]
pub(crate) struct Top {
    line: Line,
    above: Pixels,
}

/// The list to draw the page in, and the lines it holds.
#[derive(Clone)]
pub(crate) struct Drawn {
    pub(crate) state: ListState,
    pub(crate) laid: Rc<Laid>,
}

impl Drawn {
    fn turned_to(&self, aim: Aim) -> bool {
        let (Aim::Into(line) | Aim::AtTop(Top { line, .. })) = aim;
        let Some(item_ix) = position(&self.laid, line) else {
            return false;
        };
        match aim {
            Aim::Into(_) => self.state.scroll_to_reveal_item(item_ix),
            Aim::AtTop(Top { above, .. }) => self.state.scroll_to(ListOffset {
                item_ix,
                offset_in_item: above,
            }),
        }
        true
    }
}

impl Listed {
    /// Brings the list to `page` laid as `laid`: the one held, spliced to it when the doc laid its
    /// lines again since and none of them waits to slide, else a new one, handed back for its
    /// scroll to be heard.
    pub(crate) fn lay(&mut self, page: PageId, laid: Rc<Laid>) -> Option<ListState> {
        let same_page = self.page == Some(page);
        let kept = self.drawn.take().filter(|_| same_page);
        let is_new = kept.is_none();
        let Drawn { state, laid } = match kept {
            Some(kept) if Rc::ptr_eq(&kept.laid, &laid) => kept,
            Some(Drawn { state, laid: was }) => {
                match self.slides.splice(&state, &was.lines, &laid.lines) {
                    true => Drawn { state, laid },
                    false => Drawn { state, laid: was },
                }
            }
            None => {
                self.slides = Slides::default();
                let count = laid.lines.len();
                let state = ListState::new(count, ListAlignment::Top, px(0.)).lower_every_row();
                Drawn { state, laid }
            }
        };
        let to_be_heard = is_new.then(|| state.clone());
        let drawn = Drawn { state, laid };
        if let Some(aim) = self.aim.take() {
            drawn.turned_to(aim);
        }
        self.page = Some(page);
        self.drawn = Some(drawn);
        to_be_heard
    }

    pub(crate) fn drawn(&self) -> Option<Drawn> {
        self.drawn.clone()
    }

    /// Turns the list to `line`; a line the list doesn't hold yet waits until it is laid.
    pub(crate) fn aim(&mut self, line: Line) {
        self.aims(Aim::Into(line));
    }

    fn aims(&mut self, aim: Aim) {
        let turned = (self.drawn.as_ref()).is_some_and(|drawn| drawn.turned_to(aim));
        self.aim = Some(aim).filter(|_| !turned);
    }

    pub(crate) fn top(&self) -> Option<Top> {
        let drawn = self.drawn.as_ref()?;
        let top = drawn.state.logical_scroll_top();
        let line = *drawn.laid.lines.get(top.item_ix)?;
        let above = top.offset_in_item;
        Some(Top { line, above })
    }

    pub(crate) fn stand_at(&mut self, top: Top) {
        self.aims(Aim::AtTop(top));
    }

    fn moves(&mut self, by: Pixels) {
        let Some(drawn) = &self.drawn else {
            return;
        };
        let top = drawn.state.logical_scroll_top();
        drawn.state.scroll_to(ListOffset {
            offset_in_item: top.offset_in_item + by,
            ..top
        });
    }

    fn turns(&mut self, ticked: BlockId, line: Line, laid: &Laid) {
        let Some(drawn) = &self.drawn else {
            return;
        };
        match line == Line::Block(ticked) {
            true => self.slides.begin(line, &drawn.laid.lines, &laid.lines),
            false => self.slides.begin_within_a_line(),
        }
    }

    pub(crate) fn told(&mut self, asked: u64, spot: Spot, place: Bounds<Pixels>) -> bool {
        self.slides.told(asked, spot, place)
    }

    fn is_scrolled(&mut self, seen: Range<usize>) -> bool {
        let top = (self.drawn.as_ref()).map(|drawn| drawn.state.logical_scroll_top());
        self.slides.is_scrolled(seen, top.unwrap_or_default())
    }

    pub(crate) fn stop(&mut self) -> bool {
        self.slides.stop()
    }

    pub(crate) fn placing(&self, line: usize) -> Placing {
        self.slides.placing(line)
    }

    pub(crate) fn asks_the_paper(&self) -> Option<u64> {
        self.slides.asks_the_paper()
    }

    pub(crate) fn lets_go(&self) -> bool {
        self.slides.lets_go()
    }

    pub(crate) fn motion(&self) -> Motion {
        self.slides.motion()
    }

    pub(crate) fn leaving(&self) -> &[Leaving] {
        self.slides.leaving()
    }
}

pub(crate) fn position(laid: &Laid, line: Line) -> Option<usize> {
    laid.lines.iter().position(|each| *each == line)
}

impl Pages {
    pub(crate) fn lay_lines(&mut self, cx: Cx) {
        let Some(doc) = &self.doc else {
            return;
        };
        let new = (self.open_page.listed).lay(doc.page.id, doc.laid());
        if let Some(list) = new {
            list.set_scroll_handler(cx.listener(
                |view: &mut Pages, event: &view::ListScrollEvent, _, cx| {
                    view.lines_seen(event.visible_range.clone(), cx)
                },
            ));
        }
    }

    pub(crate) fn lines_seen(&mut self, seen: Range<usize>, cx: Cx) {
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        let (page, laid) = (doc.page.id, doc.laid());
        let was = self.open_page.contents.clone();
        let has_stopped = self.open_page.listed.is_scrolled(seen.clone()) && self.stops_moving();
        self.open_page.contents.heard_lines(page, seen, &laid.heads);
        self.settle_here(cx);
        self.forget_undrawn();
        let reads_another_heading = self.open_page.contents != was;
        if has_stopped | reads_another_heading {
            cx.notify();
        }
    }

    pub(crate) fn line_told(&mut self, asked: u64, spot: Spot, place: Bounds<Pixels>, cx: Cx) {
        if self.open_page.listed.told(asked, spot, place) {
            cx.notify();
        }
    }

    pub(crate) fn brings_into_sight(&mut self, owed: Option<Owed>, cx: Cx) {
        match owed {
            None => return,
            Some(Owed::Look) => {}
            Some(Owed::Move(hidden)) => self.open_page.listed.moves(hidden),
        }
        cx.notify();
    }

    pub(crate) fn stops_moving(&mut self) -> bool {
        let struck = std::mem::take(&mut self.open_page.struck);
        self.open_page.listed.stop() || !struck.is_empty()
    }

    pub(crate) fn shows_tick(&mut self, id: BlockId, is_done: bool) {
        match is_done {
            true => self.open_page.struck.insert(id),
            false => self.open_page.struck.remove(&id),
        };
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        if let Some(line) = line_of(&doc.rows, id) {
            self.open_page.listed.turns(id, line, &doc.laid());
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
                Line::Table(3, 4),
                Line::Table(3, 7),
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
        assert!(!doc.laid().lines.contains(&Line::Table(3, 4)));
    }

    #[test]
    fn a_block_is_found_on_its_line_a_table_line_or_cell_on_its_own_and_a_table_on_its_head() {
        let doc = doc();
        assert_eq!(line_of(&doc.rows, 10), Some(Line::Block(10)));
        assert_eq!(line_of(&doc.rows, 3), Some(Line::Table(3, 4)));
        assert_eq!(line_of(&doc.rows, 7), Some(Line::Table(3, 7)));
        assert_eq!(line_of(&doc.rows, 9), Some(Line::Table(3, 7)));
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
    fn a_row_or_cell_on_the_page_has_a_field_drawn_and_one_that_left_it_or_shows_no_words_none() {
        let picture = pages::Kind::Code {
            lang: "mermaid".into(),
        };
        let toggled = |open| {
            let blocks = vec![
                block(pages::TITLE, None, pages::Kind::Title, 1),
                block(2, None, pages::Kind::Toggle { open }, 2),
                block(3, Some(2), pages::Kind::Paragraph, 1),
                block(4, None, pages::Kind::Divider, 3),
                block(5, None, picture.clone(), 4),
            ];
            doc_of(Tree::of(blocks))
        };
        let drawn = |doc: Doc| [pages::TITLE, 2, 3, 4, 9].map(|id| doc.draws_a_field_of(id, None));
        let pictured = [None, Some(3), Some(5)];
        let pictured = pictured.map(|in_hand| toggled(true).draws_a_field_of(5, in_hand));
        assert_eq!(pictured, [false, false, true]);
        assert_eq!(drawn(toggled(true)), [true, true, true, false, false]);
        assert_eq!(drawn(toggled(false)), [true, true, false, false, false]);
        let table = doc();
        assert_eq!(
            [3, 7, 9].map(|id| table.draws_a_field_of(id, None)),
            [false, false, true]
        );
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
