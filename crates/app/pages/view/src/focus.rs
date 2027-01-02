//! The block in hand on the open page, which its menus act on, and whether the keyboard is in its
//! words. Every move of the keyboard this view makes or is told of goes through here, so whatever
//! asks where this person writes reads the one answer.
use pages_contract::BlockId;
use view::prelude::*;

use crate::Pages;
use crate::block::Shape;
use crate::blocks::InHand;
use crate::find::Place;

/// A block's words that hold the caret: the row they are drawn in, and the block they are of,
/// which in a table is the caret's line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Words {
    pub(crate) row: BlockId,
    pub(crate) block: BlockId,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Focus {
    row: Option<BlockId>,
    words: Option<BlockId>,
    cell: Option<BlockId>,
    pressed_off: bool,
    has_keys: bool,
    wrote_in: Option<Place>,
}

impl Focus {
    pub(crate) fn on(row: Option<BlockId>) -> Self {
        Self {
            row,
            ..Self::default()
        }
    }

    pub(crate) fn row(self) -> Option<BlockId> {
        self.row
    }

    pub(crate) fn caret(self) -> Option<Words> {
        let (row, block) = self.row.zip(self.words)?;
        (!self.pressed_off).then_some(Words { row, block })
    }

    /// Whether the person is at the words of `row` now: the keys are in them or in what floats by
    /// them, and nothing else drawn there, such as its comments, took them.
    pub(crate) fn is_at_the_words_of(self, row: BlockId) -> bool {
        self.has_keys & self.words.is_some() & (self.row == Some(row))
    }

    fn place(self) -> Option<Place> {
        Some(self.cell().unwrap_or(Place::Block(self.row?)))
    }

    pub(crate) fn at_words(self) -> Option<Place> {
        self.place().filter(|at| self.is_at_the_words_of(at.row()))
    }

    pub(crate) fn cell(self) -> Option<Place> {
        let (table, cell) = self.row.zip(self.cell)?;
        Some(Place::Cell(table, cell))
    }

    pub(crate) fn in_hand(self, host_takes_in: bool) -> InHand {
        InHand {
            row: self.row,
            words: self.words,
            sent_to: None,
            host_takes_in,
        }
    }

    pub(crate) fn types_in(&mut self, place: Place, block: BlockId) {
        let cell = match place {
            Place::Cell(_, cell) => Some(cell),
            Place::Block(_) => None,
        };
        *self = Self {
            row: Some(place.row()),
            words: Some(block),
            cell,
            pressed_off: false,
            has_keys: true,
            wrote_in: None,
        };
    }

    pub(crate) fn lets_go(&mut self) {
        *self = Self {
            has_keys: self.has_keys,
            ..Self::on(self.row)
        };
    }

    pub(crate) fn press_begins(&mut self) {
        let words = self.caret().map(|words| Place::Block(words.row));
        self.wrote_in = self.cell().filter(|_| words.is_some()).or(words);
    }

    fn pressed(&mut self, on: Option<BlockId>) {
        self.pressed_off = on.is_none() || on != self.row;
        self.cell = self.cell.filter(|_| on.is_none() | (on == self.row));
    }
}

impl Pages {
    pub(crate) fn press_lands(&mut self, on: Option<BlockId>, cx: &mut Context<Self>) {
        let was = self.open_page.focus;
        self.open_page.focus.pressed(on);
        if self.open_page.focus != was {
            cx.notify();
        }
    }

    /// Whether the page's words stand in fields: a card draws none, nor does the page of someone who
    /// only reads.
    fn has_fields(&self) -> bool {
        !self.in_a_card & !self.only_shows()
    }

    /// What was asked of the page's fields and of the keyboard goes to them once the page is drawn, so
    /// not before the host has said what frames it, and to none where the page has no field.
    pub(crate) fn settle_fields(&mut self, window: &mut Window) {
        if !self.framing_heard {
            return;
        }
        let has_fields = self.has_fields();
        let asks = std::mem::take(&mut self.open_page.pending);
        let in_hand = self.open_page.focus.row();
        if let Some(doc) = &mut self.doc {
            for (block, command) in asks {
                match has_fields && doc.draws_a_field_of(block, in_hand) {
                    true => window.dispatch(command),
                    false => doc.answers_no_more(block),
                }
            }
        }
        let goes_to = self.open_page.pending_focus.take();
        if let Some(place) = goes_to.filter(|_| has_fields) {
            self.focus_words(place, window);
        }
    }

