//! The page being edited: its blocks as rows, each over a host field, and the edits made between
//! blocks (split, join, turn into, paste). It answers the asks the view sends the host; it never
//! sends one itself.
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::{BlockEdit, BlockId, Change, Event, Splice, TITLE, markdown};
use view::TextField;
use view::wire::{Mark, TextChange, WidgetCommand};

use crate::block::{Block, Kind, Shape};
use crate::blocks::{self, Drawing, InHand};
use crate::find::Place;
use crate::hand::{self, Asked, Hand};
use crate::inline::{Inline, Names};
use crate::page_lines::{self, Laid};
use crate::sync::{Gap, Landed, Sync};
use crate::todos;
use crate::unsent::{Key, Saving};

/// One block on screen: its kind, its words and their field, its table's lines and the blocks inside
/// it.
pub(crate) struct Row {
    pub(crate) id: u64,
    pub(crate) block: Block,
    pub(crate) field: TextField,
    pub(crate) lines: Vec<TableLine>,
    pub(crate) children: Vec<Row>,
    asked: Option<Asked>,
    typing: Option<usize>,
}

/// A table's line: its block and its cells, whose words the table's block holds.
pub(crate) struct TableLine {
    pub(crate) id: BlockId,
    pub(crate) cells: Vec<Cell>,
}

/// A table's cell: its block and the field over its words.
pub(crate) struct Cell {
    pub(crate) id: BlockId,
    pub(crate) field: TextField,
    asked: Option<Asked>,
    typing: Option<usize>,
}

/// A page open in the editor.
pub(crate) struct Doc {
    pub(crate) page: pages_contract::Page,
    pub(crate) rows: Vec<Row>,
    pub(crate) next: u64,
    pub(crate) sync: Sync,
    /// The account that writes in it: its words are never sent as another's.
    pub(crate) by: Option<u64>,
    pub(crate) saving: Saving,
    /// The page's number as the last edit was made of it, and why that edit was refused, until the
    /// feed tells whether the page has moved since: then it is made again, else the refusal is said.
    made_at: u64,
    pub(crate) held_back: Option<String>,
    /// The feed no longer tells how the page moved: it is to be read whole.
    pub(crate) stale: bool,
    pub(crate) is_recorded: bool,
    moved: Moved,
    laid: OnceCell<Rc<Laid>>,
    todos: OnceCell<Todos>,
    stood_before: BTreeMap<BlockId, BlockId>,
}

/// How many of a page's to-dos are done, of how many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Todos {
    pub(crate) done: usize,
    pub(crate) of: usize,
}

impl Todos {
    pub(crate) fn share(self) -> f32 {
        self.done as f32 / self.of.max(1) as f32
    }

    fn count(&mut self, rows: &[Row]) {
        for row in rows {
            if let Kind::Todo { .. } = row.block.kind {
                self.of += 1;
                self.done += usize::from(row.block.checked);
            }
            self.count(&row.children);
        }
    }
}

#[derive(Default)]
pub(crate) struct Moved {
    pub(crate) rows: BTreeSet<u64>,
    pub(crate) shape: bool,
}

/// Where the caret goes once an edit lands: the row and the offset in its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caret {
    pub(crate) row: u64,
    pub(crate) at: usize,
}

/// What the screen does once something landed: what the fields are asked, each by its row or cell,
/// how the words a menu stands in moved, and where the caret goes when its block is drawn elsewhere
/// or was joined into another.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Drawn {
    pub(crate) asks: Vec<(BlockId, WidgetCommand)>,
    pub(crate) edits: BTreeMap<BlockId, Vec<Splice>>,
    pub(crate) lands: Option<Caret>,
}

impl Drawn {
    fn lands_at(&mut self, place: Option<(Caret, WidgetCommand)>) {
        if let Some((caret, ask)) = place {
            self.lands = Some(caret);
            self.asks.push((caret.row, ask));
        }
    }
}

impl Cell {
    pub(crate) fn of(id: BlockId, words: &Inline) -> Self {
        Cell {
            id,
            field: hand::seeded(words),
            asked: None,
            typing: None,
        }
    }

    pub(crate) fn hand<'a>(&'a mut self, words: &'a mut Inline) -> Hand<'a> {
        Hand {
            id: self.id,
            links: false,
            inline: words,
            field: &mut self.field,
            asked: &mut self.asked,
            typing: &mut self.typing,
        }
    }
}

impl Row {
    fn new(next: &mut u64, mut block: Block) -> Self {
        let id = match block.kind {
            Kind::Title => TITLE,
            _ => blocks::mint(next),
        };
        let children = std::mem::take(&mut block.children).into_iter();
        let children = children.map(|child| Row::new(next, child)).collect();
        let mut row = Row {
            children,
            ..Row::at(id, block)
        };
        row.name_lines(next);
        row
    }

    pub(crate) fn at(id: BlockId, block: Block) -> Self {
        Row {
            id,
            field: hand::seeded(&block.inline),
            block,
            lines: Vec::new(),
            children: Vec::new(),
            asked: None,
            typing: None,
        }
    }

    fn name_lines(&mut self, next: &mut u64) {
        let line = |words: &Vec<Inline>| TableLine {
            id: blocks::mint(next),
            cells: (words.iter())
                .map(|words| Cell::of(blocks::mint(next), words))
                .collect(),
        };
        self.lines = self.block.rows.iter().map(line).collect();
    }

    pub(crate) fn hand(&mut self) -> Hand<'_> {
        Hand {
            id: self.id,
            links: self.block.kind.has_inline(),
            inline: &mut self.block.inline,
            field: &mut self.field,
            asked: &mut self.asked,
            typing: &mut self.typing,
        }
    }

    fn cell_hand(&mut self, cell: BlockId) -> Option<Hand<'_>> {
        let lines = self.lines.iter_mut().zip(&mut self.block.rows);
        let mut cells = lines.flat_map(|(line, words)| line.cells.iter_mut().zip(words));
        let (cell, words) = cells.find(|(each, _)| each.id == cell)?;
        Some(cell.hand(words))
    }

    fn holding(&self, cell: BlockId) -> Option<(&TableLine, &Cell)> {
        let mut lines = self.lines.iter();
        lines.find_map(|line| Some((line, line.cells.iter().find(|each| each.id == cell)?)))
    }

    /// The table's line `cell` is on.
    pub(crate) fn line_holding(&self, cell: BlockId) -> Option<BlockId> {
        self.holding(cell).map(|(line, _)| line.id)
    }

    pub(crate) fn column_of(&self, cell: BlockId) -> Option<usize> {
        let (line, _) = self.holding(cell)?;
        line.cells.iter().position(|each| each.id == cell)
    }

    fn cell_beside(&self, cell: BlockId, after: bool) -> Option<BlockId> {
        let at = self.line_at(self.line_holding(cell)?);
        let next = match after {
            true => at + 1,
            false => at.checked_sub(1)?,
        };
        let cells = &self.lines.get(next)?.cells;
        let beside = cells.get(self.column_of(cell)?).or(cells.last());
        beside.map(|cell| cell.id)
    }

    pub(crate) fn is_answering_in(&self, cell: BlockId) -> bool {
        (self.holding(cell)).is_some_and(|(_, cell)| cell.asked.is_some())
    }

    /// Where among the table's lines `line` is, a table without lines drawing one as its own.
    pub(crate) fn line_at(&self, line: BlockId) -> usize {
        let at = self.lines.iter().position(|each| each.id == line);
        at.unwrap_or_default()
    }

    pub(crate) fn line_id(&self, at: usize) -> BlockId {
        self.lines.get(at).map_or(self.id, |line| line.id)
    }

    /// The field's selection in the words of the block, which may be ahead of the field.
    pub(crate) fn selection(&self) -> std::ops::Range<usize> {
        hand::selection(&self.field, self.asked.as_ref())
    }

    pub(crate) fn is_answering(&self) -> bool {
        self.asked.is_some()
    }

    pub(crate) fn block(&self) -> Block {
        let mut block = self.block.clone();
        block.children = self.children.iter().map(Row::block).collect();
        block
    }

    pub(crate) fn is_folded(&self) -> bool {
        matches!(self.block.kind, Kind::Toggle { open: false })
    }

    pub(crate) fn takes_text(&self) -> bool {
        self.block.kind.has_words()
    }

    pub(crate) fn reseed(&mut self, inline: Inline) {
        self.hand().reseed(inline);
    }

    fn reseed_all(&mut self) {
        let words = self.block.inline.clone();
        self.reseed(words);
        for (line, words) in self.lines.iter_mut().zip(&mut self.block.rows) {
            for (cell, words) in line.cells.iter_mut().zip(words) {
                let held = words.clone();
                cell.hand(words).reseed(held);
            }
        }
        for child in &mut self.children {
            child.reseed_all();
        }
    }
}

