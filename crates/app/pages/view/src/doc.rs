//! The page being edited: its blocks as rows, each over a host field, and the edits made between
//! blocks (split, join, turn into, paste). It answers the asks the view sends the host; it never
//! sends one itself.
mod grid;
mod numbers;
mod past;
mod pictures;
mod tables;

pub(crate) use tables::Ask;

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::{BlockEdit, BlockId, Change, Event, Splice, TITLE, markdown};
use view::TextField;
use view::unsent::Parts;
use view::wire::{ChangedBy, Mark, TextChange, WidgetCommand};

use crate::block::{Block, Kind, Shape};
use crate::blocks::{self, Drawing, InHand, Rewording};
use crate::find::Place;
use crate::hand::{self, Asked, Hand};
use crate::inline::{Inline, Names};
use crate::page_lines::{self, Laid, Line};
use crate::pieces::Pieces;
use crate::sync::{Gap, Landed, Says, Showed, Sync, Tree, Wants};
use crate::todos;
use crate::unsent::{Key, Saving};

pub(crate) use past::{Lands, Way};

/// One block on screen: its kind, its words and their field, its table's lines and the blocks inside
/// it.
pub(crate) struct Row {
    pub(crate) id: u64,
    pub(crate) block: Block,
    pub(crate) field: TextField,
    pub(crate) lines: Vec<TableLine>,
    pub(crate) children: Vec<Row>,
    /// The doc's count as this, a block inside it or its lines last changed.
    pub(crate) moved: u64,
    asked: Option<Asked>,
    typing: Option<usize>,
    unfolded: Option<bool>,
    says: OnceCell<Rc<Says>>,
    links: OnceCell<Vec<String>>,
}

/// How the reader has the toggles they folded or unfolded, each by its block.
pub(crate) type Unfolded = BTreeMap<BlockId, bool>;

/// A table's line: its block and its cells, whose words the table's block holds.
pub(crate) struct TableLine {
    pub(crate) id: BlockId,
    pub(crate) cells: Vec<Cell>,
    /// The doc's count as a cell on it last changed.
    pub(crate) moved: u64,
}

