//! Files by keys: the lists the arrows walk, where the person stands in each as folders change under
//! them, and the keys that open a row's menu or go up a folder.
use files_contract::{DiffEntry, DiffKind, EntryRow, SnapshotRow};
use view::design::{self, Presses, Rows, Stand};
use view::prelude::*;
use view::{Div, Keystroke, Paged, Shortcut, Stateful};

use crate::menu::On;
use crate::state::{ROOT, Route, name_of, parent_of};
use crate::{Cx, Files, words};

pub(crate) const ENTRIES: &str = "files-entries";
const SNAPSHOTS: &str = "files-snapshots";
const CHANGES: &str = "files-changes";

pub(crate) fn opens_current(kind: DiffKind) -> bool {
    kind != DiffKind::Removed
}

pub(crate) const SHORTCUTS: &[Shortcut] = &[GO_UP];
const GO_UP: Shortcut =
    Shortcut::new("folder/up", crate::sentences::go_up_folder, &["backspace"]).while_not_typing();

#[derive(Default)]
pub(crate) struct Keys {
    pub(crate) entries: Stand,
    pub(crate) snapshots: Stand,
    changes: Stand,
    wanted: bool,
    menu_opened_the_form: bool,
}

fn on_the_way(folder: &str, below: &str) -> Option<String> {
    let folder = folder.trim_end_matches('/');
    let rest = below.strip_prefix(folder)?.strip_prefix('/')?;
    let next = rest.split('/').next()?;
    Some(format!("{folder}/{next}"))
}

impl Files {
    pub(crate) fn stands_in_the_folder(&mut self, left: &str) {
        let row = match self.page() {
            Route::File(path) => Some(path.clone()),
            Route::Folder(folder) => on_the_way(folder, left),
            Route::Found(_) => Some(left.to_owned()),
            Route::Linked(_) | Route::Places | Route::History | Route::Snapshot(_) => None,
        };
        let row = row.unwrap_or_default();
        self.finding.stands_on(&row);
        self.keys.entries = self.keys.entries.goes_to(row, 0);
    }

    pub(crate) fn stands_on(&mut self, entry: &str) {
        self.finding.stands_on(entry);
        let folder = self.folder_at(parent_of(entry));
        let at = folder.and_then(|folder| folder.entries.iter().position(|row| row.path == entry));
        let at = at.unwrap_or(self.keys.entries.at());
        self.keys.entries = self.keys.entries.goes_to(entry.to_owned(), at);
    }

    pub(crate) fn keys_go_to_the_list(&mut self) {
        self.keys.wanted = true;
    }

    pub(crate) fn keys_follow(&mut self, pressed: &ClickEvent) {
        self.keys.wanted |= matches!(pressed, ClickEvent::Keyboard(_));
    }

    pub(crate) fn keys_go_to_the_newest(&mut self, pressed: &ClickEvent, window: &mut Window) {
        self.keys.snapshots = self.keys.snapshots.goes_to(String::new(), 0);
        if matches!(pressed, ClickEvent::Keyboard(_)) {
            window.focus(SNAPSHOTS);
        }
    }

    pub(crate) fn opens_a_form_from_a_row(&mut self) {
        self.keys.menu_opened_the_form = true;
    }

    pub(crate) fn a_form_closed(&mut self) {
        self.keys.wanted |= std::mem::take(&mut self.keys.menu_opened_the_form);
    }

    pub(crate) fn settle_keys(&mut self, window: &mut Window) {
        if self.left.is_some() {
            return;
        }
        if !std::mem::take(&mut self.keys.wanted) {
            return;
        }
        let draws_its_list = match self.page() {
            Route::Folder(_) => self.folder_shown().failed().is_none(),
            Route::Found(_) => self.draws_hits(),
            _ => false,
        };
        if draws_its_list {
            window.focus(self.list_walked());
        }
    }

    pub(crate) fn entries_list(
        &self,
        folder: &str,
        entries: &[EntryRow],
        cx: Cx,
    ) -> (Stateful<Div>, Rows) {
        let held = entries.iter().map(|entry| {
            let route = Route::of(entry);
            let open = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
                view.open(route.clone(), cx)
            });
            Presses::of(entry.path.clone()).press(open)
        });
        let held: Vec<_> = held.collect();
        let stands = cx.processor(|view: &mut Files, stand: Stand, _, cx| {
            view.keys.entries = stand;
            cx.notify();
        });
        let named = words::entries_of(name_of(folder));
        let list = design::options(ENTRIES, named, &self.keys.entries, held, stands);
        let goes_on = self
            .folder_at(folder)
            .is_some_and(|folder| self.rows_of(folder).1);
        let (list, made) = design::partly(list, goes_on);
        let met = (0..entries.len()).find(|at| made.met(*at).is_some());
        let on = match met {
            Some(at) => On::Entry(entries[at].path.clone()),
            None => On::Folder(folder.to_owned()),
        };
        let keys = cx.listener(move |view: &mut Files, event: &KeyDownEvent, window, cx| {
            view.key_in_the_folder(on.clone(), &event.keystroke, window, cx)
        });
        let has_a_way_up = (folder != ROOT) & !self.in_a_card;
        let above = Route::Folder(parent_of(folder).to_owned());
        let goes_up = cx.listener(move |view: &mut Files, _: &KeyDownEvent, _, cx| {
            view.open_from_places(above.clone(), cx)
        });
        let list = list
            .on_key_down(keys)
            .when(has_a_way_up, |list| list.on_shortcut(GO_UP, goes_up));
        (list, made)
    }

    pub(crate) fn snapshots_list(
        &self,
        snapshots: &[SnapshotRow],
        cx: Cx,
    ) -> (Stateful<Div>, Rows) {
        let held = snapshots.iter().map(|snapshot| {
            let id = snapshot.id;
            let open = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
                view.open(Route::Snapshot(id), cx)
            });
            Presses::of(snapshot.seq.to_string()).press(open)
        });
        let held: Vec<_> = held.collect();
        let stands = cx.processor(|view: &mut Files, stand: Stand, _, cx| {
            view.keys.snapshots = stand;
            cx.notify();
        });
        let stand = &self.keys.snapshots;
        let list = design::options(SNAPSHOTS, say!(history), stand, held, stands);
        design::partly(list, self.history.as_ref().is_some_and(Paged::goes_on))
    }

    pub(crate) fn changes_list(
        &self,
        (changes, goes_on): (&[DiffEntry], bool),
        cx: Cx,
    ) -> (Stateful<Div>, Rows) {
        let held = changes.iter().map(|change| {
            let row = Presses::of(change.path.clone());
            if !opens_current(change.kind) {
                return row.idle();
            }
            let path = change.path.clone();
            row.press(cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
                view.open_path(path.clone(), cx)
            }))
        });
        let held: Vec<_> = held.collect();
        let stands = cx.processor(|view: &mut Files, stand: Stand, _, cx| {
            view.keys.changes = stand;
            cx.notify();
        });
        let stand = &self.keys.changes;
        let list = design::options(CHANGES, say!(changes), stand, held, stands);
        design::partly(list, goes_on)
    }

    fn key_in_the_folder(
        &mut self,
        on: On,
        pressed: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opens = design::asks_for_menu(pressed) & !window.touch() & !self.in_a_card;
        if opens {
            self.open_menu(on, None, window, cx);
        }
    }
}
