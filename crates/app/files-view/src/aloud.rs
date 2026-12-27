//! What Files tells a screen reader by itself, wherever on it the person is: what a write did, what
//! was opened beside the list, how a sealed folder stands and what a search found.
use view::design::{self, Said};
use view::prelude::*;
use view::{Div, Stateful};

use crate::state::{Note, Route, name_of};
use crate::{Files, words};

#[derive(Default)]
pub(crate) struct Aloud {
    note: design::Told,
    opened: design::Told,
    seal: design::Told,
    found: design::Told,
}

impl Files {
    pub(crate) fn aloud(&self, cx: &App) -> [Stateful<Div>; 4] {
        let refused = self
            .note
            .as_ref()
            .filter(|note| matches!(note, Note::Refused(_)));
        let note = refused.map(|note| Said::alert(words::note(note)));
        let opened = match self.page() {
            Route::File(path) => self.file_at(path).map(|_| words::opened(name_of(path))),
            Route::Snapshot(id) => self.snapshot_at(*id).and_then(|snapshot| {
                let row = snapshot.row.as_ref()?;
                Some(words::opened(words::message_or_none(&row.message)))
            }),
            Route::Places
            | Route::Folder(_)
            | Route::Linked(_)
            | Route::History
            | Route::Found(_) => None,
        };
        let seal = crate::sealing::stands_said(self, &self.page().path()).map(Said::polite);
        let found = self
            .found_said()
            .or_else(|| crate::searching::found_said(self));
        let found = found.map(Said::polite);
        let told = &self.aloud;
        [
            told.note.tells("files-note-told", note, cx),
            (told.opened).tells("files-opened-told", opened.map(Said::polite), cx),
            told.seal.tells("files-seal-told", seal, cx),
            told.found.tells("files-found-told", found, cx),
        ]
    }
}
