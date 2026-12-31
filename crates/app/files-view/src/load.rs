//! The loaders: what the page on top of the stack shows, read with
//! `cx.load`, which keeps what is on screen while it reads again and draws
//! only what changed; and who reads, where files keeps their home.
use view::accounts::Accounts;
use view::prelude::*;
use view::{Paged, Reading};

use files_contract::BlobId;

use crate::finding::asked_in;
use crate::queries::Shown;
use crate::state::{FOLDER_PAGE, Folder, Opened, Route, parent_of};
use crate::{Files, queries};

const SETTLED: &str = "screens-settled";

fn turns_to<T>(
    slot: &mut Reread<T>,
    aside: Option<&mut Option<Reread<T>>>,
    is_it: impl Fn(&T) -> bool,
) {
    let was = slot.set_aside();
    let Some(aside) = aside else {
        return;
    };
    let comes_back = aside.take_if(|stood| stood.ready().is_some_and(&is_it));
    match comes_back {
        Some(stood) => *slot = stood,
        None => {
            aside.get_or_insert(was);
        }
    }
}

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
        let page = self.pages.top().clone();
        match asked_in(&self.pages).cloned() {
            Some(asked) => self.read_found(asked, all, cx),
            None => self.finding.rest(),
        }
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
            Route::Linked(_) | Route::Found(_) => {
                self.rest_history();
                self.folder.rest();
                self.file.rest();
            }
        }
        if matches!(*self.roots, Loadable::Idle | Loadable::Failed(_)) {
            self.read_roots(cx);
        }
        match page {
            Route::Places | Route::History | Route::Found(_) => {}
            Route::Folder(path) => self.read_folder(path, !all, cx),
            Route::File(path) => {
                let shown = self.as_shown(&path);
                let folder = parent_of(&path);
                let is_due = all || !self.has_the_folder(folder);
                if is_due {
                    self.read_folder(folder.to_owned(), !all, cx);
                }
                self.read_file(path, shown, !all, cx);
            }
            Route::Snapshot(id) => self.read_snapshot(id, cx),
            Route::Linked(path) => self.read_linked(path, cx),
        }
        let is_read = match self.pages.top() {
            Route::Found(_) => self.has_found(),
            Route::History => self.has_the_history(),
            page => page.lists().is_none_or(|path| self.has_the_folder(path)),
        };
        if is_read {
            self.arrives(cx);
        }
    }

    pub(crate) fn has_the_history(&self) -> bool {
        let history = self.history.as_ref();
        history.is_some_and(|history| !(history.is_loading() | history.stands_in()))
    }

    fn has_the_folder(&self, path: &str) -> bool {
        self.folder.ready().is_some_and(|read| read.path == path)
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
        let shown = self.as_shown(&path);
        let is_another = match self.folder.ready() {
            Some(shown) => shown.path != path,
            None => moved || self.listed.0 != path,
        };
        if is_another {
            let aside = self.left.as_mut().map(|left| &mut left.folder);
            turns_to(&mut self.folder, aside, |stood| stood.path == path);
        }
        if self.listed.0 != path {
            let drawn = self.folder.ready().map_or(1, |shown| shown.pages);
            self.listed = (path.clone(), drawn);
        }
        let shows_a_press = self.out.awaits_a_read(&path);
        if shows_a_press {
            self.folder.ask_anew();
        }
        let pages = self.listed.1;
        let read = path.clone();
        cx.reread_showing_then(
            self,
            |view| &mut view.folder,
            |view| {
                let slot = &view.folder;
                let drawn = slot.ready().map(Folder::drawn);
                let refused = (slot.failed().cloned(), slot.refused().cloned());
                (slot.is_idle(), drawn, refused)
            },
            |view, reading| {
                view.out.begins_a_read(&path);
                let (reader, device) = (view.reader.account, view.device());
                queries::folder(reading.host(), path, shown, reader, device, pages)
            },
            Self::reread_folder,
            move |view, cx| view.has_read_the_folder(&read, cx),
        );
    }

    fn has_read_the_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        self.has_read(path, cx);
        let is_gone_to = self.pages.top().lists() == Some(path);
        if is_gone_to {
            self.arrives(cx);
        }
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
        let path = self.pages.top().lists().map(str::to_owned);
        if let Some(path) = path {
            self.read_folder(path, false, cx);
        }
    }

    fn read_file(&mut self, path: String, shown: Shown, moved: bool, cx: &mut Context<Self>) {
        let is_another = match self.file.ready() {
            Some(shown) => shown.path != path,
            None => moved,
        };
        if is_another {
            let aside = self.left.as_mut().map(|left| &mut left.file);
            turns_to(&mut self.file, aside, |stood| stood.path == path);
        }
        let shows_a_press = self.out.awaits_a_read(&path);
        if shows_a_press {
            self.file.ask_anew();
        }
        let kept = self.file.ready().and_then(Opened::kept_drawn);
        let read = path.clone();
        cx.reread_then(
            self,
            |view| &mut view.file,
            move |view, reading| {
                view.out.begins_a_read(&path);
                let ask = queries::Ask {
                    chain: view.chain.clone(),
                    reader: view.reader.account,
                    device: view.device(),
                    kept,
                    shows: view.shows,
                    code: view.shows_source(&path),
                    path,
                    shown,
                };
                queries::file(reading.host(), ask)
            },
            Self::reread_file,
            move |view, cx| view.has_read(&read, cx),
        );
    }

    fn has_read(&mut self, page: &str, cx: &mut Context<Self>) {
        let is_over = self.out.ends_with_its_read(page);
        if is_over {
            cx.notify();
        }
    }

    pub(crate) fn reread_file(&mut self, cx: &mut Context<Self>) {
        if let Route::File(path) = self.pages.top().clone() {
            let shown = self.as_shown(&path);
            self.read_file(path, shown, false, cx);
        }
    }

    pub(crate) fn pick_source(&mut self, path: &str, source: bool, cx: &mut Context<Self>) {
        self.show_source(path, source);
        let is_cut = self.file_at(path).is_some_and(Opened::text_is_cut);
        if source & is_cut {
            self.reread_file(cx);
        }
        cx.notify();
    }

    fn read_history(&mut self, cx: &mut Context<Self>) {
        let history = self.history.as_mut();
        if let Some(history) = history.filter(|history| !history.is_at_rest()) {
            let is_refused = history.failed().is_some() | history.stale().is_some();
            if is_refused {
                history.reread(cx);
            }
            return;
        }
        let read = |reading: &Reading, after| queries::history(reading.host(), after);
        let history = Paged::new(read, |view: &mut Files| view.history.as_mut(), cx);
        let history = history.after(self.history.take()).stays();
        self.history = Some(history.on_moved(Self::has_read_the_history));
    }

    fn has_read_the_history(&mut self, cx: &mut Context<Self>) {
        if *self.pages.top() == Route::History {
            self.arrives(cx);
        }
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
        self.left = None;
        *self.folder = Loadable::Idle;
        *self.file = Loadable::Idle;
        self.finding.forget();
        self.reader.account = session.account;
        let kept = (self.reader.account).map(|account| format!("reader/{account}/{SETTLED}"));
        self.fences.screens().keep_at(kept, cx);
        *self.reader.folder = Loadable::Idle;
        self.show_sheet(None, cx);
        self.note = None;
        self.read_reader(cx);
        if let Some(history) = &mut self.history {
            history.reread(cx);
        }
        self.read_page(cx);
        self.open_as_the_reader_now(cx);
        cx.notify();
    }
}