/// A table's cell: its block and the field over its words.
pub(crate) struct Cell {
    pub(crate) id: BlockId,
    pub(crate) field: TextField,
    asked: Option<Asked>,
    typing: Option<usize>,
    says: OnceCell<Rc<Says>>,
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
    pieces: Pieces,
    moved: Moved,
    /// How many times a row was written in or placed: a row drawn at one count is drawn as it stands
    /// while it has moved at none after it.
    count: u64,
    /// This one of the docs opened of the page: another counts from the start.
    reading: Rc<()>,
    shape: Rc<()>,
    laid: OnceCell<Rc<Laid>>,
    todos: OnceCell<Todos>,
    lists_before_the_change: Option<Vec<numbers::Strand>>,
    stood_before: BTreeMap<BlockId, BlockId>,
    past: past::Past,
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
            says: OnceCell::new(),
        }
    }

    pub(crate) fn is_answering(&self) -> bool {
        self.asked.is_some()
    }

    /// What the cell says with `words` in it, made once each time they change.
    pub(crate) fn says(&self, words: &Inline) -> Rc<Says> {
        let says = || Rc::new(blocks::a_cell_says(words));
        Rc::clone(self.says.get_or_init(says))
    }

    pub(crate) fn says_just(&self, says: &Rc<Says>) -> bool {
        self.says.get().is_some_and(|held| Rc::ptr_eq(held, says))
    }

    pub(crate) fn now_says(&mut self, says: &Rc<Says>) {
        self.says = held_as(says, &Kind::Cell);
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

/// `says`, where it says it of a block of `kind`.
fn held_as(says: &Rc<Says>, kind: &Kind) -> OnceCell<Rc<Says>> {
    match says.kind == *kind {
        true => OnceCell::from(Rc::clone(says)),
        false => OnceCell::new(),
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
            moved: 0,
            asked: None,
            typing: None,
            unfolded: None,
            says: OnceCell::new(),
            links: OnceCell::new(),
        }
    }

    /// What the block says, made once each time it is written in.
    pub(crate) fn says(&self) -> Rc<Says> {
        let says = || Rc::new(blocks::says_of(&self.block));
        Rc::clone(self.says.get_or_init(says))
    }

    pub(crate) fn says_just(&self, says: &Rc<Says>) -> bool {
        self.says.get().is_some_and(|held| Rc::ptr_eq(held, says))
    }

    pub(crate) fn now_says(&mut self, says: &Rc<Says>) {
        self.says = held_as(says, &self.block.kind);
        self.links = OnceCell::new();
    }

    /// The links written bare in the block's field and the one it embeds, found once each time it is
    /// written in.
    pub(crate) fn links(&self) -> &[String] {
        self.links.get_or_init(|| {
            let text = self.field.text();
            let bare = markdown::bare_links(&text).into_iter();
            let mut links: Vec<String> = bare.map(|at| markdown::address(&text[at])).collect();
            if let Kind::Embed { link, .. } = &self.block.kind {
                links.push(link.clone());
            }
            links
        })
    }

    fn name_lines(&mut self, next: &mut u64) {
        let rows = self.block.rows.iter();
        self.lines = rows.map(|words| TableLine::of(words, next)).collect();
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

    fn holding(&self, cell: BlockId) -> Option<(&TableLine, &Cell)> {
        let mut lines = self.lines.iter();
        lines.find_map(|line| Some((line, line.cells.iter().find(|each| each.id == cell)?)))
    }

    fn cell_words(&self, at: page_lines::CellAt) -> Option<(&Cell, &Inline)> {
        if self.id != at.table {
            return None;
        }
        let cell = self.lines.get(at.line)?.cells.get(at.column)?;
        let words = self.block.rows.get(at.line)?.get(at.column)?;
        Some((cell, words))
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

    pub(crate) fn foot(&self) -> BlockId {
        self.lines.last().map_or(self.id, |line| line.id)
    }

    /// The field's selection in the words of the block, which may be ahead of the field.
    pub(crate) fn selection(&self) -> std::ops::Range<usize> {
        hand::selection(&self.field, self.asked.as_ref())
    }

    /// Whether all the chosen words have `mark`, which it then takes off as it is asked for again.
    pub(crate) fn is_marked(&self, mark: &Mark) -> bool {
        self.block.inline.has(mark, self.selection())
    }

    pub(crate) fn caret(&self, at: usize) -> (Caret, WidgetCommand) {
        let field = hand::field_id(self.id);
        let goes_there = self.field.replace(field, at..at, "", None, at);
        (Caret { row: self.id, at }, goes_there)
    }

    pub(crate) fn caret_at_the_end(&self) -> (Caret, WidgetCommand) {
        self.caret(self.field.text().len())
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
        let Kind::Toggle { open } = self.block.kind else {
            return false;
        };
        !self.unfolded.unwrap_or(open)
    }

    fn stands_open_for_its_maker(&mut self) {
        self.unfolded = matches!(self.block.kind, Kind::Toggle { .. }).then_some(true);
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
    pub(crate) fn of(page: pages_contract::Page, mut sync: Sync, next: u64) -> Self {
        let heard = sync.heard.clone();
        sync.drawn(&heard, None);
        let mut doc = Doc::showing(page, &heard, sync, next);
        if doc.rows.len() == 1 {
            let blank = doc.fresh(Block::new(Kind::Paragraph, Inline::default()));
            doc.rows.push(blank);
            doc.reshaped();
            doc.begins_its_past();
        }
        doc
    }

    /// `page` with the blocks of `shown` on the screen, whatever of them was sent.
    pub(crate) fn showing(page: pages_contract::Page, shown: &Tree, sync: Sync, next: u64) -> Self {
        let mut doc = Doc {
            page,
            rows: blocks::rows_of(shown),
            next,
            sync,
            by: None,
            saving: Saving::Saved,
            made_at: 0,
            held_back: None,
            stale: false,
            is_recorded: false,
            pieces: Pieces::default(),
            moved: Moved {
                rows: BTreeSet::new(),
                shape: true,
            },
            count: 0,
            reading: Rc::default(),
            shape: Rc::default(),
            laid: OnceCell::new(),
            todos: OnceCell::new(),
            lists_before_the_change: None,
            stood_before: BTreeMap::new(),
            past: past::Past::default(),
        };
        doc.begins_its_past();
        doc
    }

    pub(crate) fn markdown(&self) -> String {
        let nodes: Vec<_> = (self.rows.iter())
            .map(|row| blocks::node_of(&row.block()))
            .collect();
        format!("{}\n", markdown::write(&nodes))
    }

    pub(crate) fn is_unsent(&self) -> bool {
        self.saving != Saving::Saved
    }

    pub(crate) fn send(&mut self, tag: u64) -> Option<Vec<BlockEdit>> {
        if self.sync.is_written_over() {
            self.sync.reshaped();
        }
        self.look();
        let wants = self.wants();
        self.sync.send(&wants, tag)
    }

    /// Looks at the page whole, once each time a block of it may stand elsewhere than last seen.
    pub(crate) fn look(&mut self) {
        if self.sync.apart().is_none() {
            let wants = self.wants();
            self.sync.look(&wants);
        }
    }

    /// What was typed since the page was last looked at whole.
    pub(crate) fn typed_since(&self) -> Vec<BlockEdit> {
        self.sync.typed_since(&self.wants())
    }

    /// The parts its unsent record stands on: as they lie in the store, once all of it is sent.
    pub(crate) fn parts(&mut self) -> Parts {
        match self.saving {
            Saving::Saved => self.pieces.parts(),
            _ => self.pieces.settled(&self.sync),
        }
    }

    fn wants(&self) -> Wants {
        blocks::wants(&self.rows, self.sync.apart())
    }

    /// The count the rows stand at: a row that moved after it is to be drawn again.
    pub(crate) fn count(&self) -> u64 {
        self.count
    }

    pub(crate) fn reading(&self) -> &Rc<()> {
        &self.reading
    }

    pub(crate) fn key(&self) -> Key {
        (self.by, self.page.id)
    }

    /// Whether the page is in the home of an account other than the one here, which alone writes in it.
    pub(crate) fn is_anothers(&self) -> bool {
        match self.page.place {
            pages_contract::Place::Shared => false,
            pages_contract::Place::Home(owner) => self.by != Some(owner),
        }
    }

    pub(crate) fn is_now_by(&mut self, account: u64) {
        self.by = Some(account);
        if self.saving.why_not().is_some() {
            self.saving = Saving::Edited;
        }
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

    pub(crate) fn refused(&mut self, why: Saving) {
        self.sync.start_over();
        self.held_back = None;
        self.saving = why;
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
            false => self.refused(Saving::Refused(why)),
        }
        !has_moved
    }

    pub(crate) fn unheard(&mut self, why: Saving) {
        self.sync.set_unheard(true);
        self.saving = why;
    }

    pub(crate) fn reseed(&mut self) {
        self.count += 1;
        for row in &mut self.rows {
            row.reseed_all();
            row.moved = self.count;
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
        let wants = self.wants();
        let showed = self.sync.showed();
        let landed = self.sync.hear(event, me, &wants)?;
        let mut is_drawn_anew = landed.is_some();
        let mut drawn = self.draw(landed, &showed, in_hand);
        if self.sync.flight.is_none() {
            let (shown, lands) = self.show_hidden_words(&flew, in_hand);
            is_drawn_anew |= shown;
            drawn.lands_at(lands);
        }
        if is_drawn_anew {
            self.past_hears(&drawn.edits);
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
        let wants = self.wants();
        let showed = self.sync.showed();
        self.page = page;
        let landed = self.sync.read_again(sync, &wants);
        let mut drawn = self.draw(landed, &showed, in_hand);
        drawn.lands_at(self.show_hidden_words(&flew, in_hand).1);
        self.past_hears(&drawn.edits);
        drawn
    }

    fn draw(&mut self, landed: Option<Landed>, showed: &Showed, in_hand: InHand) -> Drawn {
        let Some(landed) = landed else {
            return Drawn::default();
        };
        let held = in_hand.row.and_then(|id| {
            let said = self.row(id)?.selection().start;
            Some((id, in_hand.sent_to.unwrap_or(said)))
        });
        let stood_in = held.and_then(|(id, _)| self.blocks_around(id));
        let rewording = Rewording {
            stands: &landed.stands,
            edits: &landed.edits,
            in_hand,
        };
        let typed = self.sync.take_typed();
        let asks = match self.reworded(&landed.stands, showed) {
            Some(blocks) => self.reword(blocks, rewording),
            None => self.draw_anew(rewording),
        };
        self.sync.drawn(&landed.stands, typed);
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

    /// The blocks to be brought to other words, or to a field that is not asked for them any more,
    /// where the page stands as it is drawn but for them.
    fn reworded(&self, stands: &Tree, showed: &Showed) -> Option<BTreeSet<BlockId>> {
        let mut blocks = showed.apart(stands)?;
        blocks.extend(answering(&self.rows));
        let is_kind = |id: &BlockId| {
            let says = self.says(*id).zip(stands.nodes().get(id));
            says.is_some_and(|(says, node)| {
                (&says.kind, says.checked) == (&node.kind, node.checked)
            })
        };
        blocks.iter().all(is_kind).then_some(blocks)
    }

    fn reword(
        &mut self,
        blocks: BTreeSet<BlockId>,
        rewording: Rewording,
    ) -> Vec<(BlockId, WidgetCommand)> {
        let mut asks = Vec::new();
        for id in blocks {
            let Some(node) = rewording.stands.nodes().get(&id) else {
                continue;
            };
            let is_drawn = self.is_drawn(id);
            let table = self.table_holding(id);
            let reworded = match table {
                Some(table) => (self.cell_mut(table, id))
                    .map(|(line, cell, words)| rewording.cell(line, (cell, words), node, is_drawn)),
                None => (self.row_mut(id)).map(|row| rewording.row(row, node, is_drawn)),
            };
            let ask = reworded.and_then(|(_, ask)| ask);
            asks.extend(ask.map(|ask| (id, ask)));
        }
        asks
    }

    fn draw_anew(&mut self, rewording: Rewording) -> Vec<(BlockId, WidgetCommand)> {
        self.count += 1;
        let was = blocks::shape(&self.rows);
        let rows = std::mem::take(&mut self.rows);
        let mut drawing = Drawing::over(rewording, rows, self.count);
        self.rows = drawing.rows();
        let Drawing { asks, moved, .. } = drawing;
        self.moved.rows.extend(moved);
        if blocks::shape(&self.rows) != was {
            self.reshaped();
        }
        asks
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
        Some(row.caret(at))
    }

    fn show_hidden_words(
        &mut self,
        landed: &BTreeSet<BlockId>,
        in_hand: InHand,
    ) -> (bool, Option<(Caret, WidgetCommand)>) {
        let (mut has_shown, mut lands) = (false, None);
        for id in landed {
            let hides = |row: &&Row| !row.takes_text() & !row.block.inline.text.is_empty();
            if self.row(*id).filter(hides).is_none() {
                continue;
            }
            let shown = self.show_below(*id);
            has_shown |= shown.is_some();
            let follows = in_hand.holds(*id);
            let shown = shown.and_then(|shown| self.row(shown));
            if let Some(shown) = shown.filter(|_| follows) {
                lands = Some(shown.caret_at_the_end());
            }
        }
        (has_shown, lands)
    }

    fn show_below(&mut self, id: BlockId) -> Option<BlockId> {
        let words = self.row(id)?.block.inline.clone();
        let mut shown = self.cut_below(id, 0, words)?;
        if let Some(node) = self.sync.acted().nodes().get(&shown.id) {
            let words = blocks::inline_in(&node.text, &node.marks);
            shown = Row::at(shown.id, Block::new(Kind::Paragraph, words));
        }
        self.row_mut(id)?.reseed(Inline::default());
        self.insert_after(id, shown)
    }

    fn act(&mut self, act: BlockEdit) {
        let wants = self.wants();
        self.past.acted(&act);
        self.sync.act(&wants, &[act]);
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

    /// What the page is called where it is named, whatever its title field holds.
    pub(crate) fn called(&self) -> String {
        crate::words::shown_title(&self.title().unwrap_or_default())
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
        let (first, rows) = self.rows_around(id);
        let mut at = Vec::new();
        find(rows, id, &mut at).then(|| {
            at[0] += first;
            at
        })
    }

    /// The rows of the page `block` may be in, and which of them is the first: once the lines are
    /// laid, the one row that has it.
    fn rows_around(&self, block: BlockId) -> (usize, &[Row]) {
        let Some(laid) = self.laid.get() else {
            return (0, &self.rows);
        };
        let row = laid.place(block).map(|place| place.row);
        let around = row.and_then(|row| Some((row, self.rows.get(row..=row)?)));
        around.unwrap_or_default()
    }

    /// The rows `block` is in one of, if it is on the page.
    pub(crate) fn around(&self, block: BlockId) -> &[Row] {
        self.rows_around(block).1
    }

    pub(crate) fn holds(&self, block: BlockId) -> bool {
        page_lines::beside(self.around(block), block).is_some()
    }

    /// The line `block` is drawn on.
    pub(crate) fn line_of(&self, block: BlockId) -> Option<Line> {
        self.laid().line_of(block)
    }

    /// The table with `cell` on one of its lines.
    fn table_holding(&self, cell: BlockId) -> Option<BlockId> {
        Some(self.laid().place(cell)?.cell?.table)
    }

    fn says(&self, block: BlockId) -> Option<Rc<Says>> {
        match self.laid().place(block)?.cell {
            Some(at) => {
                let (cell, words) = self.row(at.table)?.cell_words(at)?;
                Some(cell.says(words))
            }
            None => self.row(block).map(Row::says),
        }
    }

    /// Whether `block`, a row or a table's cell, is on the page and in no folded block.
    fn is_drawn(&self, block: BlockId) -> bool {
        fn drawn_in(rows: &[Row], block: BlockId) -> bool {
            rows.iter().any(|row| {
                let is_it = (row.id == block) | row.holding(block).is_some();
                is_it || (!row.is_folded() && drawn_in(&row.children, block))
            })
        }
        drawn_in(self.rows_around(block).1, block)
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
        self.sync.wrote(id);
        let (now, rows) = self.rows_under(above);
        let row = rows.get_mut(*last)?;
        row.moved = now;
        row.says = OnceCell::new();
        row.links = OnceCell::new();
        Some(row)
    }

    /// `cell` of `table` with its words, and the line it is on, which alone is to be drawn again.
    fn cell_mut(
        &mut self,
        table: BlockId,
        cell: BlockId,
    ) -> Option<(BlockId, &mut Cell, &mut Inline)> {
        let at = self.locate(table)?;
        let (last, above) = at.split_last()?;
        self.moved.rows.insert(table);
        self.sync.wrote(cell);
        let (now, rows) = self.rows_under(above);
        let row = rows.get_mut(*last)?;
        let mut lines = row.lines.iter_mut().zip(&mut row.block.rows);
        lines.find_map(|(line, words)| {
            let mut cells = line.cells.iter_mut().zip(words);
            let (cell, words) = cells.find(|(each, _)| each.id == cell)?;
            line.moved = now;
            cell.says = OnceCell::new();
            Some((line.id, cell, words))
        })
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
        drawn_in(self.rows_around(block).1, block, in_hand)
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
        self.rows_under(above).1
    }

    /// The rows inside the ones `above`, and the count they are written in or placed at.
    fn rows_under(&mut self, above: &[usize]) -> (u64, &mut Vec<Row>) {
        self.count += 1;
        let now = self.count;
        let mut rows = &mut self.rows;
        for index in above {
            let row = &mut rows[*index];
            row.moved = now;
            rows = &mut row.children;
        }
        (now, rows)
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
        self.lists_before_the_change
            .get_or_insert_with(|| numbers::strands(&self.rows));
        self.sync.reshaped();
        self.draws_other_rows();
        self.laid = OnceCell::new();
        self.todos = OnceCell::new();
    }

    pub(crate) fn draws_other_rows(&mut self) {
        self.moved.shape = true;
        self.shape = Rc::default();
    }

    pub(crate) fn shape(&self) -> &Rc<()> {
        &self.shape
    }

    pub(crate) fn take_moved(&mut self) -> Option<Moved> {
        let moved = std::mem::take(&mut self.moved);
        self.lists_before_the_change = None;
        (moved.shape | !moved.rows.is_empty()).then_some(moved)
    }

    /// The rows on the page in their order, but for those in a folded block.
    pub(crate) fn drawn(&self) -> Vec<&Row> {
        fn walk<'a>(rows: &'a [Row], out: &mut Vec<&'a Row>) {
            for row in rows {
                out.push(row);
                if !row.is_folded() {
                    walk(&row.children, out);
                }
            }
        }
        let mut out = Vec::with_capacity(self.rows.len());
        walk(&self.rows, &mut out);
        out
    }

    pub(crate) fn order(&self) -> Vec<u64> {
        self.drawn().iter().map(|row| row.id).collect()
    }

    fn neighbour(&self, id: u64, after: bool) -> Option<u64> {
        let drawn = self.drawn();
        let at = drawn.iter().position(|row| row.id == id)?;
        let is_written_in = |row: &&&Row| row.block.kind.has_field();
        let found = match after {
            true => drawn[at + 1..].iter().find(is_written_in),
            false => drawn[..at].iter().rev().find(is_written_in),
        };
        found.map(|row| row.id)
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
        let Some(row) = self.row_mut(id) else {
            return (false, None);
        };
        let (moved, ask) = row.hand().changed(change);
        if moved {
            self.was_typed(id, change);
        }
        (moved, ask)
    }

    pub(crate) fn cell_changed(
        &mut self,
        table: u64,
        cell: u64,
        change: &TextChange,
    ) -> (bool, Option<WidgetCommand>) {
        let Some((_, held, words)) = self.cell_mut(table, cell) else {
            return (false, None);
        };
        let mut hand = held.hand(words);
        let (moved, ask) = hand.changed(change);
        let one_line = hand.one_line();
        if moved {
            self.was_typed(cell, change);
        }
        (moved, one_line.or(ask))
    }

    fn fresh(&mut self, block: Block) -> Row {
        Row::new(&mut self.next, block)
    }

    fn insert_after(&mut self, id: u64, row: Row) -> Option<u64> {
        self.insert_beside(id, true, row)
    }

    fn insert_beside(&mut self, id: u64, after: bool, mut row: Row) -> Option<u64> {
        let at = self.locate(id)?;
        let (last, above) = at.split_last()?;
        let new = row.id;
        self.reshaped();
        let (now, rows) = self.rows_under(above);
        row.moved = now;
        rows.insert(last + usize::from(after), row);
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

    pub(crate) fn split(
        &mut self,
        id: u64,
        chosen: std::ops::Range<usize>,
    ) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let row = self.row(id)?;
        let kind = row.block.kind.clone();
        let (typing, pending) = (row.typing, row.asked.is_some());
        let inline = row.block.inline.clone();
        let end = chosen.end.min(inline.text.len());
        let start = chosen.start.min(end);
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
        let is_unfolded = matches!(kind, Kind::Toggle { .. }) & !row.is_folded();
        let into_toggle = is_unfolded & (end == inline.text.len());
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
        let tail = inline.slice(end..inline.text.len());
        let opens_a_line_above = (start == 0) & !tail.text.is_empty() & (kind != Kind::Title);
        if opens_a_line_above {
            let above = match kind {
                Kind::Numbered { .. } => kind,
                _ => next,
            };
            let above = self.fresh(Block::new(above, Inline::default()));
            self.insert_beside(id, false, above)?;
            let row = self.row_mut(id)?;
            row.typing = None;
            let ask = row.hand().put(tail, taken(0, end), Some(0));
            return Some((Caret { row: id, at: 0 }, Vec::from_iter(ask)));
        }
        let new = self.fresh(Block::new(next, tail));
        if end < inline.text.len() {
            self.cut(id, end, &new);
        }
        let mut kept = inline.slice(0..start);
        let linked = kind.has_inline() & !pending && kept.link_bare(0..0, typing, None);
        let (caret, goes_there) = new.caret(0);
        let mut commands = vec![goes_there];
        if (start < inline.text.len()) | linked {
            let row = self.row_mut(id)?;
            row.typing = None;
            let cut = taken(start, inline.text.len());
            commands.extend(row.hand().put(kept, cut, Some(start)));
        }
        match into_toggle {
            true => self.row_mut(id)?.children.insert(0, new),
            false => {
                self.insert_after(id, new)?;
            }
        }
        Some((caret, commands))
    }

    /// Moves a list's line one level in, with the deeper lines under it. It goes one level past the
    /// line above it at most.
    pub(crate) fn indent(&mut self, id: u64, at: usize) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.move_level(id, at, |above, indent| {
            above.filter(|above| *above >= indent)?;
            indent.checked_add(1)
        })
    }

    /// Moves a list's line one level out, with the deeper lines under it.
    pub(crate) fn outdent(&mut self, id: u64, at: usize) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.move_level(id, at, |_, indent| indent.checked_sub(1))
    }

    /// `level` answers where the line goes, of how deep the list's line above it stands and how deep
    /// it does.
    fn move_level(
        &mut self,
        id: u64,
        at: usize,
        level: impl Fn(Option<u8>, u8) -> Option<u8>,
    ) -> Option<(Caret, Vec<WidgetCommand>)> {
        let place = self.locate(id)?;
        let (line, around) = place.split_last()?;
        let rows = (around.iter()).fold(&self.rows, |rows, index| &rows[*index].children);
        let above = line.checked_sub(1).map(|above| &rows[above].block.kind);
        let above = above.filter(|kind| kind.is_list()).map(Kind::indent);
        let was = rows[*line].block.kind.indent();
        let now = level(above, was)?;
        let held = &rows[todos::held(rows, *line)];
        let moved = held.iter().map(|row| {
            let deeper = row.block.kind.indent() - was;
            (
                row.id,
                with_indent(&row.block.kind, now.saturating_add(deeper)),
            )
        });
        for (row, kind) in moved.collect::<Vec<_>>() {
            self.turn_into(row, kind);
        }
        Some((Caret { row: id, at }, Vec::new()))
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
            let (caret, goes_there) = previous_row.caret_at_the_end();
            return Some((caret, vec![goes_there]));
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
        let (caret, goes_there) = target.caret(end);
        match into == TITLE {
            true => {
                self.rows.splice(1..1, gone.children);
            }
            false => target.children.extend(gone.children),
        }
        Some((caret, vec![goes_there]))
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
        let mut cells = row.block.rows.iter().flatten();
        let would_lose_its_cells = !kind.is_table() & cells.any(|cell| !cell.text.is_empty());
        if would_lose_its_cells {
            return;
        }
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
        if !kind.is_table() {
            row.block.rows.clear();
            row.lines.clear();
        }
        row.block.kind = kind;
        row.stands_open_for_its_maker();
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
        let mut row = self.fresh(block);
        row.stands_open_for_its_maker();
        self.insert_after(id, row)
    }

    pub(crate) fn remove_row(&mut self, id: u64) -> Option<u64> {
        let landing = self.above(id).or_else(|| self.below(id));
        self.remove(id)?;
        landing.or_else(|| self.rows.first().map(|row| row.id))
    }

    pub(crate) fn stretch(&self, from: u64, to: u64) -> Vec<u64> {
        let order = self.order();
        let at = |id: u64| order.iter().position(|each| *each == id);
        match (at(from), at(to)) {
            (Some(from), Some(to)) => order[from.min(to)..=from.max(to)].to_vec(),
            _ => vec![to],
        }
    }

    pub(crate) fn outermost(&self, ids: &[u64]) -> Vec<u64> {
        fn walk(rows: &[Row], ids: &[u64], out: &mut Vec<u64>) {
            for row in rows {
                match ids.contains(&row.id) {
                    true => out.push(row.id),
                    false => walk(&row.children, ids, out),
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.rows, ids, &mut out);
        out
    }

    pub(crate) fn shift(&mut self, ids: &[u64], down: bool) -> bool {
        let mut order = self.outermost(ids);
        if down {
            order.reverse();
        }
        let mut moved = false;
        for id in order {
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

    pub(crate) fn link_at(&self, at: Place) -> Option<String> {
        let row = self.row(at.row())?;
        let (words, chosen) = match at {
            Place::Block(_) if row.block.kind.has_inline() => (&row.block.inline, row.selection()),
            Place::Block(_) => return None,
            Place::Cell(_, id) => {
                let (cell, words) = row.cell_words(self.laid().place(id)?.cell?)?;
                (words, hand::selection(&cell.field, cell.asked.as_ref()))
            }
        };
        if !chosen.is_empty() {
            return None;
        }
        words.link_over(&chosen).map(|(_, leads)| leads)
    }

    pub(crate) fn words_to_link(
        &self,
        id: u64,
    ) -> Option<(std::ops::Range<usize>, Option<String>)> {
        let row = self.row(id).filter(|row| row.block.kind.has_inline())?;
        let chosen = row.selection();
        match row.block.inline.link_over(&chosen) {
            Some((link, leads)) => Some((link, Some(leads))),
            None => (!chosen.is_empty()).then_some((chosen, None)),
        }
    }

    pub(crate) fn link(&mut self, id: u64, leads: Option<String>) -> bool {
        let Some((words, _)) = self.words_to_link(id) else {
            return false;
        };
        let Some(row) = self.row_mut(id) else {
            return false;
        };
        row.block.inline.link(words, leads);
        row.hand().draw_marks();
        true
    }

    pub(crate) fn toggle(&mut self, id: BlockId) {
        if let Some(is_folded) = self.row(id).map(Row::is_folded) {
            self.unfold(id, is_folded);
        }
    }

    fn unfold(&mut self, id: BlockId, unfolded: bool) -> Option<()> {
        let at = self.locate(id)?;
        let (last, above) = at.split_last()?;
        let (now, rows) = self.rows_under(above);
        let row = rows.get_mut(*last)?;
        row.moved = now;
        row.unfolded = Some(unfolded);
        row.children.iter_mut().for_each(Row::reseed_all);
        self.draws_other_rows();
        Some(())
    }

    pub(crate) fn unfold_to(&mut self, block: BlockId) {
        fn folded_around(rows: &[Row], block: BlockId) -> Option<Vec<BlockId>> {
            rows.iter().find_map(|row| {
                if page_lines::own_line(row, block).is_some() {
                    return Some(Vec::new());
                }
                let mut folded = folded_around(&row.children, block)?;
                folded.extend(row.is_folded().then_some(row.id));
                Some(folded)
            })
        }
        let folded = folded_around(self.rows_around(block).1, block);
        for toggle in folded.unwrap_or_default() {
            self.unfold(toggle, true);
        }
    }

    pub(crate) fn unfolded(&self) -> Unfolded {
        fn of(rows: &[Row], unfolded: &mut Unfolded) {
            for row in rows {
                unfolded.extend(row.unfolded.map(|is_so| (row.id, is_so)));
                of(&row.children, unfolded);
            }
        }
        let mut unfolded = Unfolded::new();
        of(&self.rows, &mut unfolded);
        unfolded
    }

    pub(crate) fn stands_unfolded(&mut self, as_left: &Unfolded) {
        for (block, is_so) in as_left {
            self.unfold(*block, *is_so);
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
        let nodes: Vec<_> = (self.outermost(ids).into_iter())
            .filter_map(|id| self.row(id))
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
            let (caret, goes_there) = row.caret(at);
            return Some((caret, vec![goes_there]));
        }
        let tail = inline.slice(end..inline.text.len());
        let mut head = inline.slice(0..start);
        let mut blocks = pasted.into_iter();
        let mut first = blocks.next()?;
        let takes_its_place = inline.text.is_empty();
        let goes_on = first.kind.has_inline()
            & (head.text.is_empty() | (first.kind == Kind::Paragraph))
            & (takes_its_place | first.children.is_empty());
        let mut rest: Vec<Block> = Vec::new();
        let turns = goes_on & takes_its_place;
        let (kind, checked) = (first.kind.clone(), first.checked);
        let mut inside: Vec<Block> = Vec::new();
        match goes_on {
            true => {
                head.append(&first.inline);
                inside.append(&mut first.children);
            }
            false => rest.push(first),
        }
        rest.extend(blocks);
        let ends_past_its_words = |last: &Block| !last.kind.has_words() | !last.children.is_empty();
        let tail_goes_below = rest.last().is_some_and(ends_past_its_words);
        if tail_goes_below & !tail.text.is_empty() {
            rest.push(Block::new(Kind::Paragraph, Inline::default()));
        }
        let rest: Vec<Row> = rest.into_iter().map(|block| self.fresh(block)).collect();
        let inside: Vec<Row> = inside.into_iter().map(|block| self.fresh(block)).collect();
        if let Some(last) = rest.last().filter(|_| !tail.text.is_empty()) {
            self.cut(id, end, last);
        }
        let row = self.row_mut(id)?;
        if turns {
            row.block.kind = kind;
            row.block.checked = checked;
        }
        row.children.splice(0..0, inside);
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
        let (caret, goes_there) = landing.caret(at);
        Some((caret, vec![goes_there]))
    }

    pub(crate) fn shortcut(
        &mut self,
        id: u64,
        change: &TextChange,
    ) -> Option<(Caret, Vec<WidgetCommand>)> {
        let is_replayed = change.by == Some(ChangedBy::History);
        let typed_space = !is_replayed & (inserted(change) == Some(" "));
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
            let (caret, goes_there) = next.caret(0);
            self.insert_after(id, next)?;
            return Some((caret, vec![goes_there]));
        }
        let ask = row.hand().put(after, taken(0, caret_at), Some(0));
        Some((Caret { row: id, at: 0 }, Vec::from_iter(ask)))
    }
}

/// The blocks whose fields were asked for words and have not answered.
fn answering(rows: &[Row]) -> Vec<BlockId> {
    let mut found = Vec::new();
    for row in rows {
        found.extend(row.is_answering().then_some(row.id));
        let cells = row.lines.iter().flat_map(|line| &line.cells);
        found.extend(cells.filter(|cell| cell.is_answering()).map(|cell| cell.id));
        found.extend(answering(&row.children));
    }
    found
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
            pieces: Pieces::default(),
            moved: Moved::default(),
            count: 0,
            reading: Rc::default(),
            shape: Rc::default(),
            laid: std::cell::OnceCell::new(),
            todos: std::cell::OnceCell::new(),
            lists_before_the_change: None,
            stood_before: BTreeMap::new(),
            past: past::Past::default(),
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
            by: None,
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

    #[test]
    fn a_link_typed_letter_by_letter_is_linked_whole_once_its_word_ends() {
        for (words, leads) in [
            ("hong@mail.co.kr", "mailto:hong@mail.co.kr"),
            ("https://www.x.co.nz/a.b", "https://www.x.co.nz/a.b"),
        ] {
            let mut doc = heard("");
            let field = doc.rows[1].field.clone();
            let said = format!("{words}, ");
            for at in 0..said.len() {
                assert!(doc.rows[1].block.inline.marks.is_empty(), "{at} of {said}");
                let letter = typed(&field, at as u32, 0, &said[..=at], 1);
                field.apply(&letter);
                doc.changed(5, &letter);
            }
            let marked: Vec<(u32, u32, Mark)> = (doc.rows[1].block.inline.marks.iter())
                .map(|mark| (mark.range.start, mark.range.end, mark.mark.clone()))
                .collect();
            let whole = (0, words.len() as u32, Mark::Link(leads.into()));
            assert_eq!(marked, [whole]);
        }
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
                    doc.split(5, 17..17).expect("a split");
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
        let (caret, _) = page.split(first, 3..3).expect("a split");
        assert_eq!(
            kinds(&page),
            [Kind::Bullet { indent: 0 }, Kind::Bullet { indent: 0 }]
        );
        assert_eq!(page.row(caret.row).unwrap().block.inline.text, " two");
        assert_eq!(page.markdown(), "- one\n-  two\n");
        let (_, _) = page.split(caret.row, 0..0).expect("a split");
        let empty = page.rows[1].id;
        page.split(empty, 0..0)
            .expect("an empty item leaves the list");
        assert_eq!(page.rows[1].block.kind, Kind::Paragraph);
    }

    #[test]
    fn enter_before_a_ticked_to_do_leaves_it_ticked_under_an_empty_one() {
        let mut page = doc("- [x] milk\n");
        let milk = page.rows[0].id;
        let (caret, _) = page.split(milk, 0..0).expect("a line above");
        let ticks: Vec<_> = (page.rows.iter())
            .map(|row| (row.block.inline.text.as_str(), row.block.checked))
            .collect();
        assert_eq!(ticks, [("", false), ("milk", true)]);
        assert_eq!((caret.row, caret.at), (milk, 0));
    }

    #[test]
    fn words_a_divider_is_made_before_go_below_it_with_the_caret_before_them() {
        let mut page = doc("--- two\n");
        let id = page.rows[0].id;
        let field = page.rows[0].field.clone();
        let space = TextChange {
            cursor: TextRange::caret(4),
            ..typed(&field, 3, 0, "--- two", 1)
        };
        field.apply(&space);
        let landed = page.shortcut(id, &space).expect("a divider");
        assert_eq!(page.rows[1].block.inline.text, "two", "{:?}", kinds(&page));
        let (caret, goes_there) = page.rows[1].caret(0);
        assert_eq!(landed, (caret, vec![goes_there]));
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
    fn a_stretch_dragged_upward_lists_and_copies_its_blocks_in_page_order() {
        let page = doc("one\n\ntwo\n\nthree\n");
        let ids: Vec<u64> = page.rows.iter().map(|row| row.id).collect();
        assert_eq!(page.stretch(ids[2], ids[0]), ids);
        assert_eq!(page.stretch(ids[0], ids[2]), ids);
        assert_eq!(
            page.copy(&page.stretch(ids[2], ids[0])),
            "one\n\ntwo\n\nthree"
        );
    }

    #[test]
    fn a_stretch_takes_the_blocks_with_no_words_that_stand_in_it_or_end_it() {
        let page = doc("one\n\n---\n\ntwo\n");
        let ids: Vec<u64> = page.rows.iter().map(|row| row.id).collect();
        assert_eq!(page.rows[1].block.kind, Kind::Divider);
        assert_eq!(page.stretch(ids[0], ids[2]), ids);
        assert_eq!(page.stretch(ids[0], ids[1]), ids[..2]);
        assert_eq!(page.stretch(ids[2], ids[1]), ids[1..]);
    }

    #[test]
    fn what_stands_under_a_chosen_block_goes_where_it_goes() {
        let mut page = doc(concat!(
            "one\n\n<details open>\n<summary>box</summary>\n\n",
            "two\n\n| When |\n| --- |\n| Tuesday |\n\n</details>\n\nthree\n"
        ));
        let order = page.order();
        let [one, toggle, two, table, three] = order[..] else {
            panic!("five blocks: {order:?}");
        };
        assert_eq!(page.outermost(&page.stretch(table, one)), [one, toggle]);
        assert_eq!(page.outermost(&[table, two]), [two, table]);
        assert_eq!(format!("{}\n", page.copy(&order)), page.markdown());
        assert!(page.shift(&[toggle, two], true));
        assert_eq!(page.order(), [one, three, toggle, two, table]);
    }

    #[test]
    fn a_copied_stretch_is_pasted_with_its_divider_and_its_table() {
        let from = doc("one\n\n---\n\n| When |\n| --- |\n| Tuesday |\n\ntwo\n");
        let copied = from.copy(&from.order());
        let mut into = doc("start\n");
        let start = into.rows[0].id;
        into.paste(start, 0..5, &copied, &Names::new())
            .expect("pasted");
        assert_eq!(kinds(&into), kinds(&from));
        assert_eq!(into.markdown(), from.markdown());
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
            by: None,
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

    #[test]
    fn a_pasted_toggle_keeps_what_is_inside_it_wherever_the_caret_is() {
        let toggle = "<details>\n<summary>Plan</summary>\n\nfirst\n\nsecond\n\n</details>\n";
        let inside = |row: &Row| -> Vec<String> {
            let words = row.children.iter().map(|row| &row.block.inline.text);
            words.cloned().collect()
        };
        let pasted_at = |words: &str, at: usize| {
            let mut page = doc("start\n");
            let id = page.rows[0].id;
            let row = page.row_mut(id).expect("the first line");
            row.reseed(Inline::plain(words.to_owned()));
            page.paste(id, at..at, toggle, &Names::new())
                .expect("pasted");
            page
        };
        let empty = pasted_at("", 0);
        assert_eq!(empty.rows[0].block.inline.text, "Plan");
        assert_eq!(inside(&empty.rows[0]), ["first", "second"]);
        for at in [0, 5] {
            let page = pasted_at("start", at);
            assert_eq!(page.rows[1].block.inline.text, "Plan", "at {at}");
            assert_eq!(inside(&page.rows[1]), ["first", "second"], "at {at}");
        }
    }

    /// A title over so many lines, each with its number for words.
    fn long(lines: u64) -> Doc {
        let line = |line: u64| pages::PageBlock {
            id: 1_000 + line,
            parent: None,
            pos: vec![(line / 250) as u8 + 2, (line % 250) as u8 + 1],
            kind: pages::Kind::Paragraph,
            text: format!("line {line}"),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 1,
        };
        let title = pages::PageBlock {
            id: pages::TITLE,
            pos: vec![1],
            kind: pages::Kind::Title,
            ..line(0)
        };
        let blocks = std::iter::once(title).chain((0..lines).map(line));
        Doc::of(page(), Sync::of(1, 0, Tree::of(blocks.collect())), 100)
    }

    fn adds_a_letter(page: &mut Doc, id: BlockId) {
        let row = page.row(id).expect("a line of the page");
        let (field, words) = (row.field.clone(), row.field.text());
        let typing = typed(&field, words.len() as u32, 0, &format!("{words}!"), 1);
        field.apply(&typing);
        assert!(page.changed(id, &typing).0);
    }

    fn looked_through(page: &Doc) -> usize {
        let (Wants::Page(blocks) | Wants::Words(blocks)) = page.wants();
        blocks.len()
    }

    #[test]
    fn what_was_typed_is_looked_for_where_it_was_typed_and_not_all_over_the_page() {
        let [short, long] = [100, 3_000].map(|lines| {
            let mut page = long(lines);
            adds_a_letter(&mut page, 1_040);
            let of_a_letter = looked_through(&page);
            assert!(page.send(7).is_some());
            page.split(1_050, 4..4).expect("a split");
            page.look();
            adds_a_letter(&mut page, 1_060);
            (of_a_letter, looked_through(&page))
        });
        assert_eq!(short, long, "blocks looked through");
        let (of_a_letter, after_a_new_line) = short;
        assert_eq!(of_a_letter, 1);
        assert!(after_a_new_line <= 3, "{after_a_new_line} of the page");
    }

    #[test]
    fn a_page_that_hears_words_shares_every_other_block_with_the_page_before() {
        let mut page = long(100);
        let was = Rc::clone(&page.sync.heard);
        let mut theirs = landed(1, 2, 9, vec![put(0, "A ")]);
        theirs.changes = vec![Change::Text {
            block: 1_040,
            rev: 2,
            edits: vec![put(0, "A ")],
        }];
        page.hear(&theirs, Some(1), InHand::default())
            .expect("it follows");
        let now = page.sync.heard.nodes().iter();
        let anew = now.filter(|(id, node)| !Rc::ptr_eq(node, &was.nodes()[*id]));
        let anew: Vec<BlockId> = anew.map(|(id, _)| *id).collect();
        assert_eq!(anew, [1_040]);
    }
}