pub(crate) fn taken(from: usize, to: usize) -> Vec<Splice> {
    let splice = Splice {
        at: from as u32,
        delete: (to - from) as u32,
        insert: String::new(),
    };
    Vec::from_iter((from < to).then_some(splice))
}

impl Doc {
    pub(crate) fn of(page: pages_contract::Page, sync: Sync, mut next: u64) -> Self {
        let mut rows = blocks::rows_of(&sync.heard);
        if rows.len() == 1 {
            let blank = Block::new(Kind::Paragraph, Inline::default());
            rows.push(Row::new(&mut next, blank));
        }
        Doc {
            page,
            rows,
            next,
            sync,
            by: None,
            saving: Saving::Saved,
            made_at: 0,
            held_back: None,
            stale: false,
            is_recorded: false,
            moved: Moved {
                rows: BTreeSet::new(),
                shape: true,
            },
            laid: OnceCell::new(),
            todos: OnceCell::new(),
            stood_before: BTreeMap::new(),
        }
    }

    pub(crate) fn markdown(&self) -> String {
        let nodes: Vec<_> = (self.rows.iter())
            .map(|row| blocks::node_of(&row.block()))
            .collect();
        format!("{}\n", markdown::write(&nodes))
    }

    pub(crate) fn send(&mut self, tag: u64) -> Option<Vec<BlockEdit>> {
        self.sync.send(&blocks::wanted(&self.rows), tag)
    }

    pub(crate) fn key(&self) -> Key {
        (self.by, self.page.id)
    }

    pub(crate) fn next_edit(&mut self, seated: bool) -> Option<(u64, Vec<BlockEdit>)> {
        if self.saving == Saving::Saved {
            return None;
        }
        if self.sync.flight.is_some() | self.held_back.is_some() {
            self.saving = Saving::Sending;
            return None;
        }
        let tag = blocks::mint(&mut self.next);
        self.made_at = self.sync.seq;
        let edits = self.send(tag);
        self.saving = match (&edits, seated) {
            (None, _) => Saving::Saved,
            (Some(_), true) => Saving::Sending,
            (Some(_), false) => Saving::Edited,
        };
        if !seated {
            self.sync.lost();
            return None;
        }
        edits.map(|edits| (tag, edits))
    }

    pub(crate) fn refused(&mut self, why: String) {
        self.sync.start_over();
        self.held_back = None;
        self.saving = Saving::Refused(why);
    }

    pub(crate) fn hold_back(&mut self, why: String) {
        self.sync.lost();
        self.held_back = Some(why);
        self.saving = Saving::Sending;
    }

    /// The page is read to its end since an edit was refused: whether the refusal is to be said.
    pub(crate) fn let_go_of_held_back(&mut self) -> bool {
        let Some(why) = self.held_back.take() else {
            return false;
        };
        let has_moved = self.sync.seq > self.made_at;
        match has_moved {
            true => self.saving = Saving::Edited,
            false => self.refused(why),
        }
        !has_moved
    }

    pub(crate) fn unheard(&mut self, why: String) {
        self.sync.set_unheard(true);
        self.saving = Saving::Refused(why);
    }

    pub(crate) fn reseed(&mut self) {
        for row in &mut self.rows {
            row.reseed_all();
        }
        self.reshaped();
    }

    pub(crate) fn hear(
        &mut self,
        event: &Event,
        me: Option<u64>,
        in_hand: InHand,
    ) -> Result<Drawn, Gap> {
        let flew = self.sync.flown_over();
        let wanted = blocks::wanted(&self.rows);
        let landed = self.sync.hear(event, me, &wanted)?;
        let mut drawn = self.draw(landed, in_hand);
        if self.sync.flight.is_none() {
            drawn.lands_at(self.show_hidden_words(&flew, in_hand));
        }
        Ok(drawn)
    }

    pub(crate) fn reread(
        &mut self,
        page: pages_contract::Page,
        sync: Sync,
        in_hand: InHand,
    ) -> Drawn {
        let flew = self.sync.flown_over();
        let wanted = blocks::wanted(&self.rows);
        self.page = page;
        let landed = self.sync.read_again(sync, &wanted);
        let mut drawn = self.draw(landed, in_hand);
        drawn.lands_at(self.show_hidden_words(&flew, in_hand));
        drawn
    }

    fn draw(&mut self, landed: Option<Landed>, in_hand: InHand) -> Drawn {
        let Some(landed) = landed else {
            return Drawn::default();
        };
        let held = in_hand.row.and_then(|id| {
            let said = self.row(id)?.selection().start;
            Some((id, in_hand.sent_to.unwrap_or(said)))
        });
        let stood_in = held.and_then(|(id, _)| self.blocks_around(id));
        let was = blocks::shape(&self.rows);
        let rows = std::mem::take(&mut self.rows);
        let mut drawing = Drawing::over(&landed.stands, &landed.edits, in_hand, rows);
        self.rows = drawing.rows();
        let Drawing { asks, moved, .. } = drawing;
        self.moved.rows.extend(moved);
        if blocks::shape(&self.rows) != was {
            self.reshaped();
        }
        let is_elsewhere = held.is_some_and(|(id, _)| self.blocks_around(id) != stood_in);
        let followed = held.filter(|_| is_elsewhere);
        let mut drawn = Drawn {
            asks,
            edits: landed.edits.clone(),
            lands: None,
        };
        drawn.lands_at(followed.and_then(|held| self.land_where_it_went(&landed, held)));
        drawn
    }

    fn blocks_around(&self, id: BlockId) -> Option<Vec<BlockId>> {
        let at = self.locate(id)?;
        let (_, above) = at.split_last()?;
        let mut rows = &self.rows;
        let mut around = Vec::with_capacity(above.len());
        for index in above {
            let row = rows.get(*index)?;
            around.push(row.id);
            rows = &row.children;
        }
        Some(around)
    }

