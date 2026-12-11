//! The sidebar, three ways: Group, the user's opened and pushed items under the groups they made;
//! Linear, the same items as one list; Resources, every program on the rail and its list a level at
//! a time. Starred items lead each way. A row opens its item through the host.
mod model;
mod notifier;
mod render;
mod resources;
#[cfg(test)]
mod tests;

pub use notifier::SidebarNotices;
view::export_notifier!(SidebarNotices);

use std::collections::{BTreeMap, BTreeSet};

use abi::BlobId;
use borsh::BorshDeserialize;
use serde::{Deserialize, Serialize};
use view::design;
use view::methods::{
    BlobManifest, CloseSlotItem, Creatables, Created, Endings, Findable, FolderAsk, FolderListing,
    FolderPage, FolderRow, HostSession, ListAsk, Listing, SetSlotFindable, SlotCreate, SlotEndings,
    SlotFindable, SlotFolderList, SlotItem, SlotList, SlotRail, SlotRow, SlotShowing, SlotTitles,
    SlotUnread, SlotWindows, StoreChanges, TitleAsk, Titles, WatchSlotCreatables,
    WatchSlotFolderListed, WatchSlotListed, WatchSlotRail, WatchSlotShowing, WatchSlotTitled,
    WatchSlotUnread, WatchSlotWindows, refusal,
};
use view::prelude::*;
use view::store::Store;
use view::{Point, Task, TextField};

use model::{GROUP, Group, IN, Kept, OPEN, Onto, OpenItem, PUSHED, Placed, Rows, Section, Writes};
use resources::{Band, Glyph, Line, Stage};

#[derive(Default, Serialize, Deserialize)]
pub struct Sidebar {
    #[serde(skip)]
    rows: Rows,
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    folded: BTreeSet<u64>,
    #[serde(default)]
    stack: Vec<Stacked>,
    #[serde(skip)]
    picked: Option<Spot>,
    #[serde(skip)]
    menu: Option<Menu>,
    #[serde(skip)]
    naming: Option<Naming>,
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
    unread: Option<SlotUnread>,
    #[serde(skip)]
    listed: BTreeSet<String>,
    #[serde(skip)]
    folder_listed: BTreeSet<String>,
    #[serde(skip)]
    titled: BTreeSet<String>,
    #[serde(skip)]
    item_asks: BTreeMap<String, (Vec<String>, [Task<()>; 2])>,
    #[serde(skip)]
    followed: Option<(Level, Fold)>,
    #[serde(skip)]
    fits: u32,
    #[serde(skip)]
    icons: BTreeMap<String, Icon>,
    #[serde(skip)]
    drag: Option<Drag>,
    #[serde(skip)]
    drawn_rows: BTreeMap<String, Bounds<Pixels>>,
    #[serde(skip)]
    creatables: Creatables,
    #[serde(skip)]
    previewing: Option<Previewing>,
}

const UNLISTED: &str = "This program keeps no list now.";
const GONE: &str = "Its list went away. It comes back when its program does.";
const LOADING: &str = "Loading…";
const MORE: &str = "More";
const SETTINGS_GROUP: &str = "Settings";
const RESOURCES: &str = "Resources";
const NEW_GROUP: &str = "New group";
const NAMING: &str = "group-naming";
const LIST: &str = "sidebar-list";
const MENU: &str = "sidebar-menu";

/// Which of its three ways the sidebar shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Mode {
    #[default]
    Group,
    Linear,
    Resources,
}

impl Mode {
    const ALL: [Mode; 3] = [Mode::Group, Mode::Linear, Mode::Resources];
}

/// A level stacked in Resources and the row picked under it as it was entered, picked again as it
/// goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stacked {
    stage: Stage,
    left: Option<Spot>,
}

/// A row the sidebar can pick, whichever way it shows: an item's row, a group's head, or a line of
/// Resources.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Spot {
    Row(String),
    Group(u64),
    Shelf(String),
    Program(String),
    Own,
    Folder(String),
    Entry(String),
    End,
}

