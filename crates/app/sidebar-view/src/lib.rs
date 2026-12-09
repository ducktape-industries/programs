//! The sidebar: the user's opened and pushed items on this network, starred first, then the
//! network's programs, each group of them under one folded row, with their lists folded under them.
//! A row opens its item through the host, which raises the window showing it or opens one.
mod model;
mod notifier;
#[cfg(test)]
mod tests;

pub use notifier::SidebarNotices;
view::export_notifier!(SidebarNotices);

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::BlobId;
use borsh::BorshDeserialize;
use serde::{Deserialize, Serialize};
use view::design;
use view::methods::{
    BlobManifest, CloseSlotItem, Endings, Findable, FolderAsk, FolderListing, FolderPage,
    FolderRow, HostSession, ListAsk, ListRow, Listing, SetSlotFindable, SlotEndings, SlotFindable,
    SlotFolderList, SlotItem, SlotList, SlotNotices, SlotRail, SlotRow, SlotShowing, SlotTitles,
    SlotWindows, StoreChanges, TitleAsk, Titles, WatchSlotFolderListed, WatchSlotListed,
    WatchSlotNotices, WatchSlotRail, WatchSlotShowing, WatchSlotTitled, WatchSlotWindows, refusal,
};
use view::prelude::*;
use view::store::Store;
use view::{Div, Point, Stateful, Task};

use model::{OPEN, OpenItem, PUSHED, Rows, Writes};

#[derive(Default, Serialize, Deserialize)]
pub struct Sidebar {
    #[serde(skip)]
    rows: Rows,
    unfolded: BTreeSet<String>,
    #[serde(default)]
    unfolded_folders: BTreeSet<(String, String)>,
    #[serde(default)]
    unfolded_groups: BTreeSet<String>,
    #[serde(skip)]
    loaded: bool,
    #[serde(skip)]
    early: Vec<SlotShowing>,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    signer: Option<String>,
    #[serde(skip)]
    reads: u64,
    #[serde(skip)]
    windows: SlotWindows,
    #[serde(skip)]
    rail: SlotRail,
    #[serde(skip)]
    notices: SlotNotices,
    #[serde(skip)]
    listed: BTreeSet<String>,
    #[serde(skip)]
    folder_listed: BTreeSet<String>,
    #[serde(skip)]
    titled: BTreeSet<String>,
    #[serde(skip)]
    item_asks: BTreeMap<String, (Vec<String>, [Task<()>; 2])>,
    #[serde(skip)]
    lists: BTreeMap<Level, Fold>,
    #[serde(skip)]
    fits: u32,
    #[serde(skip)]
    icons: BTreeMap<String, Icon>,
    #[serde(skip)]
    drag: Option<Drag>,
    #[serde(skip)]
    drawn_rows: BTreeMap<String, Bounds<Pixels>>,
}

const UNLISTED: &str = "This program keeps no list now.";
const GONE: &str = "Its list went away. It comes back when its program does.";
const LOADING: &str = "Loading…";
const MORE: &str = "More";
const SETTINGS_GROUP: &str = "Settings";

/// A program, and the path of one of its folders or none for the top of its list.
type Level = (String, Option<String>);

/// One unfolded level of a program's list as its notifier answers it: a level at a time
/// (`slot.folder_list`, `by_level`), or the whole list flat (`slot.list`) where it answers only
/// that; its first `limit` rows, whether it holds more, and the subscription that keeps them current.
#[derive(Default)]
struct Fold {
    rows: Vec<FolderRow>,
    more: bool,
    limit: u32,
    by_level: bool,
    state: FoldState,
    follow: Option<Task<()>>,
}

/// `Failed` goes on as its notifier answers again; `Ended` is a list no notifier answers now, followed
/// again once `slot.listed` names its program.
#[derive(Default)]
enum FoldState {
    #[default]
    Asking,
    Shown,
    Failed(String),
    Ended(String),
}

impl Fold {
    fn ended(&self) -> bool {
        matches!(self.state, FoldState::Ended(_))
    }
}