    pub(crate) fn focus_row(&mut self, row: BlockId, window: &mut Window) {
        self.focus_words(Place::Block(row), window);
    }

    /// The keys came to the words of `row`, or left them. A caret that stands where it stood moves
    /// nothing their field tells of.
    pub(crate) fn came_to_words(&mut self, row: BlockId, within: bool, cx: &mut Context<Self>) {
        let open = &mut self.open_page;
        let was_there = open.focus.caret() == Some(Words { row, block: row });
        let is_choosing = open.pointer.across();
        if within & !was_there & !is_choosing {
            open.focus.types_in(Place::Block(row), row);
            open.selected.clear();
            cx.notify();
        }
    }

    pub(crate) fn keys_came_to(&mut self, at: Place, within: bool, cx: &mut Context<Self>) {
        let focus = &mut self.open_page.focus;
        if (focus.place() == Some(at)) & (focus.has_keys != within) {
            focus.has_keys = within;
            cx.notify();
        }
    }

    /// The page brings the reader to words they were not in. What they last chose there is chosen
    /// no more: they do not see it as they come, and the first letter typed would take it away.
    pub(crate) fn brings_to_words(&mut self, place: Place, window: &mut Window) {
        let rests = (self.doc.as_ref()).and_then(|doc| doc.chooses_no_more(place));
        if let Some(rests) = rests {
            window.dispatch(rests);
        }
        self.focus_words(place, window);
    }

    pub(crate) fn focus_words(&mut self, place: Place, window: &mut Window) {
        let block = self.line_block(place);
        let line = (self.doc.as_ref()).and_then(|doc| doc.line_of(block));
        if let Some(line) = line {
            self.open_page.listed.aim(line);
        }
        self.shows_the_cell(place);
        self.gives_the_keys(place, window);
    }

    /// A control on the page pressed by hand takes the keyboard as it is pressed: whoever was
    /// writing as that press began goes on there, the page staying where it is. One who came to the
    /// control by keys, or wrote nowhere, stays on it.
    pub(crate) fn goes_on_writing(&mut self, event: &ClickEvent, window: &mut Window) {
        let by_hand = !matches!(event, ClickEvent::Keyboard(_));
        let wrote_in = self.open_page.focus.wrote_in.filter(|_| by_hand);
        let still_drawn = wrote_in.filter(|place| {
            let doc = self.doc.as_ref();
            doc.is_some_and(|doc| doc.draws_a_field_of(place.words(), Some(place.row())))
        });
        if let Some(place) = still_drawn {
            self.gives_the_keys(place, window);
        }
    }

    fn gives_the_keys(&mut self, place: Place, window: &mut Window) {
        if self.only_shows() {
            return self.focus_off("pages-paper", window);
        }
        let (row, block) = (place.row(), self.line_block(place));
        let doc = self.doc.as_ref();
        let has_field = (doc.and_then(|doc| doc.row(row))).is_some_and(|held| match place {
            Place::Block(_) => held.block.kind.has_field(),
            Place::Cell(..) => held.block.kind.is_table(),
        });
        let is_drawn = doc.is_some_and(|doc| doc.draws_a_field_of(place.words(), Some(row)));
        match has_field & is_drawn {
            true => {
                self.open_page.focus.types_in(place, block);
                self.open_page.selected.clear();
            }
            false => self.open_page.focus = Focus::on(Some(row)),
        }
        if is_drawn {
            window.focus(ElementId::Name(place.field().into()));
        }
    }

    /// The keyboard goes on to `row`, where the words it was in went, as the page is next drawn: a
    /// keyboard still on its way to the row before goes there instead.
    pub(crate) fn focus_follows(&mut self, row: BlockId) {
        let open = &mut self.open_page;
        let sent = open
            .pending_focus
            .filter(|sent| open.focus.row == Some(sent.row()));
        let types = open.focus.caret().is_some() | sent.is_some();
        open.focus = Focus::on(Some(row));
        if types {
            open.pending_focus = Some(Place::Block(row));
        }
    }

    pub(crate) fn focus_off(&mut self, id: impl Into<ElementId>, window: &mut Window) {
        self.open_page.focus.lets_go();
        window.focus(id);
    }
}
