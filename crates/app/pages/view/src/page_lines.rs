//! The open page as its list draws it: a line for each block, one for each line of a table and one
//! for the page's end, every line lowered so the app's reach spans the whole page; laid by the doc when
//! its shape changes, the list brought to it then and turned to where a reader or caret is sent.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use pages_contract::{BlockId, PageId};
use view::prelude::*;

use crate::block::{Kind, Shape};
use crate::doc::{Row, TableLine};
use crate::languages::on_paper;
use crate::sight::Owed;
use crate::slides::{Leaving, Placing, Slides, Spot};
use crate::{Cx, Pages};

/// One line of the page's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

/// The page's lines, the line each heading the contents list stands on, its tables with how deep in
/// other blocks each is, and where each block is, by its number.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Laid {
    pub(crate) lines: Vec<Line>,
    pub(crate) heads: BTreeMap<BlockId, usize>,
    pub(crate) tables: Vec<(BlockId, usize)>,
    places: Vec<(BlockId, Place)>,
}

/// Where a block is: in which of the page's rows, and on which line, for a block inside another or a
/// table's line or cell the line that has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) row: usize,
    pub(crate) line: usize,
    pub(crate) cell: Option<CellAt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellAt {
    pub(crate) table: BlockId,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

pub(crate) fn laid(rows: &[Row]) -> Laid {
    let mut laid = Laid::default();
    for (at, row) in rows.iter().enumerate() {
        if matches!(row.block.kind, Kind::Heading(_)) {
            laid.heads.insert(row.id, laid.lines.len());
        }
        laid.lay(row, at);
    }
    laid.lines.push(Line::End);
    laid.places.sort_unstable_by_key(|(block, _)| *block);
    laid
}

impl Laid {
    fn lay(&mut self, row: &Row, at: usize) {
        let mut place = Place {
            row: at,
            line: self.lines.len(),
            cell: None,
        };
        if !row.block.kind.is_table() {
            self.lines.push(Line::Block(row.id));
            return self.hold(row, place, 0);
        }
        self.tables.push((row.id, 0));
        self.places.push((row.id, place));
        for (at, line) in row.lines.iter().enumerate() {
            self.lines.push(Line::Table(row.id, line.id));
            self.hold_line(row.id, at, line, place);
            place.line += 1;
        }
        if row.lines.is_empty() {
            self.lines.push(Line::Table(row.id, row.id));
        }
        for child in &row.children {
            self.lay(child, at);
        }
    }

    fn hold(&mut self, row: &Row, place: Place, depth: usize) {
        self.places.push((row.id, place));
        if row.block.kind.is_table() {
            self.tables.push((row.id, depth));
        }
        for (at, line) in row.lines.iter().enumerate() {
            self.hold_line(row.id, at, line, place);
        }
        for child in &row.children {
            self.hold(child, place, depth + 1);
        }
    }

    fn hold_line(&mut self, table: BlockId, at: usize, line: &TableLine, place: Place) {
        self.places.push((line.id, place));
        for (column, cell) in line.cells.iter().enumerate() {
            let here = CellAt {
                table,
                line: at,
                column,
            };
            self.places.push((
                cell.id,
                Place {
                    cell: Some(here),
                    ..place
                },
            ));
        }
    }

    pub(crate) fn place(&self, block: BlockId) -> Option<Place> {
        let at = self.places.binary_search_by_key(&block, |(id, _)| *id);
        at.ok().map(|at| self.places[at].1)
    }

    /// The line `block` is drawn on: its own, that of the block it is inside, or for a table, a table
    /// line or a cell, that line.
    pub(crate) fn line_of(&self, block: BlockId) -> Option<Line> {
        let place = self.place(block)?;
        self.lines.get(place.line).copied()
    }

    pub(crate) fn numbers_of(&self, block: BlockId) -> Option<Range<usize>> {
        let first = self.place(block)?.line;
        let is_its = |line: &&Line| matches!(line, Line::Table(table, _) if *table == block);
        let lines = self.lines.iter().skip(first).take_while(is_its).count();
        Some(first..first + lines.max(1))
    }
}

pub(crate) fn blocks_on_line(row: &Row, line: usize) -> impl Iterator<Item = BlockId> + '_ {
    let whole = (line == 0).then_some(row.id);
    let own = row.lines.get(line).into_iter();
    let own = own.flat_map(|line| {
        let cells = line.cells.iter().map(|cell| cell.id);
        std::iter::once(line.id).chain(cells)
    });
    whole.into_iter().chain(own)
}

pub(crate) fn own_line(row: &Row, block: BlockId) -> Option<usize> {
    let mut lines = 0..row.lines.len().max(1);
    lines.find(|line| blocks_on_line(row, *line).any(|id| id == block))
}

/// What a mark beside `block` is drawn at: a block, or one line of a table.
pub(crate) type Beside = (BlockId, usize);

pub(crate) fn beside(rows: &[Row], block: BlockId) -> Option<Beside> {
    rows.iter().find_map(|row| {
        let own = own_line(row, block).map(|line| (row.id, line));
        own.or_else(|| {
            let inside = beside(&row.children, block)?;
            Some(match row.is_folded() {
                true => (row.id, 0),
                false => inside,
            })
        })
    })
}

