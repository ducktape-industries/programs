//! The block in hand on the open page, which its menus act on, and whether the keyboard is in its
//! words. Every move of the keyboard this view makes or is told of goes through here, so whatever
//! asks where this person writes reads the one answer.
use pages_contract::BlockId;
use view::prelude::*;

use crate::Pages;
use crate::block::Shape;
use crate::blocks::InHand;
use crate::find::Place;
use crate::page_lines::line_of;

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
    pressed_off: bool,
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

    pub(crate) fn in_hand(self, host_takes_in: bool) -> InHand {
        InHand {
            row: self.row,
            words: self.words,
            host_takes_in,
        }
    }

    pub(crate) fn types_in(&mut self, row: BlockId, block: BlockId) {
        *self = Self {
            row: Some(row),
            words: Some(block),
            pressed_off: false,
        };
    }

    pub(crate) fn lets_go(&mut self) {
        *self = Self::on(self.row);
    }

    fn pressed(&mut self, on: Option<BlockId>) {
        self.pressed_off = on.is_none() || on != self.row;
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

    pub(crate) fn focus_row(&mut self, row: BlockId, window: &mut Window) {
        self.focus_words(Place::Block(row), window);
    }

    pub(crate) fn focus_words(&mut self, place: Place, window: &mut Window) {
        let (row, block) = (place.row(), self.line_block(place));
        let line = (self.doc.as_ref()).and_then(|doc| line_of(&doc.rows, block));
        if let Some(line) = line {
            self.open_page.listed.aim(line);
        }
        let held = self.doc.as_ref().and_then(|doc| doc.row(row));
        let has_field = held.is_some_and(|held| match place {
            Place::Block(_) => held.block.kind.has_field(),
            Place::Cell(..) => held.block.kind.is_table(),
        });
        match has_field {
            true => self.open_page.focus.types_in(row, block),
            false => self.open_page.focus = Focus::on(Some(row)),
        }
        window.focus(ElementId::Name(place.field().into()));
    }

    pub(crate) fn focus_off(&mut self, id: impl Into<ElementId>, window: &mut Window) {
        self.open_page.focus.lets_go();
        window.focus(id);
    }
}
