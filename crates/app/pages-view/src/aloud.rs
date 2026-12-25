//! What Pages tells a screen reader by itself, wherever on it the person is: what was refused or
//! lost, that a page is asked to be deleted, where the blocks moved by keys now stand, and a comment
//! someone else just made.
use view::accounts::Principal;
use view::design::{self, Said};
use view::prelude::*;
use view::{Div, Stateful};

use crate::unsent::Saving;
use crate::{Pages, words};

#[derive(Default)]
pub(crate) struct Aloud {
    note: design::Told,
    unsaved: design::Told,
    asks: design::Told,
    moved: design::Told,
    comment: design::Told,
}

impl Pages {
    pub(crate) fn aloud(&self, cx: &App) -> [Stateful<Div>; 5] {
        let note = self.note.clone().map(Said::alert);
        let unsaved = match self.doc.as_ref().map(|doc| &doc.saving) {
            Some(Saving::Refused(why)) => Some(Said::alert(why.clone())),
            _ => None,
        };
        let asks = (self.open_page.asks_to_remove).then(|| Said::polite(words::DELETE_ASK));
        let moved = self.open_page.selected.moved();
        let moved = moved.map(|moved| Said::polite(moved.to_owned()));
        let told = &self.aloud;
        [
            told.note.tells("pages-note-told", note, cx),
            told.unsaved.tells("pages-unsaved-told", unsaved, cx),
            told.asks.tells("pages-asks-told", asks, cx),
            told.moved.tells("pages-moved-told", moved, cx),
            (told.comment).tells("pages-comment-told", self.newest_comment(), cx),
        ]
    }

    fn newest_comment(&self) -> Option<Said> {
        let (block, said) = self.open_page.fresh.newest_said()?;
        let (author, opening) = said.opening.as_ref()?;
        let is_read_there = self.open_page.talk.open == Some(block);
        let is_mine = self.me.map(Principal::Account).as_ref() == Some(author);
        if is_read_there | is_mine {
            return None;
        }
        let name = self.accounts.names().member(author);
        let words = words::said_on(&name, &self.block_called(block), opening);
        Some(Said::polite(words).numbered(said.seq))
    }
}
