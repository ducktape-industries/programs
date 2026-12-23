//! The loaders: what the page on top of the stack shows, read with
//! `cx.load`, which keeps what is on screen while it reads again and draws
//! only what changed; and who reads, where files keeps their home.
use view::prelude::*;

use files_contract::BlobId;

use crate::state::{Folder, Opened, Route, parent_of};
use crate::{Files, queries};

const SETTLED: &str = "screens-settled";

impl Files {
    pub(crate) fn read_page(&mut self, cx: &mut Context<Self>) {
        self.read(false, cx);
    }

    pub(crate) fn read_all(&mut self, cx: &mut Context<Self>) {
        self.read(true, cx);
    }

    fn read(&mut self, all: bool, cx: &mut Context<Self>) {
        let page = self.page().clone();
        match page {
            Route::Places | Route::History | Route::Snapshot(_) => {
                self.folder.rest();
                self.file.rest();
                self.read_history(cx);
            }
            Route::Folder(_) => {
                self.history.rest();
                self.names.rest();
                self.file.rest();
            }
            Route::File(_) => {
                self.history.rest();
                self.names.rest();
            }
        }
        if matches!(*self.roots, Loadable::Idle | Loadable::Failed(_)) {
            self.read_roots(cx);
        }
        match page {
            Route::Places | Route::History => {}
            Route::Folder(path) => self.read_folder(path, !all, cx),
            Route::File(path) => {
                let clear = self.clear_to(&path);
                let folder = parent_of(&path);
                if all || self.folder_at(folder).is_none() {
                    self.read_folder(folder.to_owned(), !all, cx);
                }
                self.read_file(path, clear, !all, cx);
            }
            Route::Snapshot(id) => self.read_snapshot(id, cx),
        }
    }

    fn read_roots(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.roots,
            |_, reading| queries::roots(reading.host()),
            Self::read_roots,
        );
    }

    fn read_folder(&mut self, path: String, moved: bool, cx: &mut Context<Self>) {
        let clear = self.clear_to(&path);
        let another = match self.folder.ready() {
            Some(shown) => shown.path != path,
            None => moved,
        };
        if another {
            *self.folder = Loadable::Idle;
        }
        cx.reread_showing(
            self,
            |view| &mut view.folder,
            |view| {
                let slot = &view.folder;
                let drawn = slot.ready().map(Folder::drawn);
                let refused = (slot.failed().cloned(), slot.refused().cloned());
                (slot.is_idle(), drawn, refused)
            },
            |view, reading| {
                let (reader, device) = (view.reader.account, view.device());
                queries::folder(reading.host(), path, clear, reader, device)
            },
            Self::reread_folder,
        );
    }

    fn reread_folder(&mut self, cx: &mut Context<Self>) {
        match self.page().clone() {
            Route::Folder(path) => self.read_folder(path, false, cx),
            Route::File(path) => self.read_folder(parent_of(&path).to_owned(), false, cx),
            Route::Places | Route::History | Route::Snapshot(_) => {}
        }
    }

    fn read_file(&mut self, path: String, clear: String, moved: bool, cx: &mut Context<Self>) {
        let shown = self.file_at(&path);
        let kept = shown.and_then(Opened::kept_drawn);
        let another = match self.file.ready() {
            Some(shown) => shown.path != path,
            None => moved,
        };
        if another {
            *self.file = Loadable::Idle;
        }
        cx.reread(
            self,
            |view| &mut view.file,
            move |view, reading| {
                let device = view.device();
                queries::file(
                    reading.host(),
                    (path, clear),
                    view.reader.account,
                    kept,
                    device,
                    view.shows,
                )
            },
            Self::reread_file,
        );
    }

    pub(crate) fn reread_file(&mut self, cx: &mut Context<Self>) {
        if let Route::File(path) = self.page().clone() {
            let clear = self.clear_to(&path);
            self.read_file(path, clear, false, cx);
        }
    }

    fn read_history(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.history,
            |_, reading| queries::history(reading.host()),
            Self::read_history,
        );
        if self.names.rests() {
            self.read_names(cx);
        }
    }

    fn read_snapshot(&mut self, id: BlobId, cx: &mut Context<Self>) {
        if self.snapshot_at(id).is_some() {
            return;
        }
        self.snapshot = Loadable::Idle;
        let read = queries::snapshot(cx.host(), id);
        cx.load(self, read, |view| &mut view.snapshot);
        if self.names.rests() {
            self.read_names(cx);
        }
    }

    pub(crate) fn read_names(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.names,
            |_, reading| queries::names(reading.host()),
            Self::read_names,
        );
    }

    pub(crate) fn read_reader(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.reader.folder,
            move |_, reading| queries::home(reading.host(), account),
            Self::read_reader,
        );
    }

    fn read_card(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.card,
            move |_, reading| queries::card(reading.host(), account),
            Self::read_card,
        );
    }

    pub(crate) fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let signer = crate::sealed::crypt::unhex(&session.signer).filter(|key| !key.is_empty());
        if session.account == self.reader.account
            && session.chain_id == self.chain
            && self.sealing.signer == signer
        {
            return;
        }
        self.share(files_sealed::settings::Seat::of(&session), cx);
        self.chain = session.chain_id;
        self.sealing = Default::default();
        self.sealing.signer = signer;
        self.searching = Default::default();
        *self.folder = Loadable::Idle;
        *self.file = Loadable::Idle;
        self.reader.account = session.account;
        let kept = (self.reader.account).map(|account| format!("reader/{account}/{SETTLED}"));
        self.fences.screens().keep_at(kept, cx);
        *self.reader.folder = Loadable::Idle;
        *self.card = Loadable::Idle;
        self.show_sheet(None, cx);
        self.note = None;
        self.read_reader(cx);
        self.read_card(cx);
        self.read_page(cx);
        cx.notify();
    }
}