pub(crate) fn drawn_at(rows: &[Row], block: BlockId) -> Option<Beside> {
    rows.iter().find_map(|row| {
        let own = own_line(row, block).map(|line| (row.id, line));
        let inside = || drawn_at(&row.children, block);
        own.or_else(|| (!row.is_folded()).then(inside).flatten())
    })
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
    /// Into sight, and to the top of a page that was not in sight before.
    Into(Line),
    AtTop(Top),
}

impl Aim {
    fn at_the_top(self) -> Self {
        let above = px(0.);
        match self {
            Aim::Into(line) => Aim::AtTop(Top { line, above }),
            Aim::AtTop(_) => self,
        }
    }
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
        let newest = laid.clone();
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
        let aim = self.aim.take().map(|aim| match is_new {
            true => aim.at_the_top(),
            false => aim,
        });
        let is_behind = !Rc::ptr_eq(&drawn.laid, &newest);
        self.aim = aim.filter(|aim| !drawn.turned_to(*aim) & is_behind);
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

    pub(crate) fn aim_at_the_top(&mut self, line: Line) {
        self.aims(Aim::Into(line).at_the_top());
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
            false => self.slides.begin_within(line),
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

    /// The lines drawn another way than they stand.
    pub(crate) fn placed(&self) -> BTreeMap<Line, Placing> {
        let lines = (self.drawn.as_ref()).map_or(&[][..], |drawn| drawn.laid.lines.as_slice());
        let placed = self.slides.placed();
        let placed = placed.filter_map(|(at, placing)| Some((*lines.get(at)?, placing)));
        placed.collect()
    }

    pub(crate) fn asks_the_paper(&self) -> Option<u64> {
        self.slides.asks_the_paper()
    }

    pub(crate) fn slides_within(&self) -> Option<Line> {
        self.slides.within()
    }

    pub(crate) fn leaving(&self) -> &[Leaving] {
        self.slides.leaving()
    }
}

pub(crate) fn position(laid: &Laid, line: Line) -> Option<usize> {
    let block = match line {
        Line::Block(id) | Line::Table(_, id) => id,
        Line::End => return laid.lines.len().checked_sub(1),
    };
    let at = laid.place(block)?.line;
    (laid.lines.get(at) == Some(&line)).then_some(at)
}

impl Pages {
    pub(crate) fn lay_lines(&mut self, cx: Cx) {
        let Some(doc) = on_paper(&self.doc, &self.open_page.language) else {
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
        let Some(doc) = self.on_paper() else {
            return;
        };
        let (page, laid) = (doc.page.id, doc.laid());
        let was = self.open_page.contents.clone();
        let has_stopped = self.open_page.listed.is_scrolled(seen.clone()) && self.stops_moving();
        self.open_page.contents.heard_lines(page, seen, &laid.heads);
        self.settle_here(cx);
        self.forget_undrawn();
        self.read_commenters(cx);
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
        let laid = doc.laid();
        if let Some(line) = laid.line_of(id) {
            self.open_page.listed.turns(id, line, &laid);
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
        assert_eq!(laid.tables, [(3, 0)]);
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
        doc.split(10, 0..0).expect("the heading splits");
        assert_eq!(*doc.laid(), laid(&doc.rows));
        doc.remove_row(3).expect("the table goes");
        assert_eq!(*doc.laid(), laid(&doc.rows));
        assert!(!doc.laid().lines.contains(&Line::Table(3, 4)));
    }

    #[test]
    fn a_block_is_found_on_its_line_a_table_line_or_cell_on_its_own_and_a_table_on_its_head() {
        let doc = doc();
        assert_eq!(doc.line_of(10), Some(Line::Block(10)));
        assert_eq!(doc.line_of(3), Some(Line::Table(3, 4)));
        assert_eq!(doc.line_of(7), Some(Line::Table(3, 7)));
        assert_eq!(doc.line_of(9), Some(Line::Table(3, 7)));
        assert_eq!(doc.line_of(99), None);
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
        let on_the_page = doc().rows;
        let in_a_toggle = |open| {
            let mut toggle = doc_of(toggled(open)).rows.remove(1);
            toggle.children = doc().rows;
            vec![toggle]
        };
        for rows in [on_the_page, in_a_toggle(true)] {
            assert_eq!(beside(&rows, 3), Some((3, 0)));
            assert_eq!(beside(&rows, 7), Some((3, 1)));
            assert_eq!(beside(&rows, 9), Some((3, 1)));
        }
        assert_eq!(beside(&in_a_toggle(false), 9), Some((2, 0)));
        for id in [3, 7, 9] {
            assert_eq!(drawn_at(&in_a_toggle(true), id), beside(&doc().rows, id));
            assert_eq!(drawn_at(&in_a_toggle(false), id), None);
        }
    }

    #[test]
    fn a_line_holds_its_row_and_in_a_table_its_own_block_and_cells_the_table_on_the_first() {
        let doc = doc();
        let holds = |id: BlockId, line: usize| -> Vec<BlockId> {
            blocks_on_line(doc.row(id).expect("a row"), line).collect()
        };
        assert_eq!(holds(10, 0), [10]);
        assert_eq!(holds(3, 0), [3, 4, 5, 6]);
        assert_eq!(holds(3, 1), [7, 8, 9]);
        assert!(holds(3, 2).is_empty());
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