    fn land_where_it_went(
        &mut self,
        landed: &Landed,
        (id, at): (BlockId, usize),
    ) -> Option<(Caret, WidgetCommand)> {
        let edits = landed.edits.get(&id).map_or(&[][..], Vec::as_slice);
        let at = hand::carried(at, edits);
        let (row, at) = match self.locate(id) {
            Some(_) => (id, at),
            None => {
                let home = landed.joined.get(&id)?;
                (home.into, home.at as usize + at)
            }
        };
        let row = self.row_mut(row)?;
        let words = row.block.inline.clone();
        let at = words.text.floor_char_boundary(at);
        row.reseed(words);
        let ask = hand::caret(&row.field, row.id, at);
        Some((Caret { row: row.id, at }, ask))
    }

    fn show_hidden_words(
        &mut self,
        landed: &BTreeSet<BlockId>,
        in_hand: InHand,
    ) -> Option<(Caret, WidgetCommand)> {
        let mut lands = None;
        for id in landed {
            let hides = |row: &&Row| !row.takes_text() & !row.block.inline.text.is_empty();
            if self.row(*id).filter(hides).is_none() {
                continue;
            }
            let shown = self.show_below(*id);
            let follows = in_hand.holds(*id);
            let shown = shown.and_then(|shown| self.row(shown));
            if let Some(shown) = shown.filter(|_| follows) {
                let at = shown.block.inline.text.len();
                let ask = hand::caret(&shown.field, shown.id, at);
                lands = Some((Caret { row: shown.id, at }, ask));
            }
        }
        lands
    }

    fn show_below(&mut self, id: BlockId) -> Option<BlockId> {
        let words = self.row(id)?.block.inline.clone();
        let mut shown = self.cut_below(id, 0, words)?;
        if let Some(node) = self.sync.acted().nodes.get(&shown.id) {
            let words = blocks::inline_in(&node.text, &node.marks);
            shown = Row::at(shown.id, Block::new(Kind::Paragraph, words));
        }
        self.row_mut(id)?.reseed(Inline::default());
        self.insert_after(id, shown)
    }

    fn act(&mut self, act: BlockEdit) {
        let wanted = blocks::wanted(&self.rows);
        self.sync.act(&wanted, act);
    }

    fn cut(&mut self, id: BlockId, at: usize, new: &Row) {
        let parent = self.locate(id).and_then(|at| self.parent_of(&at));
        self.act(BlockEdit::Split {
            block: id,
            rev: 0,
            at: at as u32,
            new: new.id,
            parent,
            after: Some(id).filter(|id| *id != TITLE),
            kind: new.block.kind.clone(),
        });
    }

    /// A paragraph of the words from `at` on, to stand below the block they are cut from.
    fn cut_below(&mut self, id: BlockId, at: usize, words: Inline) -> Option<Row> {
        if words.text.is_empty() {
            return None;
        }
        let below = self.fresh(Block::new(Kind::Paragraph, words));
        self.cut(id, at, &below);
        Some(below)
    }

    pub(crate) fn title(&self) -> Option<String> {
        self.rows
            .iter()
            .find(|row| row.block.kind == Kind::Title)
            .map(|row| row.block.inline.text.clone())
    }

    pub(crate) fn locate(&self, id: u64) -> Option<Vec<usize>> {
        fn find(rows: &[Row], id: u64, at: &mut Vec<usize>) -> bool {
            for (index, row) in rows.iter().enumerate() {
                at.push(index);
                if (row.id == id) | find(&row.children, id, at) {
                    return true;
                }
                at.pop();
            }
            false
        }
        let mut at = Vec::new();
        find(&self.rows, id, &mut at).then_some(at)
    }

    pub(crate) fn row(&self, id: u64) -> Option<&Row> {
        let at = self.locate(id)?;
        let mut rows = &self.rows;
        let (last, above) = at.split_last()?;
        for index in above {
            rows = &rows[*index].children;
        }
        rows.get(*last)
    }

    pub(crate) fn row_mut(&mut self, id: u64) -> Option<&mut Row> {
        let at = self.locate(id)?;
        let (last, above) = at.split_last()?;
        self.moved.rows.insert(id);
        self.rows_under(above).get_mut(*last)
    }

    /// Whether the page surely draws a field for the words of `block`, a row or a table's cell, with
    /// `in_hand` the row the writer is in: a block drawn as its picture has one there alone.
    pub(crate) fn draws_a_field_of(&self, block: BlockId, in_hand: Option<BlockId>) -> bool {
        fn drawn_in(rows: &[Row], block: BlockId, in_hand: Option<BlockId>) -> bool {
            rows.iter().any(|row| match row.id == block {
                true => {
                    let shows_its_words = !row.block.kind.is_a_picture() | (in_hand == Some(block));
                    row.block.kind.has_field() & shows_its_words
                }
                false => {
                    let is_a_cell = row.holding(block).is_some();
                    is_a_cell || (!row.is_folded() && drawn_in(&row.children, block, in_hand))
                }
            })
        }
        drawn_in(&self.rows, block, in_hand)
    }

    /// The field of `block` is not drawn to answer what it was asked: a row still on the page waits
    /// for nothing and has a new one over its words.
    pub(crate) fn answers_no_more(&mut self, block: BlockId) {
        if let Some(row) = self.row_mut(block) {
            let words = row.block.inline.clone();
            row.reseed(words);
        }
    }

    fn list_mut(&mut self, above: &[usize]) -> &mut Vec<Row> {
        self.reshaped();
        self.rows_under(above)
    }

    fn rows_under(&mut self, above: &[usize]) -> &mut Vec<Row> {
        let mut rows = &mut self.rows;
        for index in above {
            rows = &mut rows[*index].children;
        }
        rows
    }

    /// The lines the page's list draws, laid once each time the rows' shape changes.
    pub(crate) fn laid(&self) -> Rc<Laid> {
        let lay = || Rc::new(page_lines::laid(&self.rows));
        Rc::clone(self.laid.get_or_init(lay))
    }

    pub(crate) fn todos(&self) -> Todos {
        *self.todos.get_or_init(|| {
            let mut todos = Todos::default();
            todos.count(&self.rows);
            todos
        })
    }

    fn reshaped(&mut self) {
        self.moved.shape = true;
        self.laid = OnceCell::new();
        self.todos = OnceCell::new();
    }

    pub(crate) fn take_moved(&mut self) -> Option<Moved> {
        let moved = std::mem::take(&mut self.moved);
        (moved.shape | !moved.rows.is_empty()).then_some(moved)
    }

