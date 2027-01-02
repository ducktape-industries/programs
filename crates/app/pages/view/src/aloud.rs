//! What Pages tells a screen reader by itself, wherever on it the person is: what was refused or
//! lost, that a page is asked to be deleted, that one was deleted or brought back, where the blocks
//! moved by keys now stand, and a comment someone else just made.
use view::accounts::Principal;
use view::design::{self, Said};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Pages, words};

#[derive(Default)]
pub(crate) struct Aloud {
    note: design::Told,
    unsaved: design::Told,
    asks: design::Told,
    became: design::Told,
    moved: design::Told,
    comment: design::Told,
}

impl Pages {
    pub(crate) fn aloud(&self, cx: &App) -> [Stateful<Div>; 6] {
        let note = self.said_last().map(Said::alert);
        let unsaved = self.doc.as_ref().and_then(|doc| doc.saving.why_not());
        let unsaved = unsaved.map(|why| Said::alert(why.to_owned()));
        let asks = (self.open_page.asks_to_remove).then(|| Said::polite(words::DELETE_ASK));
        let became = (self.removed.told.as_ref()).map(|told| Said::polite(told.said()));
        let moved = self.open_page.selected.moved();
        let moved = moved.map(|moved| Said::polite(moved.to_owned()));
        let told = &self.aloud;
        [
            told.note.tells("pages-note-told", note, cx),
            told.unsaved.tells("pages-unsaved-told", unsaved, cx),
            told.asks.tells("pages-asks-told", asks, cx),
            told.became.tells("pages-became-told", became, cx),
            told.moved.tells("pages-moved-told", moved, cx),
            (told.comment).tells("pages-comment-told", self.newest_comment(), cx),
        ]
    }

    fn newest_comment(&self) -> Option<Said> {
        let (block, said) = self.open_page.fresh.newest_said()?;
        let (author, opening) = said.opening.as_ref()?;
        let is_read_there = self.open_page.talk.open == Some(block);
        let is_mine = self.me.map(Principal::Account).as_ref() == Some(author);
        let names = self.accounts.names();
        let is_unread = names.member(author).is_empty();
        let is_name_to_come = is_unread & self.accounts.refused().is_none();
        if is_read_there | is_mine | is_name_to_come {
            return None;
        }
        let name = names.spoken(author);
        let words = words::said_on(&name, &self.block_called(block), opening);
        Some(Said::polite(words).numbered(said.seq))
    }
}