/// The open menu: the group it was opened on (none for the + menu), where it shows once that is
/// known, and its active item.
pub(crate) struct Menu {
    group: Option<u64>,
    at: Option<Point<Pixels>>,
    active: usize,
}

/// What a menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Offer {
    NewGroup,
    New(usize),
    Rename,
    Delete,
}

/// The group whose name is being written, and the field it is written in.
pub(crate) struct Naming {
    group: u64,
    field: TextField,
}

/// The row whose preview shows beside it, and what the preview shows.
pub(crate) struct Previewing {
    key: String,
    shown: Shown,
    _reading: Task<()>,
}

/// What a preview shows: its program is asked, its answer, or no answer it gave.
pub(crate) enum Shown {
    Reading,
    Read(view::preview::Preview),
    Unread,
}

/// A program, and the path of one of its folders or none for the top of its list.
type Level = (String, Option<String>);

/// The level of a program's list Resources shows on top, as its notifier answers it: a level at a
/// time (`slot.folder_list`), or the whole list flat (`slot.list`) where it answers only that; its
/// first `limit` rows, whether it holds more, and the subscription that keeps them current.
#[derive(Default)]
struct Fold {
    rows: Vec<FolderRow>,
    more: bool,
    limit: u32,
    by_level: bool,
    state: FoldState,
    follow: Option<Task<()>>,
}

/// `Failed` goes on as its notifier answers again; `Ended` is a list no notifier answers now,
/// followed again once `slot.listed` names its program.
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