enum Icon {
    Asking,
    Drawn(String),
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Drag {
    key: String,
    onto: Option<String>,
}

impl View for Sidebar {
    const NAME: &'static str = "Sidebar";
    const DESCRIPTION: &'static str = "What you opened and what was pushed to you.";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Link,
        Capability::Store,
        Capability::Program,
        Capability::Blob,
        Capability::Slot,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(200.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| {
            if let Ok(session) = session {
                view.chain = session.chain_id;
                view.seated(session.signer, cx);
                view.offer_findable(cx);
                cx.notify();
            }
        })
        .detach();
        cx.follow::<StoreChanges>((), |view, key, cx| {
            if let Ok(key) = key {
                view.reread(key, cx);
            }
        })
        .detach();
        cx.follow::<WatchSlotWindows>((), |view, windows, cx| match windows {
            Ok(windows) => {
                view.windows = windows;
                view.settle(cx);
            }
            Err(refusal) => cx.log_refused("the slot's windows", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotShowing>((), |view, opened, cx| match opened {
            Ok(opened) => view.opened(opened, cx),
            Err(refusal) => cx.log_refused("the slot's openings", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotNotices>((), |view, notices, cx| match notices {
            Ok(notices) => {
                view.notices = notices;
                view.settle(cx);
            }
            Err(refusal) => cx.log_refused("the slot's notices", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotListed>((), |view, listed, cx| match listed {
            Ok(listed) => {
                view.listed = listed.programs.into_iter().collect();
                view.follow_unfolded(cx);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the slot's listed programs", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotFolderListed>((), |view, listed, cx| match listed {
            Ok(listed) => {
                view.folder_listed = listed.programs.into_iter().collect();
                view.follow_unfolded(cx);
                cx.notify();
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the slot's programs listed by level", &refused),
        })
        .detach();
        cx.follow::<WatchSlotTitled>((), |view, titled, cx| match titled {
            Ok(titled) => {
                view.titled = titled.programs.into_iter().collect();
                view.ask_titles(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the slot's titled programs", &refused),
        })
        .detach();
        cx.follow::<WatchSlotRail>((), |view, rail, cx| match rail {
            Ok(rail) => {
                view.rail = rail;
                view.ask_icons(cx);
                view.follow_unfolded(cx);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the slot's rail", &refusal),
        })
        .detach();
        self.read_store(cx);
    }
}

impl Sidebar {
    fn seated(&mut self, signer: String, cx: &mut Context<Self>) {
        let moved = self.signer.as_ref().is_some_and(|read| *read != signer);
        self.signer = Some(signer);
        if moved {
            self.loaded = false;
            self.read_store(cx);
        }
    }

    fn read_store(&mut self, cx: &mut Context<Self>) {
        self.reads += 1;
        let read = self.reads;
        let store = cx.store();
        cx.spawn(async move |this, cx| {
            let open = kept_under::<OpenItem>(&store, OPEN).await;
            let handled = kept_under::<u64>(&store, PUSHED).await;
            let _ = this.update(cx, |view, cx| {
                if view.reads != read {
                    return;
                }
                view.rows.open = open;
                view.rows.handled = handled;
                view.loaded = true;
                view.settle(cx);
                view.ask_titles(cx);
            });
        })
        .detach();
    }

    fn reread(&mut self, key: String, cx: &mut Context<Self>) {
        let store = cx.store();
        cx.spawn(async move |this, cx| {
            let open = match key.starts_with(OPEN) {
                true => store.get::<OpenItem>(&key).await.ok().flatten(),
                false => None,
            };
            let handled = match key.starts_with(PUSHED) {
                true => store.get::<u64>(&key).await.ok().flatten(),
                false => None,
            };
            let _ = this.update(cx, |view, cx| {
                view.rows.kept(&key, open, handled);
                view.ask_titles(cx);
                view.offer_findable(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.loaded {
            for opened in std::mem::take(&mut self.early) {
                let writes = self.rows.opened(&opened);
                self.write(writes, cx);
            }
            let pushed = self.rows.notices_moved(&self.windows, &self.notices);
            self.write(pushed, cx);
        }
        cx.notify();
    }

    fn write(&mut self, writes: Writes, cx: &mut Context<Self>) {
        if writes.is_empty() || !self.loaded {
            return;
        }
        let store = cx.store();
        for (key, item) in &writes.open {
            store.set(key, item);
        }
        for (key, posted) in &writes.handled {
            store.set(key, posted);
        }
        for key in &writes.dropped {
            store.remove(key);
        }
        self.rows.apply(&writes);
        self.ask_titles(cx);
        self.offer_findable(cx);
        cx.notify();
    }

    fn link(&self, program: &str, tail: &[String]) -> Option<String> {
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        ducklink::mint(&self.chain, program, &tail)
    }

    fn listed_link(&self, program: &str, item: &str) -> Option<String> {
        let tail: Vec<String> = item.split('/').map(str::to_owned).collect();
        self.link(program, &tail)
    }

    fn item_link(&self, item: &OpenItem) -> Option<String> {
        let tail: Vec<String> = item.item.split('/').map(str::to_owned).collect();
        self.link(&item.program, &tail)
    }

    fn offer_findable(&self, cx: &mut Context<Self>) {
        let mut rows = Vec::new();
        for (_, item) in self.rows.shown() {
            if let Some(link) = self.item_link(item) {
                rows.push(Findable {
                    title: item.shown_title(),
                    link,
                });
            }
        }
        for ((program, _), fold) in &self.lists {
            for row in &fold.rows {
                let FolderRow::Item(listed) = row else {
                    continue;
                };
                if let Some(link) = self.listed_link(program, &listed.item) {
                    rows.push(Findable {
                        title: listed.title.clone(),
                        link,
                    });
                }
            }
        }
        cx.host().notify::<SetSlotFindable>(SlotFindable { rows });
    }

    fn open(&self, link: Option<String>, cx: &mut Context<Self>) {
        if let Some(link) = link {
            cx.host().open_link(&link);
        }
    }

    fn star(&mut self, key: &str, cx: &mut Context<Self>) {
        let writes = self.rows.starred(key);
        self.write(writes, cx);
    }

    fn remove(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(item) = self.rows.open.get(key).cloned() else {
            return;
        };
        let writes = self.rows.removed(key);
        self.write(writes, cx);
        cx.host().notify::<CloseSlotItem>(SlotItem {
            program: item.program,
            item: item.item,
        });
    }

    fn opened(&mut self, opened: SlotShowing, cx: &mut Context<Self>) {
        if !self.loaded {
            self.early.push(opened);
            return;
        }
        let writes = self.rows.opened(&opened);
        self.write(writes, cx);
    }

    fn ask_titles(&mut self, cx: &mut Context<Self>) {
        let mut wanted: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for item in self.rows.open.values() {
            if self.titled.contains(&item.program) {
                (wanted.entry(item.program.clone()).or_default()).push(item.item.clone());
            }
        }
        (self.item_asks).retain(|program, (items, _)| wanted.get(program) == Some(&*items));
        for (program, items) in wanted {
            if self.item_asks.contains_key(&program) {
                continue;
            }
            let ask = TitleAsk {
                program: program.clone(),
                items: items.clone(),
            };
            let heard = program.clone();
            let titles = cx.follow::<SlotTitles>(ask.clone(), move |view, titles, cx| {
                view.titles_heard(&heard, titles, cx)
            });
            let heard = program.clone();
            let endings = cx.follow::<SlotEndings>(ask, move |view, endings, cx| {
                view.endings_heard(&heard, endings, cx)
            });
            self.item_asks.insert(program, (items, [titles, endings]));
        }
    }

    fn endings_heard(
        &mut self,
        program: &str,
        endings: Result<Endings, Error>,
        cx: &mut Context<Self>,
    ) {
        match endings {
            Ok(endings) => {
                let writes = self.rows.ended(program, &endings.items);
                self.write(writes, cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("a program's endings", &refused),
        }
    }

    fn titles_heard(
        &mut self,
        program: &str,
        titles: Result<Titles, Error>,
        cx: &mut Context<Self>,
    ) {
        match titles {
            Ok(titles) => {
                let writes = self.rows.titled(program, &titles.rows);
                self.write(writes, cx);
            }
            Err(refused) => cx.log_refused("a program's titles", &refused),
        }
    }

    fn ask_icons(&mut self, cx: &mut Context<Self>) {
        let unasked: Vec<String> = (self.rail.rows.iter())
            .map(|row| row.program.clone())
            .filter(|program| program != sidebar::PROGRAM)
            .filter(|program| !self.icons.contains_key(program))
            .collect();
        if unasked.is_empty() {
            return;
        }
        for program in &unasked {
            self.icons.insert(program.clone(), Icon::Asking);
        }
        let read = icons_of(cx.host().clone(), unasked.clone());
        cx.land(read, move |view, icons, cx| {
            match icons {
                Ok(icons) => {
                    for (program, icon) in icons {
                        match icon {
                            Ok(icon) => {
                                view.icons.insert(program, Icon::Drawn(icon));
                            }
                            Err(refusal) => {
                                cx.log_refused(&format!("{program}'s manifest"), &refusal);
                                view.icons.insert(program, Icon::Refused);
                            }
                        }
                    }
                }
                Err(refusal) => {
                    cx.log_refused("the programs roster", &refusal);
                    for program in unasked {
                        view.icons.insert(program, Icon::Refused);
                    }
                }
            }
            cx.notify();
        })
        .detach();
    }

    fn row_at(&self, at: Point<Pixels>, drawn: &[String]) -> Option<String> {
        let under = |key: &&String| {
            let bounds = self.drawn_rows.get(key.as_str());
            bounds.is_some_and(|bounds| bounds.contains(&at))
        };
        drawn.iter().find(under).cloned()
    }

    fn hold_row(&mut self, at: Point<Pixels>, drawn: &[String]) {
        self.drag = self.row_at(at, drawn).map(|key| Drag { key, onto: None });
    }

    fn drag_row(&mut self, at: Point<Pixels>, drawn: &[String], cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            return;
        };
        let Some(over) = self.row_at(at, drawn) else {
            return;
        };
        let onto = self.rows.shares_a_section(&drag.key, &over).then_some(over);
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.onto != onto) {
            drag.onto = onto;
            cx.notify();
        }
    }

    fn drop_row(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        cx.notify();
        let Some(onto) = drag.onto else {
            return;
        };
        let writes = self.rows.placed(&drag.key, &onto);
        self.write(writes, cx);
    }

    fn put_down(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    fn landing(&self, key: &str) -> Option<bool> {
        let drag = self.drag.as_ref()?;
        if drag.onto.as_deref() != Some(key) {
            return None;
        }
        let shown = self.rows.shown();
        let at = |wanted: &str| shown.iter().position(|(key, _)| key.as_str() == wanted);
        Some(at(&drag.key)? < at(key)?)
    }

    fn by_level(&self, program: &str) -> Option<bool> {
        match (
            self.folder_listed.contains(program),
            self.listed.contains(program),
        ) {
            (true, _) => Some(true),
            (false, true) => Some(false),
            (false, false) => None,
        }
    }

    fn fold(&mut self, program: &str, cx: &mut Context<Self>) {
        match self.unfolded.remove(program) {
            true => {
                self.lists.retain(|(of, _), _| of != program);
                self.offer_findable(cx);
            }
            false => {
                self.unfolded.insert(program.to_owned());
                let by_level = self.by_level(program).filter(|_| self.shows_list(program));
                if let Some(by_level) = by_level {
                    let top = (program.to_owned(), None);
                    self.follow_level(top, by_level, self.fits.max(1), cx);
                }
            }
        }
        cx.notify();
    }

    fn fold_group(&mut self, group: &str, cx: &mut Context<Self>) {
        if !self.unfolded_groups.remove(group) {
            self.unfolded_groups.insert(group.to_owned());
        }
        self.follow_unfolded(cx);
        cx.notify();
    }

    fn fold_folder(&mut self, program: &str, path: &str, cx: &mut Context<Self>) {
        let folder = (program.to_owned(), path.to_owned());
        match self.unfolded_folders.remove(&folder) {
            true => {
                for level in self.levels_under(program, path) {
                    self.lists.remove(&level);
                }
                self.offer_findable(cx);
            }
            false => {
                self.unfolded_folders.insert(folder);
                let level = (program.to_owned(), Some(path.to_owned()));
                self.follow_level(level, true, self.fits.max(1), cx);
            }
        }
        cx.notify();
    }

    fn shows_list(&self, program: &str) -> bool {
        let row = self.rail.rows.iter().find(|row| row.program == program);
        let on_shelf = row.filter(|row| shelved(row)).is_some_and(|row| {
            (row.group.as_ref()).is_none_or(|group| self.unfolded_groups.contains(group))
        });
        on_shelf && self.unfolded.contains(program)
    }

    fn follow_unfolded(&mut self, cx: &mut Context<Self>) {
        let shown: BTreeSet<String> = (self.unfolded.iter())
            .filter(|program| self.shows_list(program))
            .cloned()
            .collect();
        let held = self.lists.len();
        (self.lists).retain(|(program, folder), _| {
            shown.contains(program) && (folder.is_none() || self.folder_listed.contains(program))
        });
        if self.lists.len() < held {
            self.offer_findable(cx);
        }
        if self.fits == 0 {
            return;
        }
        let mut due: Vec<(Level, bool)> = Vec::new();
        for program in &shown {
            let Some(by_level) = self.by_level(program) else {
                continue;
            };
            let top = (program.clone(), None);
            let followed = (self.lists.get(&top))
                .is_some_and(|fold| !fold.ended() && fold.by_level == by_level);
            if !followed {
                due.push((top, by_level));
            }
        }
        for (program, path) in &self.unfolded_folders {
            let level = (program.clone(), Some(path.clone()));
            let followed = self.lists.get(&level).is_some_and(|fold| !fold.ended());
            let is_due = shown.contains(program) && self.shows_folder(program, path) && !followed;
            if is_due {
                due.push((level, true));
            }
        }
        for (level, by_level) in due {
            self.follow_level(level, by_level, self.fits, cx);
        }
    }

    fn follow_folders(&mut self, program: &str, cx: &mut Context<Self>) {
        let due: Vec<Level> = (self.unfolded_folders.iter())
            .filter(|(of, path)| {
                of == program && self.shows_list(of) && self.shows_folder(of, path)
            })
            .map(|(of, path)| (of.clone(), Some(path.clone())))
            .filter(|level| !self.lists.contains_key(level))
            .collect();
        for level in due {
            self.follow_level(level, true, self.fits.max(1), cx);
        }
    }

    fn levels_under(&self, program: &str, path: &str) -> Vec<Level> {
        let mut reached: Vec<Level> = Vec::new();
        let mut next = vec![path.to_owned()];
        while let Some(path) = next.pop() {
            let level = (program.to_owned(), Some(path));
            if reached.contains(&level) {
                continue;
            }
            let held = self.lists.get(&level).map(|fold| fold.rows.as_slice());
            for row in held.unwrap_or_default() {
                if let FolderRow::Folder { path, .. } = row {
                    next.push(path.clone());
                }
            }
            reached.push(level);
        }
        reached
    }

    fn shows_folder(&self, program: &str, path: &str) -> bool {
        (self.lists.iter())
            .filter(|((of, _), _)| of == program)
            .flat_map(|(_, fold)| &fold.rows)
            .any(|row| matches!(row, FolderRow::Folder { path: shown, .. } if shown == path))
    }

    fn more(&mut self, level: Level, cx: &mut Context<Self>) {
        let Some(fold) = self.lists.get(&level) else {
            return;
        };
        let (limit, by_level) = (fold.limit, fold.by_level);
        self.follow_level(level, by_level, limit.saturating_add(self.fits.max(1)), cx);
    }

    fn follow_level(&mut self, level: Level, by_level: bool, limit: u32, cx: &mut Context<Self>) {
        let heard = level.clone();
        let follow = match by_level {
            true => {
                let ask = FolderAsk {
                    program: level.0.clone(),
                    folder: level.1.clone(),
                    limit,
                };
                cx.follow::<SlotFolderList>(ask, move |view, listing, cx| {
                    view.listed_rows(&heard, listing, cx)
                })
            }
            false => {
                let ask = ListAsk {
                    program: level.0.clone(),
                    limit,
                };
                cx.follow::<SlotList>(ask, move |view, listing, cx| {
                    view.listed_rows(&heard, listing.map(flat), cx)
                })
            }
        };
        let fold = self.lists.entry(level).or_default();
        if fold.by_level != by_level {
            fold.rows.clear();
        }
        let asks_afresh = fold.rows.is_empty() || fold.ended();
        if asks_afresh {
            fold.state = FoldState::Asking;
        }
        (fold.limit, fold.by_level, fold.follow) = (limit, by_level, Some(follow));
        cx.notify();
    }

    fn listed_rows(
        &mut self,
        level: &Level,
        listing: Result<FolderListing, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(fold) = self.lists.get_mut(level) else {
            return;
        };
        fold.state = match listing {
            Ok(FolderListing::Page(page)) => {
                (fold.rows, fold.more) = (page.rows, page.more);
                FoldState::Shown
            }
            Ok(FolderListing::Failed(why)) => FoldState::Failed(why),
            Ok(FolderListing::Unlisted) => FoldState::Ended(UNLISTED.to_owned()),
            Ok(FolderListing::Gone) => FoldState::Ended(GONE.to_owned()),
            Err(refusal) => FoldState::Ended(refusal.to_string()),
        };
        if fold.ended() {
            fold.rows.clear();
        }
        if fold.by_level {
            self.follow_folders(&level.0, cx);
        }
        self.offer_findable(cx);
        cx.notify();
    }
}

async fn kept_under<T: BorshDeserialize>(store: &Store, prefix: &str) -> BTreeMap<String, T> {
    let mut kept = BTreeMap::new();
    let Ok(keys) = store.list(prefix).await else {
        return kept;
    };
    for key in keys {
        if let Ok(Some(value)) = store.get::<T>(&key).await {
            kept.insert(key, value);
        }
    }
    kept
}

async fn icons_of(
    host: Host,
    wanted: Vec<String>,
) -> Result<Vec<(String, Result<String, Error>)>, Error> {
    let (_, running, views) = host.query(programs::ask::Roster).await?;
    let codes: BTreeMap<String, BlobId> = (running.into_iter())
        .map(|entry| (entry.program, entry.code))
        .chain(views.into_iter().map(|view| (view.name, view.view)))
        .collect();
    let mut asks = Vec::new();
    for program in wanted {
        let ask = (codes.get(&program)).map(|code| host.ask::<BlobManifest>(blob_name(code)));
        asks.push((program, ask));
    }
    let mut icons = Vec::new();
    for (program, ask) in asks {
        let icon = match ask {
            Some(ask) => ask.await.map(|manifested| {
                let carried = manifested.and_then(|manifested| manifested.view);
                let manifest = carried.and_then(|carried| carried.manifest);
                manifest.map(|manifest| manifest.icon).unwrap_or_default()
            }),
            None => Ok(String::new()),
        };
        icons.push((program, icon));
    }
    Ok(icons)
}

fn blob_name(code: &BlobId) -> String {
    let hash = match code {
        BlobId::Sha256(_) => "sha256",
        BlobId::Sha1(_) => "sha1",
    };
    format!("{hash}:{}", abi::hex(code.digest()))
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let row = ladder.row_tall.to_pixels(window.rem_size());
        let fits = (window.viewport_size().height / row).floor() as u32;
        if fits != self.fits {
            self.fits = fits;
            self.follow_unfolded(cx);
        }
        let front = model::front(&self.windows);
        let shown = self.rows.shown();
        let starred: Vec<_> = shown.iter().filter(|(_, item)| item.favourite).collect();
        let open: Vec<_> = shown.iter().filter(|(_, item)| !item.favourite).collect();
        let drawn: Rc<[String]> = shown.iter().map(|(key, _)| (*key).clone()).collect();
        let (held, over) = (drawn.clone(), drawn);
        let hold = cx.listener(move |view, event: &MouseDownEvent, _, _| {
            view.hold_row(event.position, &held)
        });
        let drag =
            cx.listener(
                move |view, event: &MouseMoveEvent, _, cx| match event.pressed_button {
                    Some(MouseButton::Left) => view.drag_row(event.position, &over, cx),
                    _ => view.put_down(cx),
                },
            );
        let land = cx.listener(|view, _: &MouseUpEvent, _, cx| view.drop_row(cx));
        let mut column = div()
            .id("sidebar")
            .role(view::Role::Group)
            .aria_label("Sidebar")
            .on_mouse_down(MouseButton::Left, hold)
            .on_mouse_move(drag)
            .on_mouse_up(MouseButton::Left, land)
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground);
        if !starred.is_empty() {
            column = column.child(design::section_head("starred", "Starred", ladder, &theme));
            for (key, item) in &starred {
                column = column.child(self.item_row(key, item, front.as_deref(), cx));
            }
        }
        if !open.is_empty() {
            column = column.child(design::section_head("open", "Open", ladder, &theme));
            for (key, item) in &open {
                column = column.child(self.item_row(key, item, front.as_deref(), cx));
            }
        }
        column = column.child(div().flex_1());
        column = column.child(design::section_head("programs", "Programs", ladder, &theme));
        let listed: Vec<&SlotRow> = (self.rail.rows.iter()).filter(|row| shelved(row)).collect();
        for shelved in shelf(&listed) {
            column = match shelved {
                Shelved::Program(row) => self.program_rows(column, row, 0, cx),
                Shelved::Group(group, members) => self.group_rows(column, group, &members, cx),
            };
        }
        column
    }
}

impl Sidebar {
    fn item_row(
        &self,
        key: &str,
        item: &OpenItem,
        front: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let link = self.item_link(item);
        let is_front = front == Some(key);
        let star_key = key.to_owned();
        let remove_key = key.to_owned();
        let (star, star_name) = match item.favourite {
            true => ("star-off", "Unstar"),
            false => ("star", "Star"),
        };
        let title = item.shown_title();
        let placed_key = key.to_owned();
        let heard = cx.listener(move |view, bounds: &Bounds<Pixels>, _, _| {
            view.drawn_rows.insert(placed_key.clone(), *bounds);
        });
        let placed = sensor(format!("bounds-{key}"), div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(heard);
        let strong = is_front || item.pushed;
        let row_id = SharedString::from(format!("row-{key}"));
        let mut row = design::sidebar_row(row_id, is_front, ladder, &theme)
            .relative()
            .child(placed);
        let mut opens = div()
            .id(SharedString::from(format!("open-{key}")))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)));
        if let Some(Icon::Drawn(icon)) = self.icons.get(&item.program) {
            let names_an_icon = !icon.is_empty();
            if names_an_icon {
                let drawn = view::svg()
                    .path(icon.clone())
                    .size(ladder.icon_row)
                    .flex_none();
                opens = opens.child(design::sidebar_lead(drawn, strong, &theme));
            }
        }
        opens = opens.child(
            design::sidebar_title(title.clone(), strong, &theme)
                .flex_1()
                .min_w_0(),
        );
        if item.pushed {
            let mark = SharedString::from(format!("pushed-{key}"));
            opens = opens.child(design::sidebar_mark(mark, None, &theme));
        }
        row = row.child(pressable(opens, title));
        if let Some(after) = self.landing(key) {
            let edged = match after {
                true => row.border_b_2(),
                false => row.border_t_2(),
            };
            row = edged.border_color(theme.accent);
        }
        let stars = div()
            .id(SharedString::from(format!("star-{key}")))
            .cursor_pointer()
            .child(design::icon(star, ladder.icon_row))
            .on_click(cx.listener(move |view, _, _, cx| view.star(&star_key, cx)));
        let removes = div()
            .id(SharedString::from(format!("remove-{key}")))
            .cursor_pointer()
            .child(design::icon("x", ladder.icon_row))
            .on_click(cx.listener(move |view, _, _, cx| view.remove(&remove_key, cx)));
        row.child(pressable(stars, star_name))
            .child(pressable(removes, "Remove"))
    }

    fn program_row(
        &self,
        program: &str,
        label: &str,
        badge: i64,
        depth: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let link = self.link(program, &[]);
        let mut row = design::row(
            SharedString::from(format!("program-{program}")),
            ladder,
            &theme,
        );
        if depth > 0 {
            row = row.pl(indent(depth));
        }
        if self.by_level(program).is_some() {
            let fold = program.to_owned();
            let (chevron, fold_name) = match self.unfolded.contains(program) {
                true => ("chevron-down", "Hide its list"),
                false => ("chevron-right", "Show its list"),
            };
            let folds = div()
                .id(SharedString::from(format!("fold-{program}")))
                .cursor_pointer()
                .child(design::icon(chevron, ladder.icon_row))
                .on_click(cx.listener(move |view, _, _, cx| view.fold(&fold, cx)));
            row = row.child(pressable(folds, fold_name));
        }
        let opens = div()
            .id(SharedString::from(format!("open-{program}")))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)))
            .child(design::row_title(label.to_owned(), ladder, &theme));
        row = row.child(pressable(opens, label.to_owned()));
        if badge > 0 {
            row = row.child(design::badge(
                SharedString::from(format!("badge-{program}")),
                badge.to_string(),
                ladder,
                theme.background,
                theme.foreground,
            ));
        }
        row
    }

    fn program_rows(
        &self,
        column: Stateful<Div>,
        row: &SlotRow,
        depth: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let program = &row.program;
        let column = column.child(self.program_row(program, &row.label, row.badge, depth, cx));
        match self.shows_list(program) {
            true => self.level_rows(column, program, None, depth + 1, cx),
            false => column,
        }
    }

    fn group_rows(
        &self,
        column: Stateful<Div>,
        group: &str,
        members: &[&SlotRow],
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let unfolded = self.unfolded_groups.contains(group);
        let mut column = column.child(self.group_row(group, members, unfolded, cx));
        if unfolded {
            for row in members {
                column = self.program_rows(column, row, 1, cx);
            }
        }
        column
    }

    fn group_row(
        &self,
        group: &str,
        members: &[&SlotRow],
        unfolded: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let (chevron, fold_name) = match unfolded {
            true => ("chevron-down", "Hide its programs"),
            false => ("chevron-right", "Show its programs"),
        };
        let row = design::row(SharedString::from(format!("group:{group}")), ladder, &theme);
        let folded_by_chevron = group.to_owned();
        let folds = div()
            .id(SharedString::from(format!("fold-group:{group}")))
            .cursor_pointer()
            .child(design::icon(chevron, ladder.icon_row))
            .on_click(cx.listener(move |view, _, _, cx| view.fold_group(&folded_by_chevron, cx)));
        let folded_by_name = group.to_owned();
        let opens = div()
            .id(SharedString::from(format!("open-group:{group}")))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.fold_group(&folded_by_name, cx)))
            .child(design::row_title(group.to_owned(), ladder, &theme));
        let row =
            (row.child(pressable(folds, fold_name))).child(pressable(opens, group.to_owned()));
        let unread: i64 = members.iter().map(|member| member.badge).sum();
        match unfolded || unread <= 0 {
            true => row,
            false => row.child(design::badge(
                SharedString::from(format!("badge-group:{group}")),
                unread.to_string(),
                ladder,
                theme.background,
                theme.foreground,
            )),
        }
    }

    fn level_rows(
        &self,
        mut column: Stateful<Div>,
        program: &str,
        folder: Option<&str>,
        depth: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let level = (program.to_owned(), folder.map(str::to_owned));
        let Some(fold) = self.lists.get(&level) else {
            return column;
        };
        for (at, row) in fold.rows.iter().enumerate() {
            match row {
                FolderRow::Item(listed) => {
                    column = column.child(self.entry_row(program, folder, at, listed, depth, cx));
                }
                FolderRow::Folder { path, title, own } => {
                    let row = self.folder_row(program, path, title, own.as_deref(), depth, cx);
                    column = column.child(row);
                    let unfolded =
                        (self.unfolded_folders).contains(&(program.to_owned(), path.clone()));
                    if unfolded {
                        let inside = Some(path.as_str());
                        column = self.level_rows(column, program, inside, depth + 1, cx);
                    }
                }
            }
        }
        match self.fold_end(program, folder, fold, depth, cx) {
            Some(end) => column.child(end),
            None => column,
        }
    }

    fn folder_row(
        &self,
        program: &str,
        path: &str,
        title: &str,
        own: Option<&str>,
        depth: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let id = level_id(program, Some(path));
        let unfolded = (self.unfolded_folders).contains(&(program.to_owned(), path.to_owned()));
        let (chevron, fold_name) = match unfolded {
            true => ("chevron-down", "Hide what it holds"),
            false => ("chevron-right", "Show what it holds"),
        };
        let row = design::row(SharedString::from(format!("folder-{id}")), ladder, &theme)
            .pl(indent(depth));
        let (folds_program, folds_path) = (program.to_owned(), path.to_owned());
        let folds =
            div()
                .id(SharedString::from(format!("fold-folder-{id}")))
                .cursor_pointer()
                .child(design::icon(chevron, ladder.icon_row))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.fold_folder(&folds_program, &folds_path, cx)
                }));
        let link = own.and_then(|own| self.listed_link(program, own));
        let (opens_program, opens_path) = (program.to_owned(), path.to_owned());
        let opens = div()
            .id(SharedString::from(format!("open-folder-{id}")))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| match &link {
                Some(link) => view.open(Some(link.clone()), cx),
                None => view.fold_folder(&opens_program, &opens_path, cx),
            }))
            .child(design::row_title(title.to_owned(), ladder, &theme));
        (row.child(pressable(folds, fold_name))).child(pressable(opens, title.to_owned()))
    }

    fn fold_end(
        &self,
        program: &str,
        folder: Option<&str>,
        fold: &Fold,
        depth: u32,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (words, more) = match &fold.state {
            FoldState::Asking => (LOADING.to_owned(), false),
            FoldState::Failed(why) | FoldState::Ended(why) => (why.clone(), false),
            FoldState::Shown if fold.more => (MORE.to_owned(), true),
            FoldState::Shown => return None,
        };
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let id = SharedString::from(format!("fold-end-{}", level_id(program, folder)));
        let row = design::row(id, ladder, &theme).pl(indent(depth));
        let row = row.child(design::row_caption(words, ladder, &theme));
        if !more {
            return Some(row);
        }
        let level: Level = (program.to_owned(), folder.map(str::to_owned));
        let asks_more = row
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.more(level.clone(), cx)));
        Some(pressable(asks_more, MORE))
    }

    fn entry_row(
        &self,
        program: &str,
        folder: Option<&str>,
        at: usize,
        listed: &ListRow,
        depth: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let link = self.listed_link(program, &listed.item);
        let opens = design::sidebar_row(
            SharedString::from(format!("entry-{}-{at}", level_id(program, folder))),
            false,
            ladder,
            &theme,
        )
        .pl(indent(depth))
        .cursor_pointer()
        .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)))
        .child(design::sidebar_title(listed.title.clone(), false, &theme).flex_1());
        pressable(opens, listed.title.clone())
    }
}

fn pressable(press: Stateful<Div>, name: impl Into<SharedString>) -> Stateful<Div> {
    press.role(view::Role::Button).aria_label(name).focusable()
}

fn indent(depth: u32) -> view::Rems {
    view::Rems(design::space::XL.0 * depth as f32)
}

enum Shelved<'a> {
    Program(&'a SlotRow),
    Group(&'a str, Vec<&'a SlotRow>),
}

fn shelved(row: &SlotRow) -> bool {
    row.program != sidebar::PROGRAM && row.group.as_deref() != Some(SETTINGS_GROUP)
}

fn shelf<'a>(rows: &[&'a SlotRow]) -> Vec<Shelved<'a>> {
    let mut shelf: Vec<Shelved<'a>> = Vec::new();
    for &row in rows {
        let Some(group) = row.group.as_deref() else {
            shelf.push(Shelved::Program(row));
            continue;
        };
        let held = shelf.iter_mut().find_map(|shelved| match shelved {
            Shelved::Group(name, members) if *name == group => Some(members),
            _ => None,
        });
        match held {
            Some(members) => members.push(row),
            None => shelf.push(Shelved::Group(group, vec![row])),
        }
    }
    shelf
}

fn level_id(program: &str, folder: Option<&str>) -> String {
    match folder {
        None => program.to_owned(),
        Some(path) => format!("{program}/{path}"),
    }
}

fn flat(listing: Listing) -> FolderListing {
    match listing {
        Listing::Page(page) => FolderListing::Page(FolderPage {
            rows: page.rows.into_iter().map(FolderRow::Item).collect(),
            more: page.more,
        }),
        Listing::Failed(why) => FolderListing::Failed(why),
        Listing::Unlisted => FolderListing::Unlisted,
        Listing::Gone => FolderListing::Gone,
    }
}

export_view!(Sidebar);