    pub(crate) fn order(&self) -> Vec<u64> {
        fn walk(rows: &[Row], out: &mut Vec<u64>) {
            for row in rows {
                out.push(row.id);
                if !row.is_folded() {
                    walk(&row.children, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.rows, &mut out);
        out
    }

    fn neighbour(&self, id: u64, after: bool) -> Option<u64> {
        let order = self.order();
        let at = order.iter().position(|each| *each == id)?;
        let mut steps: Box<dyn Iterator<Item = &u64>> = match after {
            true => Box::new(order[at + 1..].iter()),
            false => Box::new(order[..at].iter().rev()),
        };
        steps
            .find(|each| self.row(**each).is_some_and(Row::takes_text))
            .copied()
    }

    pub(crate) fn beside(&self, id: u64, after: bool) -> Option<u64> {
        let order = self.order();
        let at = order.iter().position(|each| *each == id)?;
        match after {
            true => order.get(at + 1).copied(),
            false => order[..at].last().copied(),
        }
    }

    pub(crate) fn words_beside(&self, from: Place, after: bool) -> Option<Place> {
        let row = from.row();
        if let Place::Cell(_, cell) = from {
            let beside = (self.row(row)).and_then(|table| table.cell_beside(cell, after));
            if let Some(cell) = beside {
                return Some(Place::Cell(row, cell));
            }
        }
        let order = self.order();
        let at = order.iter().position(|each| *each == row)?;
        let words = |id: &u64| self.words_of(*id, after);
        match after {
            true => order[at + 1..].iter().find_map(words),
            false => order[..at].iter().rev().find_map(words),
        }
    }

    pub(crate) fn words_of(&self, id: u64, from_above: bool) -> Option<Place> {
        let row = self.row(id)?;
        if row.block.kind.has_field() {
            return Some(Place::Block(id));
        }
        let line = match from_above {
            true => row.lines.first()?,
            false => row.lines.last()?,
        };
        Some(Place::Cell(id, line.cells.first()?.id))
    }

    pub(crate) fn above(&self, id: u64) -> Option<u64> {
        self.neighbour(id, false)
    }

    pub(crate) fn below(&self, id: u64) -> Option<u64> {
        self.neighbour(id, true)
    }

    pub(crate) fn changed(
        &mut self,
        id: u64,
        change: &TextChange,
    ) -> (bool, Option<WidgetCommand>) {
        match self.row_mut(id) {
            Some(row) => row.hand().changed(change),
            None => (false, None),
        }
    }

    pub(crate) fn cell_changed(
        &mut self,
        table: u64,
        cell: u64,
        change: &TextChange,
    ) -> (bool, Option<WidgetCommand>) {
        let hand = self.row_mut(table).and_then(|row| row.cell_hand(cell));
        let Some(mut hand) = hand else {
            return (false, None);
        };
        let (moved, ask) = hand.changed(change);
        let one_line = hand.one_line();
        (moved, ask.or(one_line))
    }

    fn fresh(&mut self, block: Block) -> Row {
        Row::new(&mut self.next, block)
    }

    fn insert_after(&mut self, id: u64, row: Row) -> Option<u64> {
        let at = self.locate(id)?;
        let (last, above) = at.split_last()?;
        let new = row.id;
        self.list_mut(above).insert(last + 1, row);
        Some(new)
    }

    fn remove(&mut self, id: u64) -> Option<Row> {
        let at = self.locate(id)?;
        let (last, above) = at.split_last()?;
        let list = self.list_mut(above);
        let row = list.remove(*last);
        if self.rows.is_empty() {
            let blank = self.fresh(Block::new(Kind::Paragraph, Inline::default()));
            self.rows.push(blank);
        }
        Some(row)
    }

    pub(crate) fn split(&mut self, id: u64, at: usize) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let row = self.row(id)?;
        let kind = row.block.kind.clone();
        let (typing, pending) = (row.typing, row.asked.is_some());
        let inline = row.block.inline.clone();
        let at = at.min(inline.text.len());
        let empty = inline.text.is_empty();
        let leaves = empty & (kind.is_list() | matches!(kind, Kind::Quote | Kind::Callout(_)));
        if leaves {
            let outdented = match kind.indent() {
                0 => Kind::Paragraph,
                indent => with_indent(&kind, indent - 1),
            };
            self.turn_into(id, outdented);
            return Some((Caret { row: id, at: 0 }, Vec::new()));
        }
        let into_toggle = matches!(kind, Kind::Toggle { open: true }) & (at == inline.text.len());
        let next = match &kind {
            Kind::Bullet { .. } | Kind::Todo { .. } | Kind::Quote | Kind::Callout(_) => {
                kind.clone()
            }
            Kind::Numbered { indent, number } => Kind::Numbered {
                indent: *indent,
                number: number + 1,
            },
            _ => Kind::Paragraph,
        };
        let tail = inline.slice(at..inline.text.len());
        let new = self.fresh(Block::new(next, tail));
        if at < inline.text.len() {
            self.cut(id, at, &new);
        }
        let mut kept = inline.slice(0..at);
        let linked = kind.has_inline() & !pending && kept.link_bare(0..0, typing, None);
        let mut commands = Vec::new();
        if (at < inline.text.len()) | linked {
            let row = self.row_mut(id)?;
            row.typing = None;
            let cut = taken(at, inline.text.len());
            commands.extend(row.hand().put(kept, cut, Some(at)));
        }
        let new_id = new.id;
        match into_toggle {
            true => self.row_mut(id)?.children.insert(0, new),
            false => {
                self.insert_after(id, new)?;
            }
        }
        Some((Caret { row: new_id, at: 0 }, commands))
    }

    pub(crate) fn join_back(&mut self, id: u64) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let row = self.row(id)?;
        let kind = row.block.kind.clone();
        if !matches!(kind, Kind::Paragraph | Kind::Title) {
            let plain = match kind.indent() {
                0 => Kind::Paragraph,
                indent => with_indent(&kind, indent - 1),
            };
            self.turn_into(id, plain);
            return Some((Caret { row: id, at: 0 }, Vec::new()));
        }
        let at = self.locate(id)?;
        let first_in_list = *at.last()? == 0;
        if first_in_list & (at.len() > 1) {
            let moved = self.remove(id)?;
            let parent = self.parent_of(&at)?;
            let new = moved.id;
            self.insert_after(parent, moved)?;
            return Some((Caret { row: new, at: 0 }, Vec::new()));
        }
        let previous = self.above(id)?;
        let previous_row = self.row(previous)?;
        if matches!(previous_row.block.kind, Kind::Code { .. } | Kind::Raw) {
            let end = previous_row.block.inline.text.len();
            return Some((
                Caret {
                    row: previous,
                    at: end,
                },
                Vec::new(),
            ));
        }
        self.join(id, previous)
    }

    pub(crate) fn join_forward(&mut self, id: u64) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let next = self.below(id)?;
        let next_row = self.row(next)?;
        if !next_row.block.kind.has_inline() {
            return None;
        }
        self.join(next, id)
    }

