//! The loaders: what the page on top of the stack shows, read with
//! `cx.load`, which keeps what is on screen while it reads again and draws
//! only what changed; and who reads, where files keeps their home.
use view::accounts::Accounts;
use view::prelude::*;
use view::{Paged, Reading};

use files_contract::BlobId;

use crate::state::{FOLDER_PAGE, Folder, Opened, Route, parent_of};
use crate::{Files, queries};

const SETTLED: &str = "screens-settled";

impl Files {
    pub(crate) fn read_page(&mut self, cx: &mut Context<Self>) {
        self.read(false, cx);
    }

    pub(crate) fn read_all(&mut self, cx: &mut Context<Self>) {
        self.read(true, cx);
    }

    fn rest_history(&mut self) {
        if let Some(history) = &mut self.history {
            history.rest();
        }
    }

    fn read(&mut self, all: bool, cx: &mut Context<Self>) {
        self.accounts.ask_again();
        let page = self.page().clone();
        match page {
            Route::Places | Route::History | Route::Snapshot(_) => {
                self.folder.rest();
                self.file.rest();
                self.read_history(cx);
            }
            Route::Folder(_) => {
                self.rest_history();
                self.file.rest();
            }
            Route::File(_) => {
                self.rest_history();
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
        if self.listed.0 != path {
            self.listed = (path.clone(), 1);
        }
        let pages = self.listed.1;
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
                queries::folder(reading.host(), path, clear, reader, device, pages)
            },
            Self::reread_folder,
        );
    }

    pub(crate) fn more_entries(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.ready() else {
            return;
        };
        let (goes_on, awaits) = (folder.goes_on, self.awaits_rows(folder));
        self.listed.1 += usize::from(!awaits);
        if goes_on {
            self.reread_folder(cx);
        }
        cx.notify();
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
        if let Some(history) = &mut self.history {
            return history.reread(cx);
        }
        let read = |reading: &Reading, after| queries::history(reading.host(), after);
        self.history = Some(Paged::new(
            read,
            |view: &mut Files| view.history.as_mut(),
            cx,
        ));
    }

    pub(crate) fn older_snapshots(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            history.more(cx);
        }
    }

    fn read_snapshot(&mut self, id: BlobId, cx: &mut Context<Self>) {
        if self.snapshot_at(id).is_some() {
            return;
        }
        self.snapshot = Loadable::Idle;
        self.changes_shown = FOLDER_PAGE as usize;
        let read = queries::snapshot(cx.host(), id);
        cx.load(self, read, |view| &mut view.snapshot);
    }

    pub(crate) fn more_changes(&mut self, cx: &mut Context<Self>) {
        self.changes_shown += FOLDER_PAGE as usize;
        cx.notify();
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

    pub(crate) fn follow_accounts(&mut self, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow_then(
            cx,
            |view| &mut view.accounts,
            |view, cx| view.fences.screens().wear(view.accounts.faces(), cx),
        );
    }

    pub(crate) fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        self.whose.changes(&session);
        let signer = crate::sealed::crypt::unhex(&session.signer).filter(|key| !key.is_empty());
        let sits = session.account.zip(signer);
        let sat = self.device().map(|device| (device.me, device.signer));
        if session.account == self.reader.account && session.chain_id == self.chain && sits == sat {
            return;
        }
        self.share(files_sealed::settings::Seat::of(&session), cx);
        let left_a_network = !self.chain.is_empty() && self.chain != session.chain_id;
        if left_a_network {
            self.follow_accounts(cx);
        }
        self.chain = session.chain_id;
        self.sit(sits, cx);
        *self.folder = Loadable::Idle;
        *self.file = Loadable::Idle;
        self.reader.account = session.account;
        let kept = (self.reader.account).map(|account| format!("reader/{account}/{SETTLED}"));
        self.fences.screens().keep_at(kept, cx);
        *self.reader.folder = Loadable::Idle;
        self.show_sheet(None, cx);
        self.note = None;
        self.read_reader(cx);
        self.read_page(cx);
        self.open_as_the_reader_now(cx);
        cx.notify();
    }
}