/// A row held by the pointer, and where it would land if let go now.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Drag {
    key: String,
    onto: Option<Onto>,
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
        cx.follow::<WatchSlotUnread>((), |view, unread, cx| match unread {
            Ok(unread) => {
                view.rows.heard_unread(&unread);
                view.unread = Some(unread);
                view.settle(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the slot's unread items", &refused),
        })
        .detach();
        cx.follow::<WatchSlotListed>((), |view, listed, cx| match listed {
            Ok(listed) => {
                view.listed = listed.programs.into_iter().collect();
                view.follow_stage(cx);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the slot's listed programs", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotFolderListed>((), |view, listed, cx| match listed {
            Ok(listed) => {
                view.folder_listed = listed.programs.into_iter().collect();
                view.follow_stage(cx);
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
                view.follow_stage(cx);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the slot's rail", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotCreatables>((), |view, creatables, cx| match creatables {
            Ok(creatables) => {
                view.creatables = creatables;
                cx.notify();
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("what the slot's views make", &refused),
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
            let groups = kept_under::<Group>(&store, GROUP).await;
            let placed = kept_under::<Placed>(&store, IN).await;
            let _ = this.update(cx, |view, cx| {
                if view.reads != read {
                    return;
                }
                view.rows.open = open;
                view.rows.handled = handled;
                for (key, group) in groups {
                    view.rows.kept(&key, Kept::Group(Some(group)));
                }
                for (key, placed) in placed {
                    view.rows.kept(&key, Kept::Placed(Some(placed)));
                }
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
            let kept = match key.as_str() {
                key if key.starts_with(OPEN) => Kept::Open(store.get(key).await.ok().flatten()),
                key if key.starts_with(PUSHED) => {
                    Kept::Handled(store.get(key).await.ok().flatten())
                }
                key if key.starts_with(GROUP) => Kept::Group(store.get(key).await.ok().flatten()),
                key if key.starts_with(IN) => Kept::Placed(store.get(key).await.ok().flatten()),
                _ => return,
            };
            let _ = this.update(cx, |view, cx| {
                view.rows.kept(&key, kept);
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
            let listed = self.rows.settled(&self.windows, self.unread.as_ref());
            self.write(listed, cx);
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
        for (id, group) in &writes.groups {
            store.set(&model::group_key(*id), group);
        }
        for (key, placed) in &writes.placed {
            store.set(&model::in_key(key), placed);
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
        if let Some(((program, _), fold)) = &self.followed {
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

    fn open(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        self.close_preview(cx);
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

    fn preview(&mut self, key: &str, cx: &mut Context<Self>) {
        let already = (self.previewing.as_ref()).is_some_and(|previewing| previewing.key == key);
        if already {
            return;
        }
        let link = (self.rows.open.get(key)).and_then(|item| self.item_link(item));
        let Some(link) = link.and_then(|link| ducklink::Link::parse(&link).ok()) else {
            return self.close_preview(cx);
        };
        let host = cx.host().clone();
        let lines = u64::from(self.fits.max(1));
        let asked = key.to_owned();
        let read = async move { Ok::<_, Error>(view::preview::read(&host, &link, lines).await) };
        let reading = cx.land(read, move |view, read, cx| {
            let previewing = view.previewing.as_mut();
            let Some(previewing) = previewing.filter(|previewing| previewing.key == asked) else {
                return;
            };
            previewing.shown = read.ok().flatten().map_or(Shown::Unread, Shown::Read);
            cx.notify();
        });
        self.previewing = Some(Previewing {
            key: key.to_owned(),
            shown: Shown::Reading,
            _reading: reading,
        });
        cx.notify();
    }

    fn close_preview(&mut self, cx: &mut Context<Self>) {
        if self.previewing.take().is_some() {
            cx.notify();
        }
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

    fn icon(&self, program: &str) -> Option<String> {
        match self.icons.get(program) {
            Some(Icon::Drawn(icon)) if !icon.is_empty() => Some(icon.clone()),
            _ => None,
        }
    }

    fn pick_mode(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(mode) = Mode::ALL.get(index).copied() else {
            return;
        };
        if mode == self.mode {
            return;
        }
        (self.mode, self.picked, self.menu, self.drag) = (mode, None, None, None);
        self.follow_stage(cx);
        cx.notify();
    }

    fn pick(&mut self, spot: Spot, cx: &mut Context<Self>) {
        let previewed =
            (self.previewing.as_ref()).map(|previewing| Spot::Row(previewing.key.clone()));
        let leaves_the_preview = previewed.is_some_and(|previewed| previewed != spot);
        if leaves_the_preview {
            self.close_preview(cx);
        }
        if self.picked.as_ref() != Some(&spot) {
            self.picked = Some(spot);
            cx.notify();
        }
    }

    fn press(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        self.picked = Some(spot.clone());
        match spot {
            Spot::Row(key) => {
                let link = (self.rows.open.get(key)).and_then(|item| self.item_link(item));
                self.open(link, cx);
            }
            Spot::Group(id) => self.fold_group(*id, cx),
            Spot::Program(program) if self.by_level(program).is_none() => {
                let link = self.link(program, &[]);
                self.open(link, cx);
            }
            Spot::Shelf(_) | Spot::Program(_) | Spot::Folder(_) => self.step_in(spot, cx),
            Spot::Own => {
                let own = self
                    .top_level()
                    .and_then(|(program, own)| Some((program, own?)));
                let link = own.and_then(|(program, own)| self.listed_link(&program, &own));
                self.open(link, cx);
            }
            Spot::Entry(item) => {
                let program = self.top_level().map(|(program, _)| program);
                let link = program.and_then(|program| self.listed_link(&program, item));
                self.open(link, cx);
            }
            Spot::End => self.more(cx),
        }
        cx.notify();
    }

    fn key_down(
        &mut self,
        event: &KeyDownEvent,
        spots: &[Spot],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.picked_at(spots);
        let Some(spot) = spots.get(at).cloned() else {
            return;
        };
        if design::asks_for_menu(&event.keystroke) {
            if let Spot::Group(id) = &spot {
                self.open_menu(Some(*id), None, window, cx);
            }
            return;
        }
        if event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "right" => self.step_right(&spot, spots.get(at + 1), cx),
            "left" | "escape" => self.step_left(&spot, cx),
            _ => return,
        }
        cx.notify();
    }

    fn picked_at(&self, spots: &[Spot]) -> usize {
        let picked = self.picked.as_ref();
        (spots.iter())
            .position(|spot| Some(spot) == picked)
            .unwrap_or(0)
    }

    fn step_right(&mut self, spot: &Spot, next: Option<&Spot>, cx: &mut Context<Self>) {
        match (self.mode, spot) {
            (Mode::Group, Spot::Group(id)) => match self.folded.remove(id) {
                true => {}
                false => {
                    let inside = next.filter(|next| self.within(next, *id));
                    if let Some(inside) = inside {
                        self.picked = Some(inside.clone());
                    }
                }
            },
            (Mode::Resources, Spot::Shelf(_) | Spot::Folder(_)) => self.step_in(spot, cx),
            (Mode::Resources, Spot::Program(program)) if self.by_level(program).is_some() => {
                self.step_in(spot, cx)
            }
            _ => {}
        }
    }

    fn step_left(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        match (self.mode, spot) {
            (Mode::Group, Spot::Row(key)) => {
                if let Some(Section::Group(id)) = self.rows.section(key) {
                    self.picked = Some(Spot::Group(id));
                }
            }
            (Mode::Group, Spot::Group(id)) => match self.folded.contains(id) {
                false => {
                    self.folded.insert(*id);
                }
                true => {
                    let parent = (self.rows.groups.get(id)).and_then(|group| group.parent);
                    if let Some(parent) = parent {
                        self.picked = Some(Spot::Group(parent));
                    }
                }
            },
            (Mode::Resources, _) => {
                let depth = self.stack.len().saturating_sub(1);
                self.back_to(depth, cx);
            }
            _ => {}
        }
    }

    fn within(&self, spot: &Spot, id: u64) -> bool {
        let mut group = match spot {
            Spot::Row(key) => match self.rows.section(key) {
                Some(Section::Group(group)) => Some(group),
                _ => None,
            },
            Spot::Group(group) => (self.rows.groups.get(group)).and_then(|held| held.parent),
            _ => None,
        };
        while let Some(held) = group {
            if held == id {
                return true;
            }
            group = (self.rows.groups.get(&held)).and_then(|group| group.parent);
        }
        false
    }

    fn fold_group(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.folded.remove(&id) {
            self.folded.insert(id);
        }
        cx.notify();
    }

    fn open_menu(
        &mut self,
        group: Option<u64>,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if at.is_some() {
            window.focus(MENU);
        }
        self.naming = None;
        self.menu = Some(Menu {
            group,
            at,
            active: 0,
        });
        cx.notify();
    }

    fn place_menu(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        if menu.at.is_none() {
            menu.at = Some(bounds.bottom_left());
            window.focus(MENU);
            cx.notify();
        }
    }

    fn move_in_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu {
            menu.active = index;
            cx.notify();
        }
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            window.focus(LIST);
            cx.notify();
        }
    }

    fn offers(&self, menu: &Menu) -> Vec<Offer> {
        let made = (0..self.creatables.rows.len()).map(Offer::New);
        let mut offers: Vec<Offer> = std::iter::once(Offer::NewGroup).chain(made).collect();
        if menu.group.is_some() {
            offers.extend([Offer::Rename, Offer::Delete]);
        }
        offers
    }

    fn run_offer(&mut self, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        match (offer, menu.group) {
            (Offer::NewGroup, parent) => self.new_group(parent, window, cx),
            (Offer::New(at), group) => {
                self.create(at, group, cx);
                window.focus(LIST);
            }
            (Offer::Rename, Some(id)) => self.start_naming(id, window, cx),
            (Offer::Delete, Some(id)) => {
                let writes = self.rows.ungrouped(id);
                self.folded.remove(&id);
                self.write(writes, cx);
                window.focus(LIST);
            }
            (Offer::Rename | Offer::Delete, None) => {}
        }
        cx.notify();
    }

    fn new_group(&mut self, parent: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.rows.next_group();
        let writes = self.rows.grouped(id, NEW_GROUP, parent);
        self.write(writes, cx);
        if let Some(parent) = &parent {
            self.folded.remove(parent);
        }
        if self.mode != Mode::Group {
            self.pick_mode(0, cx);
        }
        self.start_naming(id, window, cx);
    }

    fn create(&mut self, at: usize, group: Option<u64>, cx: &mut Context<Self>) {
        let Some(creatable) = self.creatables.rows.get(at).cloned() else {
            return;
        };
        let program = creatable.program.clone();
        let asked = cx.host().ask::<SlotCreate>(creatable);
        cx.land(asked, move |view, created, cx| match created {
            Ok(Created::Made(item)) => view.made(model::open_key(&program, &item), group, cx),
            Ok(Created::Cancelled) => {}
            Err(refused) => cx.log_refused("the slot's create", &refused),
        })
        .detach();
    }

    fn made(&mut self, key: String, group: Option<u64>, cx: &mut Context<Self>) {
        let Some(group) = group else {
            return;
        };
        let writes = self.rows.made(&key, group);
        self.write(writes, cx);
    }

    fn start_naming(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(group) = self.rows.groups.get(&id) else {
            return;
        };
        self.naming = Some(Naming {
            group: id,
            field: TextField::new(group.name.clone()),
        });
        self.picked = Some(Spot::Group(id));
        window.focus(NAMING);
        cx.notify();
    }

    fn name_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.naming.take() else {
            return;
        };
        let writes = self.rows.renamed(naming.group, &naming.field.text());
        self.write(writes, cx);
        window.focus(LIST);
        cx.notify();
    }

    fn row_at(&self, at: Point<Pixels>, drawn: &[String]) -> Option<String> {
        let under = |key: &&String| {
            let bounds = self.drawn_rows.get(key.as_str());
            bounds.is_some_and(|bounds| bounds.contains(&at))
        };
        drawn.iter().find(under).cloned()
    }

    fn hold_row(&mut self, at: Point<Pixels>, drawn: &[String]) {
        let held = self
            .row_at(at, drawn)
            .filter(|key| self.rows.open.contains_key(key));
        self.drag = held.map(|key| Drag { key, onto: None });
    }

    fn drag_row(&mut self, at: Point<Pixels>, drawn: &[String], cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            return;
        };
        let Some(over) = self.row_at(at, drawn) else {
            return;
        };
        let over = match over.strip_prefix(GROUP) {
            Some(id) => match id.parse() {
                Ok(id) => Onto::Group(id),
                Err(_) => return,
            },
            None => Onto::Row(over),
        };
        let lands = match (self.mode, &over) {
            (Mode::Linear, Onto::Row(row)) => self.rows.shares_a_section(&drag.key, row),
            (Mode::Linear, Onto::Group(_)) => false,
            _ => self.rows.lands(&drag.key, &over),
        };
        let onto = lands.then_some(over);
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
        let writes = match (self.mode, &onto) {
            (Mode::Linear, Onto::Row(row)) => self.rows.placed(&drag.key, row),
            (Mode::Linear, Onto::Group(_)) => Writes::default(),
            _ => self.rows.placed_onto(&drag.key, &onto),
        };
        self.write(writes, cx);
    }

    fn put_down(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    fn landing(&self, key: &str) -> Option<bool> {
        let drag = self.drag.as_ref()?;
        if drag.onto != Some(Onto::Row(key.to_owned())) {
            return None;
        }
        let order: Vec<&String> = match self.mode {
            Mode::Linear => self.rows.shown().into_iter().map(|(key, _)| key).collect(),
            _ => {
                let sections = self.rows.sections();
                let grouped = sections.grouped.values().flatten();
                let rows = sections.starred.iter().chain(grouped).chain(&sections.open);
                rows.map(|(key, _)| *key).collect()
            }
        };
        let same_section = match self.mode {
            Mode::Linear => true,
            _ => self.rows.section(&drag.key) == self.rows.section(key),
        };
        let at = |wanted: &str| order.iter().position(|key| key.as_str() == wanted);
        Some(same_section & (at(&drag.key)? < at(key)?))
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

    fn top_level(&self) -> Option<(String, Option<String>)> {
        match &self.stack.last()?.stage {
            Stage::Level { program, own, .. } => Some((program.clone(), own.clone())),
            Stage::Shelf(_) => None,
        }
    }

    fn step_in(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        let stage = match spot {
            Spot::Shelf(name) => Some(Stage::Shelf(name.clone())),
            Spot::Program(program) => {
                let row = self.rail.rows.iter().find(|row| row.program == *program);
                let title = row.map_or_else(|| program.clone(), |row| row.label.clone());
                Some(Stage::Level {
                    program: program.clone(),
                    folder: None,
                    title,
                    own: None,
                })
            }
            Spot::Folder(path) => self.folder_stage(path),
            _ => None,
        };
        let Some(stage) = stage else {
            return;
        };
        let left = self.picked.take().or_else(|| Some(spot.clone()));
        self.stack.push(Stacked { stage, left });
        self.follow_stage(cx);
        cx.notify();
    }

    fn folder_stage(&self, wanted: &str) -> Option<Stage> {
        let ((program, _), fold) = self.followed.as_ref()?;
        fold.rows.iter().find_map(|row| match row {
            FolderRow::Folder { path, title, own } if path == wanted => Some(Stage::Level {
                program: program.clone(),
                folder: Some(path.clone()),
                title: title.clone(),
                own: own.clone(),
            }),
            _ => None,
        })
    }

    fn back_to(&mut self, depth: usize, cx: &mut Context<Self>) {
        let Some(left) = self.stack.get(depth).map(|stacked| stacked.left.clone()) else {
            return;
        };
        self.stack.truncate(depth);
        self.picked = left;
        self.follow_stage(cx);
        cx.notify();
    }

    fn follow_stage(&mut self, cx: &mut Context<Self>) {
        let wanted = match (self.mode, self.stack.last().map(|stacked| &stacked.stage)) {
            (
                Mode::Resources,
                Some(Stage::Level {
                    program, folder, ..
                }),
            ) => {
                let by_level = match folder {
                    Some(_) => self.folder_listed.contains(program).then_some(true),
                    None => self.by_level(program),
                };
                by_level.map(|by_level| ((program.clone(), folder.clone()), by_level))
            }
            _ => None,
        };
        let same = |level: &Level| (self.followed.as_ref()).is_some_and(|(at, _)| at == level);
        let kept = wanted.as_ref().is_some_and(|(level, _)| same(level));
        if !kept {
            let let_go = self.followed.take().is_some();
            if let_go {
                self.offer_findable(cx);
            }
        }
        let Some((level, by_level)) = wanted else {
            return;
        };
        let followed = (self.followed.as_ref())
            .is_some_and(|(_, fold)| !fold.ended() & (fold.by_level == by_level));
        if !followed {
            self.follow_level(level, by_level, self.fits.max(1), cx);
        }
    }

    fn refit(&mut self, cx: &mut Context<Self>) {
        let wider = (self.followed.as_ref())
            .filter(|(_, fold)| fold.limit < self.fits)
            .map(|(level, fold)| (level.clone(), fold.by_level));
        match wider {
            Some((level, by_level)) => self.follow_level(level, by_level, self.fits, cx),
            None => self.follow_stage(cx),
        }
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        let Some((level, fold)) = &self.followed else {
            return;
        };
        let (level, limit, by_level) = (level.clone(), fold.limit, fold.by_level);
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
        let another = (self.followed.as_ref()).is_none_or(|(at, _)| *at != level);
        if another {
            self.followed = Some((level, Fold::default()));
        }
        let Some((_, fold)) = self.followed.as_mut() else {
            return;
        };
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
        let Some((_, fold)) = self.followed.as_mut().filter(|(at, _)| at == level) else {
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
        self.offer_findable(cx);
        cx.notify();
    }

    fn resource_lines(&self) -> Vec<Line> {
        let stage = self.stack.last().map(|stacked| &stacked.stage);
        match stage {
            None => {
                let rows: Vec<&SlotRow> =
                    (self.rail.rows.iter()).filter(|row| shelved(row)).collect();
                let mut lines: Vec<Line> = Vec::new();
                for row in rows {
                    let line = match row.group.as_deref() {
                        Some(name) => Line::Shelf {
                            name: name.to_owned(),
                        },
                        None => self.program_line(row),
                    };
                    if !lines.contains(&line) {
                        lines.push(line);
                    }
                }
                lines
            }
            Some(Stage::Shelf(name)) => (self.rail.rows.iter())
                .filter(|row| shelved(row) & (row.group.as_deref() == Some(name.as_str())))
                .map(|row| self.program_line(row))
                .collect(),
            Some(Stage::Level { title, own, .. }) => {
                let mut lines: Vec<Line> = Vec::new();
                if own.is_some() {
                    lines.push(Line::Own {
                        title: title.clone(),
                    });
                }
                let Some((_, fold)) = &self.followed else {
                    lines.push(Line::End {
                        words: UNLISTED.to_owned(),
                        more: false,
                    });
                    return lines;
                };
                for row in &fold.rows {
                    lines.push(match row {
                        FolderRow::Item(listed) => Line::Entry {
                            item: listed.item.clone(),
                            title: listed.title.clone(),
                        },
                        FolderRow::Folder { path, title, .. } => Line::Folder {
                            path: path.clone(),
                            title: title.clone(),
                        },
                    });
                }
                let end = match &fold.state {
                    FoldState::Asking => Some((LOADING.to_owned(), false)),
                    FoldState::Failed(why) | FoldState::Ended(why) => Some((why.clone(), false)),
                    FoldState::Shown if fold.more => Some((MORE.to_owned(), true)),
                    FoldState::Shown => None,
                };
                lines.extend(end.map(|(words, more)| Line::End { words, more }));
                lines
            }
        }
    }

    fn program_line(&self, row: &SlotRow) -> Line {
        Line::Program {
            program: row.program.clone(),
            label: row.label.clone(),
            icon: self.icon(&row.program),
            lists: self.by_level(&row.program).is_some(),
        }
    }

    fn bands(&self) -> Vec<Band> {
        let Some((_, under)) = self.stack.split_last() else {
            return Vec::new();
        };
        let mut bands = vec![Band {
            title: RESOURCES.to_owned(),
            glyph: Glyph::Named("layers"),
        }];
        for stacked in under {
            bands.push(match &stacked.stage {
                Stage::Shelf(name) => Band {
                    title: name.clone(),
                    glyph: Glyph::Named("folder"),
                },
                Stage::Level {
                    program,
                    folder,
                    title,
                    ..
                } => {
                    let icon = folder.is_none().then(|| self.icon(program)).flatten();
                    Band {
                        title: title.clone(),
                        glyph: icon.map_or(Glyph::Named("folder"), Glyph::Drawn),
                    }
                }
            });
        }
        bands
    }

    fn level_id(&self) -> String {
        match self.stack.last().map(|stacked| &stacked.stage) {
            None => RESOURCES.to_lowercase(),
            Some(Stage::Shelf(name)) => format!("shelf-{name}"),
            Some(Stage::Level {
                program, folder, ..
            }) => match folder {
                None => program.clone(),
                Some(path) => format!("{program}/{path}"),
            },
        }
    }
}

fn spot_of(line: &Line) -> Spot {
    match line {
        Line::Shelf { name } => Spot::Shelf(name.clone()),
        Line::Program { program, .. } => Spot::Program(program.clone()),
        Line::Own { .. } => Spot::Own,
        Line::Folder { path, .. } => Spot::Folder(path.clone()),
        Line::Entry { item, .. } => Spot::Entry(item.clone()),
        Line::End { .. } => Spot::End,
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

fn shelved(row: &SlotRow) -> bool {
    row.program != sidebar::PROGRAM && row.group.as_deref() != Some(SETTINGS_GROUP)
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