    fn join(&mut self, id: u64, into: u64) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.act(BlockEdit::Join { block: id, into });
        let gone = self.remove(id)?;
        let target = self.row_mut(into)?;
        let end = target.block.inline.text.len();
        let mut joined = target.block.inline.clone();
        joined.append(&gone.block.inline);
        target.reseed(joined);
        let command = hand::caret(&target.field, into, end);
        match into == TITLE {
            true => {
                self.rows.splice(1..1, gone.children);
            }
            false => target.children.extend(gone.children),
        }
        Some((Caret { row: into, at: end }, vec![command]))
    }

    fn parent_of(&self, at: &[usize]) -> Option<u64> {
        let (_, above) = at.split_last()?;
        let mut rows = &self.rows;
        let mut parent = None;
        for index in above {
            let row = rows.get(*index)?;
            parent = Some(row.id);
            rows = &row.children;
        }
        parent
    }

    pub(crate) fn turn_into(&mut self, id: u64, kind: Kind) {
        self.reshaped();
        let Some(row) = self.row(id) else {
            return;
        };
        let was_inline = row.block.kind.has_inline();
        let held = row.block.inline.clone();
        let words = match (was_inline, kind.has_inline()) {
            (true, false) if kind.has_words() => {
                let marks = blocks::marks_out(&held);
                Inline::plain(markdown::write_inline(&held.text, &marks))
            }
            (false, true) => Inline::plain(held.text.clone()),
            _ => held.clone(),
        };
        let is_a_new_table = kind.is_table() & row.block.rows.is_empty();
        let shows_words = kind.has_words();
        let words_are_the_link = matches!(kind, Kind::Embed { .. });
        let below = match shows_words | words_are_the_link {
            true => None,
            false => self.cut_below(id, 0, held.clone()),
        };
        let mut next = self.next;
        let Some(row) = self.row_mut(id) else {
            return;
        };
        row.block.kind = kind;
        if is_a_new_table {
            let blank = || vec![Inline::default(), Inline::default()];
            row.block.rows = vec![blank(), blank()];
            row.name_lines(&mut next);
        }
        match shows_words {
            true if words == held => {}
            true => row.reseed(words),
            false => row.reseed(Inline::default()),
        }
        self.next = next;
        if let Some(below) = below {
            self.insert_after(id, below);
        }
    }

    pub(crate) fn add_after(&mut self, id: u64, kind: Kind) -> Option<u64> {
        let mut block = Block::new(kind.clone(), Inline::default());
        if kind.is_table() {
            block.rows = vec![vec![Inline::default(); 2]; 2];
        }
        let row = self.fresh(block);
        self.insert_after(id, row)
    }

    pub(crate) fn remove_row(&mut self, id: u64) -> Option<u64> {
        let landing = self.above(id).or_else(|| self.below(id));
        self.remove(id)?;
        landing.or_else(|| self.rows.first().map(|row| row.id))
    }

    pub(crate) fn span(&self, from: u64, to: u64) -> Vec<u64> {
        for down in [true, false] {
            let mut ids = vec![from];
            let mut at = from;
            while at != to {
                let next = match down {
                    true => self.below(at),
                    false => self.above(at),
                };
                let Some(next) = next else { break };
                ids.push(next);
                at = next;
            }
            if at == to {
                if !down {
                    ids.reverse();
                }
                return ids;
            }
        }
        vec![to]
    }

    pub(crate) fn shift(&mut self, ids: &[u64], down: bool) -> bool {
        let mut order: Vec<(Vec<usize>, u64)> = ids
            .iter()
            .filter_map(|id| Some((self.locate(*id)?, *id)))
            .collect();
        order.sort();
        if down {
            order.reverse();
        }
        let mut moved = false;
        for (_, id) in order {
            let Some(at) = self.locate(id) else { continue };
            let Some((last, above)) = at.split_last() else {
                continue;
            };
            let list = self.list_mut(above);
            let other = match down {
                true => last + 1,
                false => match last.checked_sub(1) {
                    Some(other) => other,
                    None => continue,
                },
            };
            let free = list
                .get(other)
                .is_some_and(|row| !ids.contains(&row.id) & (row.block.kind != Kind::Title));
            if free & (list[*last].block.kind != Kind::Title) {
                list.swap(*last, other);
                moved = true;
            }
        }
        moved
    }

    pub(crate) fn toggle_mark(&mut self, id: u64, mark: Mark, range: std::ops::Range<usize>) {
        let Some(row) = self.row_mut(id) else {
            return;
        };
        if !row.block.kind.has_inline() {
            return;
        }
        row.block.inline.toggle(mark, range);
        row.hand().draw_marks();
    }

    pub(crate) fn toggle_open(&mut self, id: u64) {
        self.reshaped();
        let kind = self.row_mut(id).map(|row| &mut row.block.kind);
        if let Some(Kind::Toggle { open }) = kind {
            *open = !*open;
        }
        if let Some(row) = self.row_mut(id) {
            row.children.iter_mut().for_each(Row::reseed_all);
        }
    }

    pub(crate) fn check(&mut self, id: u64) -> Option<bool> {
        let at = self.locate(id)?;
        let (at, above) = at.split_last()?;
        let row = self.row_mut(id)?;
        if !matches!(row.block.kind, Kind::Todo { .. }) {
            return None;
        }
        row.block.checked = !row.block.checked;
        let is_done = row.block.checked;
        let stood_before = self.stood_before.remove(&id);
        let rows = self.list_mut(above);
        let held = todos::held(rows, *at);
        match is_done {
            true => {
                let end = todos::sinks(rows, &held);
                let next = rows.get(held.end).map(|row| row.id);
                rows[held.start..end].rotate_left(held.len());
                self.stood_before.extend(next.map(|next| (id, next)));
            }
            false => {
                let start = todos::rises(rows, &held, stood_before);
                rows[start..held.end].rotate_right(held.len());
            }
        }
        Some(is_done)
    }

    pub(crate) fn ticks_in(&self, event: &Event) -> Vec<(BlockId, bool)> {
        let news = |change: &Change| {
            let Change::Checked { block, checked, .. } = change else {
                return None;
            };
            let row = self.row(*block)?;
            (row.block.checked != *checked).then_some((*block, *checked))
        };
        event.changes.iter().filter_map(news).collect()
    }

    pub(crate) fn size_columns(&mut self, id: u64, widths: Vec<u32>) {
        let Some(row) = self.row_mut(id) else {
            return;
        };
        if let Some(sized) = row.block.kind.sized(widths) {
            row.block.kind = sized;
        }
    }

    pub(crate) fn copy(&self, ids: &[u64]) -> String {
        let nodes: Vec<_> = ids
            .iter()
            .filter_map(|id| self.row(*id))
            .map(|row| blocks::node_of(&row.block()))
            .collect();
        markdown::write(&nodes)
    }

    pub(crate) fn copy_words(&self, id: u64, range: std::ops::Range<usize>) -> Option<String> {
        let row = self.row(id)?;
        let text = &row.block.inline.text;
        let inside = (range.start <= range.end)
            & (range.end <= text.len())
            & text.is_char_boundary(range.start)
            & text.is_char_boundary(range.end);
        if !inside {
            return None;
        }
        match row.block.kind.has_inline() {
            true => {
                let words = row.block.inline.slice(range);
                let marks = blocks::marks_out(&words);
                Some(markdown::write_inline(&words.text, &marks))
            }
            false => Some(text[range].to_owned()),
        }
    }

    pub(crate) fn paste(
        &mut self,
        id: u64,
        range: std::ops::Range<usize>,
        text: &str,
        names: &Names,
    ) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let text = text.replace("\r\n", "\n");
        let row = self.row(id)?;
        if !row.block.kind.has_inline() {
            let put = Splice {
                at: range.start as u32,
                delete: range.len() as u32,
                insert: text.clone(),
            };
            let mut words = row.block.inline.text.clone();
            words.get(range.clone())?;
            words.replace_range(range.clone(), &text);
            let at = range.start + text.len();
            let row = self.row_mut(id)?;
            let ask = row.hand().put(Inline::plain(words), vec![put], Some(at));
            return Some((Caret { row: id, at }, Vec::from_iter(ask)));
        }
        let pasted: Vec<Block> = (markdown::read(&text, names).iter())
            .map(blocks::block_of_node)
            .collect();
        let one_line = !text.trim_end().contains('\n');
        let inline = row.block.inline.clone();
        let start = range.start.min(inline.text.len());
        let end = range.end.min(inline.text.len()).max(start);
        if one_line {
            let (words, marks) = markdown::read_inline(text.trim_end(), names);
            let words = blocks::inline_in(&words, &marks);
            let mut joined = inline.slice(0..start);
            joined.append(&words);
            let at = joined.text.len();
            joined.append(&inline.slice(end..inline.text.len()));
            let row = self.row_mut(id)?;
            row.reseed(joined);
            let command = hand::caret(&row.field, id, at);
            return Some((Caret { row: id, at }, vec![command]));
        }
        let tail = inline.slice(end..inline.text.len());
        let mut head = inline.slice(0..start);
        let mut blocks = pasted.into_iter();
        let first = blocks.next()?;
        let goes_on =
            first.kind.has_inline() & (head.text.is_empty() | (first.kind == Kind::Paragraph));
        let mut rest: Vec<Block> = Vec::new();
        let turns = goes_on & inline.text.is_empty();
        let kind = first.kind.clone();
        match goes_on {
            true => head.append(&first.inline),
            false => rest.push(first),
        }
        rest.extend(blocks);
        let hides_words = rest.last().is_some_and(|last| !last.kind.has_words());
        if hides_words & !tail.text.is_empty() {
            rest.push(Block::new(Kind::Paragraph, Inline::default()));
        }
        let rest: Vec<Row> = rest.into_iter().map(|block| self.fresh(block)).collect();
        if let Some(last) = rest.last().filter(|_| !tail.text.is_empty()) {
            self.cut(id, end, last);
        }
        let row = self.row_mut(id)?;
        if turns {
            row.block.kind = kind;
        }
        row.reseed(head);
        let mut last_id = id;
        for row in rest {
            last_id = self.insert_after(last_id, row)?;
        }
        let landing = self.row_mut(last_id)?;
        let at = landing.block.inline.text.len();
        if !tail.text.is_empty() {
            let mut joined = landing.block.inline.clone();
            joined.append(&tail);
            landing.reseed(joined);
        }
        let landing = self.row(last_id)?;
        let command = hand::caret(&landing.field, last_id, at);
        Some((Caret { row: last_id, at }, vec![command]))
    }

    pub(crate) fn shortcut(
        &mut self,
        id: u64,
        change: &TextChange,
    ) -> Option<(Caret, Vec<WidgetCommand>)> {
        let typed_space = inserted(change) == Some(" ");
        let composing = change.preedit.is_some();
        let row = self.row(id)?;
        let plain = row.block.kind == Kind::Paragraph;
        if !(typed_space & !composing & plain) {
            return None;
        }
        let words = row.block.inline.clone();
        let caret_at = row.selection().start;
        let typed = words.text.get(..caret_at)?;
        let kind = marker(typed)?;
        let checked = typed == "[x] ";
        let after = words.slice(caret_at..words.text.len());
        let below = match kind == Kind::Divider {
            true => self.cut_below(id, caret_at, after.clone()),
            false => None,
        };
        self.reshaped();
        let row = self.row_mut(id)?;
        row.block.kind = kind.clone();
        row.block.checked = checked;
        if kind == Kind::Divider {
            row.reseed(Inline::default());
            let next = match below {
                Some(below) => below,
                None => self.fresh(Block::new(Kind::Paragraph, Inline::default())),
            };
            let next = self.insert_after(id, next)?;
            return Some((Caret { row: next, at: 0 }, Vec::new()));
        }
        let ask = row.hand().put(after, taken(0, caret_at), Some(0));
        Some((Caret { row: id, at: 0 }, Vec::from_iter(ask)))
    }
}

pub(crate) fn inserted(change: &TextChange) -> Option<&str> {
    let edit = change.edit?;
    let start = edit.range.start as usize;
    change.text.get(start..start + edit.len as usize)
}

pub(crate) fn with_indent(kind: &Kind, indent: u8) -> Kind {
    match kind {
        Kind::Bullet { .. } => Kind::Bullet { indent },
        Kind::Numbered { number, .. } => Kind::Numbered {
            indent,
            number: *number,
        },
        Kind::Todo { .. } => Kind::Todo { indent },
        other => other.clone(),
    }
}

pub(crate) fn marker(typed: &str) -> Option<Kind> {
    let kind = match typed {
        "# " => Kind::Heading(1),
        "## " => Kind::Heading(2),
        "### " => Kind::Heading(3),
        "- " | "* " | "+ " => Kind::Bullet { indent: 0 },
        "[] " | "[ ] " | "[x] " => Kind::Todo { indent: 0 },
        "> " => Kind::Quote,
        "``` " => Kind::Code {
            lang: String::new(),
        },
        "--- " => Kind::Divider,
        _ => {
            let number = typed.strip_suffix(". ")?;
            let number: u32 = number.parse().ok()?;
            Kind::Numbered { indent: 0, number }
        }
    };
    Some(kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::Tree;
    use pages_contract::text;
    use view::wire::{Edit, TextRange};

    const IN_HAND: InHand = InHand {
        row: Some(5),
        words: None,
        sent_to: None,
        host_takes_in: true,
    };

    fn page() -> pages::Page {
        pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 1,
            made: 0,
            seq: 0,
        }
    }

    fn doc(text: &str) -> Doc {
        let mut next = 0;
        let mut nodes = markdown::read(text, &Names::new());
        if let Some(Kind::Heading(1)) = nodes.first().map(|node| &node.kind) {
            nodes[0].kind = Kind::Title;
        }
        let rows = (nodes.iter())
            .map(blocks::block_of_node)
            .map(|block| Row::new(&mut next, block))
            .collect();
        Doc {
            page: page(),
            rows,
            next,
            sync: Sync::default(),
            by: None,
            saving: Saving::Saved,
            made_at: 0,
            held_back: None,
            stale: false,
            is_recorded: false,
            moved: Moved::default(),
            laid: std::cell::OnceCell::new(),
            todos: std::cell::OnceCell::new(),
            stood_before: BTreeMap::new(),
        }
    }

    fn tree(text: &str) -> Tree {
        let block = |id, kind, text: &str, pos| pages::PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 1,
        };
        Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1),
            block(5, pages::Kind::Paragraph, text, 2),
        ])
    }

    fn heard(text: &str) -> Doc {
        Doc::of(page(), Sync::of(1, 0, tree(text)), 100)
    }

    fn typed(field: &TextField, at: u32, cut: u32, text: &str, put: u32) -> TextChange {
        TextChange {
            generation: field.generation(),
            revision: 1,
            edit: Some(Edit {
                range: TextRange {
                    start: at,
                    end: at + cut,
                },
                len: put,
            }),
            text: text.into(),
            cursor: TextRange::caret(text.len()),
            preedit: None,
            tokens: Vec::new(),
            marks: None,
        }
    }

    #[test]
    fn a_field_not_drawn_to_answer_is_made_anew_over_the_words() {
        let mut page = heard("hello");
        let theirs = landed(1, 2, 9, vec![put(0, "A ")]);
        let drawn = page.hear(&theirs, Some(1), IN_HAND).expect("it follows");
        assert_eq!(drawn.asks.len(), 1);
        assert!(page.row(5).is_some_and(Row::is_answering));
        page.answers_no_more(5);
        page.answers_no_more(9);
        let row = page.row(5).expect("it stands");
        assert_eq!(
            (row.is_answering(), row.field.text().as_str()),
            (false, "A hello")
        );
    }

    fn landed(seq: u64, by: u64, tag: u64, edits: Vec<Splice>) -> Event {
        Event {
            seq,
            height: seq,
            by,
            tag,
            changes: vec![Change::Text {
                block: 5,
                rev: seq + 1,
                edits,
            }],
        }
    }

    fn put(at: u32, insert: &str) -> Splice {
        Splice {
            at,
            delete: 0,
            insert: insert.into(),
        }
    }

    #[test]
    fn anothers_words_reach_the_field_and_what_was_typed_before_they_showed_is_kept() {
        let mut page = heard("hello");
        let commands = page.hear(&landed(1, 2, 9, vec![put(0, "A ")]), Some(1), IN_HAND);
        assert_eq!(commands.map(|drawn| drawn.asks.len()), Ok(1));
        assert_eq!(page.rows[1].block.inline.text, "A hello");
        let field = page.rows[1].field.clone();
        let typing = typed(&field, 5, 0, "hello!", 1);
        field.apply(&typing);
        assert_eq!(page.changed(5, &typing), (true, None));
        assert_eq!(page.rows[1].block.inline.text, "A hello!");
        let echo = typed(&field, 0, 0, "A hello!", 2);
        field.apply(&echo);
        assert_eq!(page.changed(5, &echo), (false, None));
        assert!(page.rows[1].asked.is_none());
        let sent = page.send(7).expect("the typing is sent");
        let [BlockEdit::EditText { block, edits, .. }] = sent.as_slice() else {
            panic!("one text edit: {sent:?}");
        };
        let mut words = "A hello".to_owned();
        text::apply(&mut words, edits).expect("fits");
        assert_eq!((*block, words.as_str()), (5, "A hello!"));
    }

    #[test]
    fn a_link_typed_past_in_a_block_is_linked_in_its_field_and_one_being_typed_waits() {
        let mut doc = heard("see https://x.y/");
        let field = doc.rows[1].field.clone();
        let typing = typed(&field, 16, 0, "see https://x.y/a", 1);
        field.apply(&typing);
        doc.changed(5, &typing);
        assert!(doc.rows[1].block.inline.marks.is_empty());
        let past = typed(&field, 17, 0, "see https://x.y/a ", 1);
        field.apply(&past);
        assert_eq!(doc.changed(5, &past), (true, None));
        let link = Mark::Link("https://x.y/a".into());
        let marked: Vec<(u32, u32, Mark)> = (doc.rows[1].block.inline.marks.iter())
            .map(|mark| (mark.range.start, mark.range.end, mark.mark.clone()))
            .collect();
        assert_eq!(marked, [(4, 17, link.clone())]);
        assert!(field.marks().iter().any(|mark| mark.mark == link));
    }

    fn linked_at(doc: &Doc, id: u64, (start, end): (u32, u32)) -> bool {
        let link = Mark::Link("https://x.y/a".into());
        let row = doc.row(id).expect("the block");
        let at = |mark: &view::wire::TextMark| {
            (mark.mark == link) & ((mark.range.start, mark.range.end) == (start, end))
        };
        row.block.inline.marks.iter().any(at) & row.field.marks().iter().any(at)
    }

    #[test]
    fn a_link_typed_then_left_by_enter_or_by_the_caret_is_linked() {
        for enter in [true, false] {
            let mut doc = heard("see https://x.y/");
            let field = doc.rows[1].field.clone();
            let typing = typed(&field, 16, 0, "see https://x.y/a", 1);
            field.apply(&typing);
            doc.changed(5, &typing);
            assert!(!linked_at(&doc, 5, (4, 17)));
            match enter {
                true => {
                    doc.split(5, 17).expect("a split");
                }
                false => {
                    let away = TextChange {
                        edit: None,
                        cursor: TextRange::caret(0),
                        ..typed(&field, 0, 0, "see https://x.y/a", 0)
                    };
                    assert_eq!(doc.changed(5, &away), (true, None));
                }
            }
            assert!(linked_at(&doc, 5, (4, 17)), "enter {enter}");
        }
    }

    #[test]
    fn anothers_half_typed_link_is_not_linked_by_my_caret_moving_elsewhere() {
        let mut doc = heard("see  and more");
        let field = doc.rows[1].field.clone();
        let at = |text: &str, caret: usize| TextChange {
            edit: None,
            cursor: TextRange::caret(caret),
            ..typed(&field, 0, 0, text, 0)
        };
        let here = at("see  and more", 12);
        field.apply(&here);
        doc.changed(5, &here);
        let heard = doc.hear(
            &landed(1, 2, 9, vec![put(4, "https://exa")]),
            Some(1),
            IN_HAND,
        );
        assert_eq!(heard.map(|drawn| drawn.asks.len()), Ok(1));
        let echo = TextChange {
            cursor: TextRange::caret(23),
            ..typed(&field, 4, 0, "see https://exa and more", 11)
        };
        field.apply(&echo);
        doc.changed(5, &echo);
        assert_eq!(doc.rows[1].typing, None);
        let away = at("see https://exa and more", 0);
        field.apply(&away);
        doc.changed(5, &away);
        assert!(doc.rows[1].block.inline.marks.is_empty());
        assert!(field.marks().is_empty());
    }

    #[test]
    fn anothers_link_put_over_my_caret_is_not_linked_when_i_move_away() {
        let mut doc = heard("see abcdef and more");
        let field = doc.rows[1].field.clone();
        let at = |text: &str, caret: usize| TextChange {
            edit: None,
            cursor: TextRange::caret(caret),
            ..typed(&field, 0, 0, text, 0)
        };
        let here = at("see abcdef and more", 7);
        field.apply(&here);
        doc.changed(5, &here);
        let over = Splice {
            at: 4,
            delete: 6,
            insert: "https://exa".into(),
        };
        let heard = doc.hear(&landed(1, 2, 9, vec![over]), Some(1), IN_HAND);
        assert_eq!(heard.map(|drawn| drawn.asks.len()), Ok(1));
        let echo = TextChange {
            cursor: TextRange::caret(15),
            ..typed(&field, 4, 6, "see https://exa and more", 11)
        };
        field.apply(&echo);
        doc.changed(5, &echo);
        let away = at("see https://exa and more", 0);
        field.apply(&away);
        doc.changed(5, &away);
        assert!(doc.rows[1].block.inline.marks.is_empty());
        assert!(field.marks().is_empty());
    }

    #[test]
    fn a_link_typed_past_while_anothers_words_land_is_linked_once_they_settle() {
        let mut doc = heard("see https://x.y/");
        let field = doc.rows[1].field.clone();
        let typing = typed(&field, 16, 0, "see https://x.y/a", 1);
        field.apply(&typing);
        doc.changed(5, &typing);
        let heard = doc.hear(&landed(1, 2, 9, vec![put(0, "A ")]), Some(1), IN_HAND);
        assert_eq!(heard.map(|drawn| drawn.asks.len()), Ok(1));
        let past = typed(&field, 17, 0, "see https://x.y/a ", 1);
        field.apply(&past);
        doc.changed(5, &past);
        assert!(!linked_at(&doc, 5, (4, 17)));
        let echo = TextChange {
            cursor: TextRange::caret(20),
            ..typed(&field, 0, 0, "A see https://x.y/a ", 2)
        };
        field.apply(&echo);
        assert!(doc.changed(5, &echo).0);
        assert!(linked_at(&doc, 5, (6, 19)));
    }

    #[test]
    fn a_code_block_draws_no_link_its_save_would_drop() {
        let mut code = doc("```\nsee https://x.y/a\n```\n");
        assert!(matches!(code.rows[0].block.kind, Kind::Code { .. }));
        let (id, field) = (code.rows[0].id, code.rows[0].field.clone());
        let text = code.rows[0].block.inline.text.clone();
        let away = TextChange {
            edit: None,
            cursor: TextRange::caret(0),
            ..typed(&field, 0, 0, &text, 0)
        };
        code.changed(id, &away);
        assert!(code.rows[0].block.inline.marks.is_empty());
    }

    #[test]
    fn a_read_again_keeps_what_was_typed_and_not_yet_sent() {
        let mut doc = heard("hello");
        let field = doc.rows[1].field.clone();
        let typing = typed(&field, 5, 0, "hello!", 1);
        field.apply(&typing);
        doc.changed(5, &typing);
        assert!(doc.send(7).is_some());
        let more = typed(&field, 6, 0, "hello!?", 1);
        field.apply(&more);
        doc.changed(5, &more);
        doc.reread(page(), Sync::of(1, 3, tree("X hello!")), IN_HAND);
        assert_eq!(doc.rows[1].block.inline.text, "X hello!?");
        let sent = doc.send(8).expect("what was typed after the flight");
        let [BlockEdit::EditText { edits, .. }] = sent.as_slice() else {
            panic!("one text edit: {sent:?}");
        };
        assert_eq!(edits.as_slice(), [put(8, "?")]);
    }

    #[test]
    fn one_edit_is_in_flight_and_its_landing_frees_the_next() {
        let mut page = heard("hello");
        let field = page.rows[1].field.clone();
        let typing = typed(&field, 5, 0, "hello!", 1);
        field.apply(&typing);
        assert!(page.changed(5, &typing).0);
        assert!(page.send(7).is_some());
        let more = typed(&field, 6, 0, "hello!?", 1);
        field.apply(&more);
        page.changed(5, &more);
        assert_eq!(page.send(8), None);
        let mine = landed(1, 1, 7, vec![put(5, "!")]);
        assert_eq!(page.hear(&mine, Some(1), IN_HAND), Ok(Drawn::default()));
        let sent = page.send(8).expect("the rest goes once the first landed");
        let [BlockEdit::EditText { edits, .. }] = sent.as_slice() else {
            panic!("one text edit: {sent:?}");
        };
        assert_eq!(edits.as_slice(), [put(6, "?")]);
    }

    fn kinds(doc: &Doc) -> Vec<Kind> {
        doc.rows.iter().map(|row| row.block.kind.clone()).collect()
    }

    #[test]
    fn enter_splits_a_block_and_a_list_item_goes_on_as_one() {
        let mut page = doc("- one two\n");
        let first = page.rows[0].id;
        let (caret, _) = page.split(first, 3).expect("a split");
        assert_eq!(
            kinds(&page),
            [Kind::Bullet { indent: 0 }, Kind::Bullet { indent: 0 }]
        );
        assert_eq!(page.row(caret.row).unwrap().block.inline.text, " two");
        assert_eq!(page.markdown(), "- one\n-  two\n");
        let (_, _) = page.split(caret.row, 0).expect("a split");
        let empty = page.rows[1].id;
        page.split(empty, 0).expect("an empty item leaves the list");
        assert_eq!(page.rows[1].block.kind, Kind::Paragraph);
    }

    #[test]
    fn selected_blocks_move_together_past_their_neighbour_and_stop_at_the_ends() {
        let mut page = doc("one\n\ntwo\n\nthree\n\nfour\n");
        let texts = |page: &Doc| -> Vec<String> {
            page.rows
                .iter()
                .map(|row| row.block.inline.text.clone())
                .collect()
        };
        let picked = [page.rows[1].id, page.rows[2].id];
        assert!(page.shift(&picked, true));
        assert_eq!(texts(&page), ["one", "four", "two", "three"]);
        assert!(!page.shift(&picked, true));
        assert!(page.shift(&picked, false));
        assert!(page.shift(&picked, false));
        assert_eq!(texts(&page), ["two", "three", "one", "four"]);
        assert!(!page.shift(&picked, false));
    }

    #[test]
    fn a_span_dragged_upward_lists_and_copies_its_blocks_in_page_order() {
        let page = doc("one\n\ntwo\n\nthree\n");
        let ids: Vec<u64> = page.rows.iter().map(|row| row.id).collect();
        assert_eq!(page.span(ids[2], ids[0]), ids);
        assert_eq!(page.span(ids[0], ids[2]), ids);
        assert_eq!(page.copy(&page.span(ids[2], ids[0])), "one\n\ntwo\n\nthree");
    }

    #[test]
    fn backspace_at_the_start_joins_into_the_block_above() {
        let mut page = doc("one\n\ntwo\n");
        let second = page.rows[1].id;
        let (caret, _) = page.join_back(second).expect("a join");
        assert_eq!(page.rows.len(), 1);
        assert_eq!((caret.at, page.markdown().as_str()), (3, "onetwo\n"));
        let mut list = doc("- item\n");
        let item = list.rows[0].id;
        list.join_back(item)
            .expect("a list item turns back into text");
        assert_eq!(list.markdown(), "item\n");
    }

    #[test]
    fn a_marker_and_a_space_turn_a_paragraph_into_its_block() {
        assert_eq!(marker("## "), Some(Kind::Heading(2)));
        assert_eq!(marker("[] "), Some(Kind::Todo { indent: 0 }));
        assert_eq!(
            marker("3. "),
            Some(Kind::Numbered {
                indent: 0,
                number: 3
            })
        );
        assert_eq!(marker("#"), None);
    }

    #[test]
    fn a_host_that_sends_no_marks_leaves_the_blocks_own_where_the_edit_moved_them() {
        let mut page = doc("say **this** now\n");
        let id = page.rows[0].id;
        let change = TextChange {
            generation: 0,
            revision: 1,
            edit: Some(view::wire::Edit {
                range: view::wire::TextRange::caret(0),
                len: 2,
            }),
            text: "X say this now".into(),
            cursor: view::wire::TextRange::caret(2),
            preedit: None,
            tokens: Vec::new(),
            marks: None,
        };
        assert!(page.changed(id, &change).0);
        let ranges: Vec<(u32, u32)> = page.rows[0]
            .block
            .inline
            .marks
            .iter()
            .map(|mark| (mark.range.start, mark.range.end))
            .collect();
        assert_eq!(ranges, [(6, 10)]);
    }

    #[test]
    fn pasted_markdown_lands_as_blocks_after_the_caret() {
        let mut page = doc("start end\n");
        let id = page.rows[0].id;
        page.paste(id, 6..6, "# Head\n\n- a\n- b\n", &Names::new())
            .expect("pasted");
        assert_eq!(
            kinds(&page),
            [
                Kind::Paragraph,
                Kind::Heading(1),
                Kind::Bullet { indent: 0 },
                Kind::Bullet { indent: 0 }
            ]
        );
        assert_eq!(page.rows[3].block.inline.text, "bend");
        let copied = page.copy(&[page.rows[1].id, page.rows[2].id]);
        assert_eq!(copied, "# Head\n\n- a");
    }
}
