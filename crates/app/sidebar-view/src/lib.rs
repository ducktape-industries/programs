//! The sidebar: Now on top, what others just did; Desk, the user's one list of starred items pinned
//! over what they opened and what they were told of; then Workspace, the network's one hierarchy and
//! the reader's direct rooms, or Resources, every program on the rail with its Ungrouped and list.
mod acts;
mod choices;
mod desk;
mod groups;
mod involved;
mod model;
mod notes;
mod notifier;
mod now;
mod phone;
mod read;
mod render;
mod resources;
mod shape;
#[cfg(test)]
mod tests;
mod tidy;
mod trails;
mod workspace;

pub use notifier::SidebarNotices;
view::export_notifier!(SidebarNotices);

use std::collections::{BTreeMap, BTreeSet};

use abi::BlobId;
use borsh::{BorshDeserialize, BorshSerialize};
use files_sealed::settings::Shared;
use hierarchy_contract::Child;
use notifications_contract::{Notice, PageRequest, PageResponse};
use serde::{Deserialize, Serialize};
use view::accounts::Accounts;
use view::design;
use view::host::unanswered;
use view::methods::{
    BlobManifest, CloseSlotItem, Creatables, Created, Endings, Findable, FolderAsk, FolderListing,
    FolderPage, FolderRow, HostRoute, HostSession, Hosted, ItemsOf, ListAsk, Listing, Method,
    SetSlotFindable, SlotCreate, SlotEndings, SlotFindable, SlotFolderList, SlotItem, SlotItemsOf,
    SlotList, SlotRail, SlotRow, SlotShowing, SlotTitles, SlotWindows, StoreChanges, TitleAsk,
    Titles, WatchSlotCreatables, WatchSlotDoorless, WatchSlotFolderListed, WatchSlotItemed,
    WatchSlotListed, WatchSlotRail, WatchSlotShowing, WatchSlotShowingFrom, WatchSlotTitled,
    WatchSlotUnread, WatchSlotWindows, refusal,
};
use view::prelude::*;
use view::store::Store;
use view::{Point, Task, TextField};

use groups::Way;
use model::{FOLLOWS_SHARED, Kept, KeptRow, NOTICED, OPEN, OpenItem, RETIRED, Rows, Writes};
use resources::{Line, Picked};
use shape::{Read, Shape};
use workspace::{Held, Holder, Landing, Moved};

#[derive(Default, Serialize, Deserialize)]
pub struct Sidebar {
    #[serde(skip)]
    rows: Rows,
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    opened: BTreeSet<Holder>,
    #[serde(default)]
    unfolded: BTreeSet<Node>,
    #[serde(skip)]
    picked: Option<Spot>,
    #[serde(skip)]
    menu: Option<Menu>,
    #[serde(skip)]
    naming: Option<Writing>,
    #[serde(skip)]
    loaded: bool,
    #[serde(skip)]
    early: Vec<(SlotShowing, bool)>,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    signer: Option<String>,
    #[serde(skip)]
    account: Option<u64>,
    #[serde(skip)]
    shared: Shared,
    #[serde(skip)]
    choices: Option<view::methods::Choices>,
    #[serde(skip)]
    shared_seat: Option<files_sealed::settings::Seat>,
    #[serde(skip)]
    reads: u64,
    #[serde(skip)]
    renames: Reread<BTreeMap<String, String>>,
    #[serde(skip)]
    windows: SlotWindows,
    #[serde(skip)]
    rail: SlotRail,
    #[serde(skip)]
    doorless: BTreeSet<String>,
    #[serde(skip)]
    pressed: BTreeMap<(String, String), read::Pressed>,
    #[serde(skip)]
    listed: BTreeSet<String>,
    #[serde(skip)]
    folder_listed: BTreeSet<String>,
    #[serde(skip)]
    titled: BTreeSet<String>,
    #[serde(skip)]
    item_asks: BTreeMap<String, (Vec<String>, [Task<()>; 2])>,
    #[serde(skip)]
    judging: BTreeMap<String, (Vec<String>, Task<()>)>,
    #[serde(skip)]
    followed: BTreeMap<Level, Fold>,
    #[serde(skip)]
    fits: u32,
    #[serde(default)]
    icons: Reread<BTreeMap<String, (String, Tint)>>,
    #[serde(skip)]
    icons_asked: BTreeSet<String>,
    #[serde(skip)]
    carrying: design::Carrying<String>,
    #[serde(skip)]
    moved: Vec<Moved>,
    #[serde(skip)]
    leaving: Option<(Holding, Landing)>,
    #[serde(skip)]
    on_desk: design::Arrivals<String>,
    #[serde(skip)]
    creatables: Creatables,
    #[serde(skip)]
    acts: view::acts::Acts,
    #[serde(skip)]
    opens_tagged: bool,
    #[serde(skip)]
    previewing: Option<Previewing>,
    #[serde(skip)]
    levels: BTreeMap<Holder, Held>,
    #[serde(skip)]
    refused: Option<String>,
    #[serde(default)]
    entry_titles: BTreeMap<(String, String), String>,
    #[serde(default)]
    ended: BTreeSet<(String, String)>,
    #[serde(skip)]
    notices: Reread<(Vec<Notice>, bool)>,
    #[serde(skip)]
    reading_head: bool,
    #[serde(skip)]
    received: Reread<Option<u64>>,
    #[serde(skip)]
    filing: Option<Task<()>>,
    #[serde(skip)]
    trails: Reread<trails::Answers>,
    #[serde(default)]
    desk_folded: bool,
    #[serde(skip)]
    desk_limit: u32,
    #[serde(default)]
    desk_height: Option<f32>,
    #[serde(skip)]
    desk_drawn: DeskDrawn,
    #[serde(skip)]
    desk_row: Pixels,
    #[serde(skip)]
    involved: involved::Involved,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    now: now::Now,
    #[serde(skip)]
    tidy: tidy::Tidy,
    #[serde(skip)]
    phone: phone::Phone,
}

#[derive(Clone, Copy, Default)]
struct DeskDrawn {
    now: Bounds<Pixels>,
    whole: Bounds<Pixels>,
    head: Bounds<Pixels>,
    modes: Bounds<Pixels>,
}

struct DeskSpan {
    from: f32,
    least: f32,
    most: f32,
}

const UNLISTED: &str = "This program keeps no list now.";
const GONE: &str = "Its list went away. It comes back when its program does.";
const LOADING: &str = "Loading";
const TRY_AGAIN: &str = "Try again";
const SETTINGS_GROUP: &str = "Settings";
const NAMING: &str = "folder-naming";
const LIST: &str = "sidebar-list";
const DESK: &str = "sidebar-desk";
const DESK_SHARE: f32 = 0.5;
const MENU: &str = "sidebar-menu";
const LOOK: u64 = 1;

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
pub(crate) enum Mode {
    #[default]
    #[serde(alias = "Linear")]
    Workspace,
    Resources,
}

impl Mode {
    const ALL: [Mode; 2] = [Mode::Workspace, Mode::Resources];
}

/// What unfolds in Resources: a rail group, a program's list, or what a program holds Ungrouped.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
pub(crate) enum Node {
    Shelf(String),
    Level(Level),
    Ungrouped(String),
}

/// A row the sidebar can pick, whichever way it shows: an item's row, a group's head on Desk, or a
/// line of Workspace or Resources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Row(String),
    Group(String),
    Shelf(String),
    Program(String),
    Folder(u64),
    Filed(String),
    Entry(String, String),
    Held(Holder),
    End(Level),
    Refused,
    Ungrouped(String),
}

/// A list that may go on past the rows it shows: Desk, a level of Workspace, or a program's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Longer {
    Desk,
    Held(Holder),
    Fold(Level),
}

impl Longer {
    fn mark(&self, asked: u32) -> String {
        match self {
            Longer::Desk => format!("more-desk-{asked}"),
            Longer::Held(holder) => format!("more-held-{holder:?}-{asked}"),
            Longer::Fold((program, _)) => format!("more-list-{program}-{asked}"),
        }
    }
}

/// The open menu: what it was opened on, where it shows once that is known, and its active item.
pub(crate) struct Menu {
    target: Target,
    at: Option<Point<Pixels>>,
    active: usize,
}

/// What a menu is opened on: a workspace folder (none for the + menu), an item's line, a row of
/// Desk, a group's head there, the groups a row of Desk may go in, a line let go out of a Personal
/// Workspace, or the agent Desk's Tidy asks (tidying once picked, or not).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Folder(Option<u64>),
    Item(Picked),
    Row(Picked),
    Group(String),
    Into { row: Picked, groups: Vec<String> },
    Leaving,
    Tidier { then_tidy: bool },
}

impl Target {
    fn label(&self) -> &'static str {
        match self {
            Target::Folder(Some(_)) => "Folder",
            Target::Folder(None) => "New",
            Target::Item(_) | Target::Row(_) => "Item",
            Target::Group(_) => "Group",
            Target::Into { .. } => "Put in a group",
            Target::Leaving => "Leave Personal Workspace",
            Target::Tidier { .. } => "Tidy with",
        }
    }

    fn list(&self) -> &'static str {
        match self {
            Target::Row(_) | Target::Group(_) | Target::Into { .. } => DESK,
            Target::Folder(_) | Target::Item(_) | Target::Leaving | Target::Tidier { .. } => LIST,
        }
    }
}

/// What a menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Offer {
    NewFolder,
    NewKept,
    New(usize),
    Rename,
    Describe,
    Delete,
    Desk,
    Star,
    File,
    Leave,
    Stay,
    Tidier(usize),
    Move(Way),
    Groups,
    NewGroup,
    Into(usize),
    Out,
}

/// What a name being written is for: a new folder under a folder or the top, a new Personal
/// Workspace at the top, a folder's new name or description, a Desk group's new name, or the group
/// a row of Desk starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    NewFolder(Option<u64>),
    NewKept,
    Rename(u64),
    Describe(u64),
    Group(String),
    NewGroup(String),
}

impl Naming {
    fn line(&self) -> Option<String> {
        match self {
            Naming::Rename(folder) | Naming::Describe(folder) => {
                Some(resources::folder_id(*folder))
            }
            Naming::Group(group) => Some(resources::desk_group_id(group)),
            Naming::NewFolder(_) | Naming::NewKept | Naming::NewGroup(_) => None,
        }
    }

    fn list(&self) -> &'static str {
        match self {
            Naming::Group(_) | Naming::NewGroup(_) => DESK,
            Naming::NewFolder(_) | Naming::NewKept | Naming::Rename(_) | Naming::Describe(_) => {
                LIST
            }
        }
    }
}

/// The name being written and the field it is written in.
pub(crate) struct Writing {
    naming: Naming,
    field: TextField,
}

impl Writing {
    fn new_in(&self, holder: &Holder) -> bool {
        match (&self.naming, holder) {
            (Naming::NewFolder(None), Holder::Top) => true,
            (Naming::NewKept, Holder::Top) => true,
            (Naming::NewFolder(Some(parent)), Holder::Folder(folder)) => parent == folder,
            _ => false,
        }
    }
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
/// first `limit` rows, of which the `answered` first were last answered, whether it holds more, and
/// the subscription that keeps them current.
#[derive(Default)]
struct Fold {
    rows: Vec<FolderRow>,
    more: bool,
    limit: u32,
    answered: u32,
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

/// What the pointer holds: one of the user's rows, a group of them by its head, a resource to file
/// in the workspace, or a workspace folder to move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Holding {
    Row(String),
    Group(String),
    Resource(String),
    Folder(u64),
}

impl Holding {
    fn child(&self) -> Option<Child> {
        match self {
            Holding::Row(_) | Holding::Group(_) => None,
            Holding::Resource(address) => Some(Child::Entry(address.clone())),
            Holding::Folder(folder) => Some(Child::Folder(*folder)),
        }
    }
}

/// A place a held row would land in: by a line of Desk, or one in the workspace.
#[derive(PartialEq)]
enum Onto {
    Desk(String, design::Lands),
    Land(Landing),
}

impl design::Carries for Sidebar {
    type Row = String;

    fn carrying(&self) -> &design::Carrying<String> {
        &self.carrying
    }

    fn carrying_mut(&mut self) -> &mut design::Carrying<String> {
        &mut self.carrying
    }

    fn carries(&self, row: &String) -> bool {
        self.holding(row).is_some() & self.named_in_place(row).is_none()
    }

    fn lands(
        &self,
        row: &String,
        over: &String,
        share_down: f32,
    ) -> Option<(String, design::Lands)> {
        let lands = match self.holding(row)? {
            Holding::Group(group) => return self.rows.group_lands(&group, over),
            Holding::Row(key) => match resources::desk_group(over) {
                Some(_) => {
                    let lands = workspace::lands_on_a_folder(share_down);
                    (!self.rows.open[&key].favourite).then_some(lands)
                }
                None => self.rows.lands(&key, over),
            },
            held => self.lands_in_the_tree(&held, over, share_down),
        };
        Some((over.clone(), lands?))
    }

    fn is_a_new_place(
        &self,
        row: &String,
        was: Option<&(String, design::Lands)>,
        to: &(String, design::Lands),
    ) -> bool {
        let place = |(over, lands): &(String, design::Lands)| self.new_place(row, over, *lands);
        let to = place(to);
        to.is_some() & (to != was.and_then(place))
    }

    fn let_go(
        &mut self,
        carried: design::LetGo<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_preview(cx);
        let Some(held) = self.holding(&carried.row) else {
            return;
        };
        let on_desk = match &held {
            Holding::Row(key) => Some(match resources::desk_group(&carried.over) {
                Some(group) => self.rows.placed_by_the_head(key, group, carried.lands),
                None => self.rows.placed(key, &carried.over),
            }),
            Holding::Group(group) => {
                let onto = self.rows.unit_of_line(&carried.over);
                onto.map(|onto| self.rows.group_placed(group, onto))
            }
            Holding::Resource(_) | Holding::Folder(_) => None,
        };
        if let Some(writes) = on_desk {
            self.write(writes, cx);
            return;
        }
        let over = self.line_of(&carried.over);
        let landing = over.and_then(|over| self.landing_on(&held, &over, carried.lands));
        let Some(landing) = landing else {
            return;
        };
        match self.leaves_kept(&held, &landing) {
            true => {
                self.leaving = Some((held, landing));
                self.open_menu(Target::Leaving, Some(carried.at), window, cx);
            }
            false => self.landed(held, landing, cx),
        }
    }
}

impl View for Sidebar {
    const NAME: &'static str = "Sidebar";
    const DESCRIPTION: &'static str = "What you opened and what was pushed to you.";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Link,
        Capability::Store,
        Capability::Program,
        Capability::Blob,
        Capability::Slot,
        Capability::Op,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(200.);
    const PLACES: &'static [view::Place] = phone::PLACES;

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        view::acts::Acts::start(cx, |view| &mut view.acts, Self::ran);
        cx.follow::<HostSession>((), |view, session, cx| {
            if let Ok(session) = session {
                let moved = !view.chain.is_empty() && view.chain != session.chain_id;
                view.chain.clone_from(&session.chain_id);
                if moved {
                    view.rows.heard_renames = false;
                    view.renames = Reread::default();
                    view.read_renames(cx);
                }
                view.seated(&session, cx);
                view.follow_now(cx);
                view.acts.moved();
                view.offer(cx);
                cx.notify();
            }
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.turn_to(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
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
                view.read_tidy(cx);
            }
            Err(refusal) => cx.log_refused("the slot's windows", &refusal),
        })
        .detach();
        self.read_renames(cx);
        self.follow_quickchat(cx);
        let hosted = cx.host().hosted();
        cx.land(
            async move { Ok::<_, Error>(hosted.await) },
            |view, hosted, cx| {
                let hosted = hosted.ok().flatten();
                view.follow_choices(hosted.as_ref(), cx);
                view.follow_showing(hosted, cx);
            },
        )
        .detach();
        cx.follow::<WatchSlotUnread>((), |view, unread, cx| match unread {
            Ok(unread) => {
                view.rows.heard_unread(&unread);
                view.settle_items(cx);
                view.settle(cx);
                view.walk_pressed(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the slot's unread items", &refused),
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
        cx.follow::<WatchSlotItemed>((), |view, itemed, cx| match itemed {
            Ok(itemed) => {
                view.rows.heard_itemed(itemed.programs);
                view.settle_items(cx);
                view.settle(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the slot's itemed programs", &refused),
        })
        .detach();
        cx.follow::<WatchSlotDoorless>((), |view, doorless, cx| match doorless {
            Ok(doorless) => {
                view.doorless = doorless.programs.into_iter().collect();
                cx.notify();
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the slot's doorless programs", &refused),
        })
        .detach();
        cx.follow::<WatchSlotRail>((), |view, rail, cx| match rail {
            Ok(rail) => {
                view.rail = rail;
                view.ask_icons(cx);
                view.follow_read_places(cx);
                view.follow_unfolded(cx);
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
        self.follow_workspace(cx);
    }
}

impl Sidebar {
    fn seated(&mut self, session: &view::methods::Session, cx: &mut Context<Self>) {
        let moved = (self.signer.as_ref()).is_some_and(|read| *read != session.signer);
        self.signer = Some(session.signer.clone());
        self.loaded &= !moved;
        self.share(files_sealed::settings::Seat::of(session), cx);
        if self.account != session.account {
            self.account = session.account;
            self.received = Reread::default();
            self.levels.remove(&Holder::Direct);
            self.follow_workspace(cx);
            self.follow_notices(cx);
        }
        if moved {
            self.shaped(Shape::default(), cx);
            self.read_store(cx);
        }
    }

    fn read_store(&mut self, cx: &mut Context<Self>) {
        self.reads += 1;
        let read = self.reads;
        let store = cx.store();
        cx.spawn(async move |this, cx| {
            let shape = Shape::read(&store).await;
            let kept: BTreeMap<String, OpenItem> = (kept_under::<KeptRow>(&store, OPEN).await)
                .into_iter()
                .map(|(key, row)| (key, row.into()))
                .collect();
            let noticed = store.get::<u64>(NOTICED).await.ok().flatten();
            let follows_shared = store.get::<bool>(FOLLOWS_SHARED).await.ok().flatten();
            for retired in RETIRED {
                for key in store.list(retired).await.unwrap_or_default() {
                    store.remove(&key);
                }
            }
            let _ = this.update(cx, |view, cx| {
                if view.reads != read {
                    return;
                }
                match shape {
                    Read::Kept(shape) => view.shaped(shape, cx),
                    Read::Nothing => view.shape().keep(&store),
                    Read::Refused => {}
                }
                view.open_shared(cx);
                view.offer_kept_rows(kept, cx);
                view.rows.noticed = noticed;
                view.rows.caught_up = false;
                view.rows.follows_shared = follows_shared.unwrap_or_default();
                view.loaded = true;
                view.settle_items(cx);
                view.settle(cx);
                view.ask_titles(cx);
                view.read_tidy(cx);
                view.offer_acts(cx);
            });
        })
        .detach();
    }

    fn read_renames(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.renames,
            |_, reading| {
                let host = reading.host();
                async move {
                    let (height, _, _) = host.query(programs_contract::ask::Roster).await?;
                    let renames = host.query(programs_contract::ask::Renames(height)).await?;
                    Ok(renames.into_iter().collect())
                }
            },
            Self::read_renames,
            Self::renames_landed,
        );
    }

    fn renames_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refused) = self.renames.failed().or(self.renames.refused()) {
            return cx.log_refused("the programs role's renames", refused);
        }
        if let Some(renames) = self.renames.ready().cloned() {
            self.rows.renames_heard(renames);
            self.settle_items(cx);
            self.settle(cx);
        }
    }

    fn reread(&mut self, key: String, cx: &mut Context<Self>) {
        let shown = self.account.map(notifier::shown_key);
        if shown.as_ref() == Some(&key) {
            return self.tell_received(cx);
        }
        Shared::reread(self, &key, cx);
        let store = cx.store();
        cx.spawn(async move |this, cx| {
            let kept = match key.as_str() {
                NOTICED => Kept::Noticed(store.get(NOTICED).await.ok().flatten()),
                _ => return,
            };
            let _ = this.update(cx, |view, cx| {
                view.rows.kept(kept);
                view.ask_titles(cx);
                view.settle_items(cx);
                view.offer(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.loaded {
            for (opened, looked) in std::mem::take(&mut self.early) {
                self.opened(opened, looked, cx);
            }
            self.follow_notices(cx);
        }
        self.follow_trails(cx);
        cx.notify();
    }

    fn follow_notices(&mut self, cx: &mut Context<Self>) {
        let reads_notices = self.loaded
            & self.rows.heard_renames
            & self.shared.settled()
            & self.account.is_some()
            & (model::filer(&self.windows) == Some(self.windows.here));
        if !reads_notices {
            self.notices = Reread::default();
            self.received = Reread::default();
            return;
        }
        self.follow_received(cx);
        let Some(ask) = self.notices_ask() else {
            return self.read_head(cx);
        };
        cx.stand(
            self,
            |view| &mut view.notices,
            ask,
            notice_page,
            Self::notices_landed,
        );
    }

    fn notices_ask(&self) -> Option<notifications_contract::ask::Notices> {
        Some(notifications_contract::ask::Notices {
            recipient: self.account?,
            after: self.rows.noticed?,
            page: PageRequest::default(),
        })
    }

    fn read_head(&mut self, cx: &mut Context<Self>) {
        if self.reading_head {
            return;
        }
        self.reading_head = true;
        let host = cx.host().clone();
        cx.land(
            async move { host.query(notifications_contract::ask::Head).await },
            |view, head, cx| {
                view.reading_head = false;
                match head {
                    Ok(head) => {
                        let writes = view.rows.started(head);
                        view.write(writes, cx);
                        view.rows.caught_up = true;
                        view.follow_shared_point(cx);
                    }
                    Err(refused) => cx.log_refused("the newest notice", &refused),
                }
            },
        )
        .detach();
    }

    fn notices_landed(&mut self, cx: &mut Context<Self>) {
        let Some((notices, last)) = self.notices.ready().cloned() else {
            return;
        };
        let catching_up = !self.rows.caught_up;
        let account = self.account;
        let read = notices.last().map(|notice| notice.change.seq);
        let raising: Vec<notifications_contract::Change> = (notices.into_iter())
            .filter(|notice| model::told_the_person(notice, catching_up))
            .map(|notice| notice.change)
            .collect();
        let host = cx.host().clone();
        let filing = cx.spawn(async move |this, cx| {
            let raising = match (catching_up, account) {
                (true, Some(account)) => {
                    let seqs = raising.iter().map(|change| change.seq).collect();
                    match notifier::standing(&host, account, seqs).await {
                        Ok(standing) => (raising.into_iter())
                            .filter(|change| standing.contains(&change.seq))
                            .collect(),
                        Err(failed) if unanswered(&failed) => {
                            host.log(format!(
                                "Sidebar: Desk keeps its place in the notices: {failed}"
                            ));
                            return;
                        }
                        Err(refused) => {
                            host.log(format!(
                                "Sidebar: Desk raised none of a page it caught up on: {refused}"
                            ));
                            Vec::new()
                        }
                    }
                }
                _ => raising,
            };
            let mut told = Vec::new();
            for change in &raising {
                match notifier::words_of(&host, change).await {
                    Ok(Some(words)) => told.extend(words.filed),
                    Ok(None) => {}
                    Err(failed) if unanswered(&failed) => {
                        host.log(format!(
                            "Sidebar: Desk keeps its place in the notices: {failed}"
                        ));
                        return;
                    }
                    Err(refused) => host.log(format!(
                        "Sidebar: Desk passed notice {}: {refused}",
                        change.seq
                    )),
                }
            }
            let _ = this.update(cx, |view, cx| {
                told.retain(|filed| !view.tidy_holds(filed));
                let writes = view.rows.noticed(&view.windows, read, &told);
                view.write(writes, cx);
                view.rows.caught_up |= last;
                view.follow_shared_point(cx);
            });
        });
        self.filing = Some(filing);
    }

    fn follow_received(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.received,
            notifications_contract::ask::Received { account },
            |received| received,
            Self::tell_received,
        );
    }

    fn tell_received(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        let store = cx.store();
        cx.spawn(async move |this, cx| {
            let shown = store.get::<u64>(&notifier::shown_key(account)).await;
            let Some(shown) = shown.ok().flatten() else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                let behind = view.account == Some(account)
                    && (view.received.ready()).is_some_and(|received| *received < Some(shown));
                if behind {
                    view.send_received(shown, cx);
                }
            });
        })
        .detach();
    }

    fn send_received(&mut self, through: u64, cx: &mut Context<Self>) {
        use view::methods::{Submit, Submitted};
        let op = notifications_contract::Op::Received { through };
        let sent = cx
            .host()
            .ask::<Submit<notifications_contract::Contract>>(op);
        cx.land(sent, |_, sent, cx| match sent {
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                cx.log_refused("telling the notices received", &refusal)
            }
            Ok(_) => {}
        })
        .detach();
    }

    fn write(&mut self, writes: Writes, cx: &mut Context<Self>) -> bool {
        self.write_with(writes, Vec::new(), cx)
    }

    fn write_with(
        &mut self,
        writes: Writes,
        more: Vec<(String, files_sealed::settings::Value)>,
        cx: &mut Context<Self>,
    ) -> bool {
        let nothing = writes.is_empty() & more.is_empty();
        if nothing | !self.loaded {
            return false;
        }
        let writes = self.rows.ending_folds(writes);
        let store = cx.store();
        for key in writes.dropped.iter().filter(|key| !key.starts_with(OPEN)) {
            store.remove(key);
        }
        if let Some(point) = writes.noticed {
            store.set(NOTICED, &point);
            self.rows.noticed = Some(point);
        }
        self.share_writes(&writes, more, cx);
        self.rows.apply(&writes);
        self.ask_titles(cx);
        self.settle_items(cx);
        self.offer(cx);
        self.follow_trails(cx);
        if writes.noticed.is_some() {
            self.follow_notices(cx);
        }
        cx.notify();
        true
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

    fn offer(&mut self, cx: &mut Context<Self>) {
        self.offer_findable(cx);
        self.offer_acts(cx);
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
        for ((program, _), fold) in &self.followed {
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
        for (program, item) in self.workspace_entries() {
            let title = self.entry_titles.get(&(program.clone(), item.clone()));
            let title = title.cloned().unwrap_or_else(|| item.clone());
            if let Some(link) = self.listed_link(&program, &item) {
                rows.push(Findable { title, link });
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

    fn look(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        match (self.mode, self.opens_tagged) {
            (Mode::Workspace, true) => {
                self.close_preview(cx);
                if let Some(link) = link {
                    cx.host().open_link_from(&link, LOOK);
                }
            }
            _ => self.open(link, cx),
        }
    }

    fn put_on_desk(&mut self, item: &Picked, cx: &mut Context<Self>) {
        let writes = self.rows.raised(&item.program, &item.item, &item.title);
        self.write(writes, cx);
    }

    fn star(&mut self, program: &str, item: &str, title: &str, cx: &mut Context<Self>) -> bool {
        let writes = self.rows.starred(program, item, title);
        self.write(writes, cx)
    }

    fn remove(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(item) = self.rows.open.get(key).cloned() else {
            return false;
        };
        let writes = self.rows.removed(key);
        let wrote = self.write(writes, cx);
        if wrote {
            self.close_item(item, cx);
        }
        wrote
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        let writes = self.rows.cleared();
        let closed: Vec<OpenItem> = (writes.dropped.iter())
            .filter_map(|key| self.rows.open.get(key).cloned())
            .collect();
        if !self.write(writes, cx) {
            return;
        }
        for item in closed {
            self.close_item(item, cx);
        }
    }

    fn close_item(&self, item: OpenItem, cx: &mut Context<Self>) {
        cx.host().notify::<CloseSlotItem>(SlotItem {
            program: item.program,
            item: item.item,
        });
    }

    fn fold_desk(&mut self, cx: &mut Context<Self>) {
        self.desk_folded = !self.desk_folded;
        shape::keep_desk_folded(&cx.store(), self.desk_folded);
        cx.notify();
    }

    fn fold_group(&mut self, group: &str, folded: bool, cx: &mut Context<Self>) -> bool {
        let writes = self.rows.group_folded(group, folded);
        let wrote = self.write(writes, cx);
        if wrote {
            self.carrying.rest();
        }
        wrote
    }

    fn desk_shows(&self) -> u32 {
        self.desk_limit.max(self.fits.max(1))
    }

    fn reach(&mut self, list: &Longer, asked: u32, cx: &mut Context<Self>) {
        let wanted = asked.saturating_add(self.fits.max(1));
        match list {
            Longer::Desk if self.desk_shows() < wanted => {
                self.desk_limit = wanted;
                cx.notify();
            }
            Longer::Desk => {}
            Longer::Held(holder) => {
                let shorter = (self.levels.get(holder)).is_some_and(|level| level.limit < wanted);
                if shorter {
                    self.stand_level(holder.clone(), wanted, cx);
                    cx.notify();
                }
            }
            Longer::Fold(level) => {
                let shorter = (self.followed.get(level)).filter(|fold| fold.limit < wanted);
                if let Some(by_level) = shorter.map(|fold| fold.by_level) {
                    self.follow_level(level.clone(), by_level, wanted, cx);
                }
            }
        }
    }

    fn desk_span(&self, column: Pixels) -> DeskSpan {
        let drawn = self.desk_drawn;
        let above = match self.now.shows() {
            true => drawn.now.size.height,
            false => Pixels::ZERO,
        };
        let below = drawn.modes.bottom() - drawn.whole.bottom();
        let most = f32::from(column - above - below);
        let from = (self.desk_height).unwrap_or(f32::from(drawn.whole.size.height));
        DeskSpan {
            from: from.min(most),
            least: f32::from(drawn.head.bottom() - drawn.whole.top() + self.desk_row),
            most,
        }
    }

    fn size_desk(&mut self, column: Pixels, moved: f32, store: &Store) {
        let span = self.desk_span(column);
        let height = (span.from + moved).min(span.most).max(span.least);
        self.desk_height = Some(height);
        shape::keep_desk_height(store, height);
    }

    fn opened(&mut self, opened: SlotShowing, looked: bool, cx: &mut Context<Self>) {
        if !self.loaded {
            self.early.push((opened, looked));
            return;
        }
        let writes = match looked {
            true => self.rows.looked(&opened),
            false => self.rows.opened(&opened),
        };
        self.write(writes, cx);
    }

    fn follow_showing(&mut self, hosted: Option<Hosted>, cx: &mut Context<Self>) {
        let kind = WatchSlotShowingFrom::KIND;
        self.opens_tagged = (hosted.as_ref()).is_some_and(|hosted| hosted.has(kind));
        let showing = match self.opens_tagged {
            true => cx.follow::<WatchSlotShowingFrom>((), |view, opened, cx| match opened {
                Ok(opened) => view.opened(opened.showing, opened.origin.is_some(), cx),
                Err(refusal) => cx.log_refused("the slot's openings", &refusal),
            }),
            false => cx.follow::<WatchSlotShowing>((), |view, opened, cx| match opened {
                Ok(opened) => view.opened(opened, false, cx),
                Err(refusal) => cx.log_refused("the slot's openings", &refusal),
            }),
        };
        showing.detach();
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
        let mut wanted: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let opened =
            (self.rows.open.values()).map(|item| (item.program.clone(), item.item.clone()));
        let named = (self.workspace_entries().into_iter()).chain(self.trail_entries());
        for (program, item) in opened.chain(named) {
            if self.titled.contains(&program) {
                wanted.entry(program).or_default().insert(item);
            }
        }
        let wanted: BTreeMap<String, Vec<String>> = (wanted.into_iter())
            .map(|(program, items)| (program, items.into_iter().collect()))
            .collect();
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

    fn settle_items(&mut self, cx: &mut Context<Self>) {
        let asked = self.rows.addresses_to_judge();
        self.rows.keep_told(&asked);
        let asked: BTreeMap<String, Vec<String>> = (asked.into_iter())
            .map(|(program, addresses)| (program, addresses.into_iter().collect()))
            .collect();
        (self.judging).retain(|program, (addresses, _)| asked.get(program) == Some(&*addresses));
        for (program, addresses) in asked {
            if self.judging.contains_key(&program) {
                continue;
            }
            let ask = TitleAsk {
                program: program.clone(),
                items: addresses.clone(),
            };
            let heard = program.clone();
            let judging = cx.follow::<SlotItemsOf>(ask, move |view, told, cx| {
                view.items_heard(&heard, told, cx)
            });
            self.judging.insert(program, (addresses, judging));
        }
        let folded = self.rows.folded();
        self.write(folded, cx);
    }

    fn items_heard(&mut self, program: &str, told: Result<ItemsOf, Error>, cx: &mut Context<Self>) {
        match told {
            Ok(told) => {
                self.rows.items_told(program, &told.rows);
                self.settle_items(cx);
                self.settle(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("a program's items", &refused),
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
                self.ended.retain(|(ended, _)| ended != program);
                for item in &endings.items {
                    self.ended.insert((program.to_owned(), item.clone()));
                }
                let writes = self.rows.ended(program, &endings.items);
                self.write(writes, cx);
                cx.notify();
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
                let asked = (self.item_asks.get(program))
                    .map_or(&[] as &[String], |(items, _)| items.as_slice());
                (self.entry_titles).retain(|(of, item), _| of != program || asked.contains(item));
                for row in &titles.rows {
                    let named = (program.to_owned(), row.item.clone());
                    self.entry_titles.insert(named, row.title.clone());
                }
                let writes = self.rows.titled(program, &titles.rows);
                self.write(writes, cx);
                self.hand_trails(cx);
                self.offer(cx);
                cx.notify();
            }
            Err(refused) => cx.log_refused("a program's titles", &refused),
        }
    }

    fn ask_icons(&mut self, cx: &mut Context<Self>) {
        let faceless: BTreeSet<String> = (self.rail.rows.iter())
            .filter(|row| row.face.is_none())
            .map(|row| row.program.clone())
            .filter(|program| program != sidebar_contract::PROGRAM)
            .collect();
        if faceless == self.icons_asked {
            return;
        }
        self.icons_asked = faceless;
        self.read_icons(cx);
    }

    fn read_icons(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.icons,
            |view, reading| icons_of(reading.host(), view.icons_asked.clone()),
            Self::read_icons,
            Self::icons_landed,
        );
    }

    fn icons_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refused) = self.icons.failed().or(self.icons.refused()) {
            cx.log_refused("the programs' icons", refused);
        }
    }

    fn drawn(&self, program: &str) -> render::Drawn {
        let told = (self.on_rail(program)).and_then(|row| row.face.as_ref());
        let (icon, tint) = match told {
            Some(face) => (face.icon.as_str(), face.tint),
            None => (self.icons.ready())
                .and_then(|icons| icons.get(program))
                .map_or(("", Tint::None), |(icon, tint)| (icon.as_str(), *tint)),
        };
        render::Drawn {
            icon: (!icon.is_empty()).then(|| icon.to_owned()),
            tint,
        }
    }

    fn on_rail(&self, program: &str) -> Option<&SlotRow> {
        (self.rail.rows.iter()).find(|row| row.program == program)
    }

    fn program_label(&self, program: &str) -> String {
        let row = self.on_rail(program);
        row.map_or_else(|| program.to_owned(), |row| row.label.clone())
    }

    fn icon(&self, program: &str) -> Option<String> {
        self.drawn(program).icon
    }

    fn pick_mode(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(mode) = Mode::ALL.get(index).copied() {
            self.set_mode(mode, cx);
        }
    }

    fn show_workspace(&mut self, cx: &mut Context<Self>) {
        self.phone.place = phone::Place::Workspace;
        self.set_mode(Mode::Workspace, cx);
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if mode == self.mode {
            return;
        }
        (self.mode, self.picked, self.menu) = (mode, None, None);
        self.carrying.rest();
        shape::keep_mode(&cx.store(), mode);
        self.follow_unfolded(cx);
        self.follow_workspace(cx);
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
                if let Some(item) = self.rows.open.get(key).cloned() {
                    self.read_notices(&item.program, &item.item, cx);
                }
                let link = (self.rows.open.get(key)).and_then(|item| self.item_link(item));
                self.open(link, cx);
            }
            Spot::Group(group) => {
                let folded = !self.rows.folded_groups.contains(group);
                self.fold_group(group, folded, cx);
            }
            Spot::Folder(folder) => self.toggle_held(Holder::Folder(*folder), cx),
            Spot::Filed(address) => {
                if let Some((program, item)) = workspace::resource(address) {
                    self.read_notices(&program, &item, cx);
                }
                let link = ducklink::on_chain(&self.chain, address);
                self.look(link, cx);
            }
            Spot::Held(holder) => self.stand_again(holder, cx),
            Spot::Program(program) if self.by_level(program).is_none() => {
                let link = self.link(program, &[]);
                self.open(link, cx);
            }
            Spot::Shelf(_) | Spot::Program(_) | Spot::Ungrouped(_) => {
                if let Some(node) = self.node_of(spot) {
                    self.toggle(node, cx);
                }
            }
            Spot::Entry(program, item) => {
                let link = self.listed_link(program, item);
                self.look(link, cx);
            }
            Spot::End(level) => self.follow_again(level, cx),
            Spot::Refused => self.refused = None,
        }
        cx.notify();
    }

    fn read_notices(&mut self, program: &str, item: &str, cx: &mut Context<Self>) {
        let key = (program.to_owned(), item.to_owned());
        self.pressed.entry(key.clone()).or_default();
        self.walk(key, cx);
    }

    fn walk_pressed(&mut self, cx: &mut Context<Self>) {
        let keys: Vec<(String, String)> = self.pressed.keys().cloned().collect();
        for key in keys {
            self.walk(key, cx);
        }
    }

    fn walk(&mut self, key: (String, String), cx: &mut Context<Self>) {
        let held = self.rows.unread_held(&key.0, &key.1);
        let involved = self.rows.involved_held(&key.0, &key.1);
        let Some(pressed) = self.pressed.get_mut(&key) else {
            return;
        };
        if pressed.walking {
            pressed.again = true;
            return;
        }
        let nothing_held = held.is_empty() & involved.is_empty();
        if nothing_held {
            self.pressed.remove(&key);
            return;
        }
        pressed.walking = true;
        pressed.again = false;
        let host = cx.host();
        let reading = async move { read::read_through(&host, held, involved).await };
        cx.land(reading, move |view, read, cx| view.walked(key, read, cx))
            .detach();
    }

    fn walked(
        &mut self,
        key: (String, String),
        read: Result<read::Walked, view::host::Error>,
        cx: &mut Context<Self>,
    ) {
        let waiting = match read {
            Ok(walked) => walked == read::Walked::Waiting,
            Err(refused) => {
                cx.log_refused("reading the pressed item's notices", &refused);
                false
            }
        };
        if !waiting {
            self.pressed.remove(&key);
            return;
        }
        let Some(pressed) = self.pressed.get_mut(&key) else {
            return;
        };
        pressed.walking = false;
        if std::mem::take(&mut pressed.again) {
            self.walk(key, cx);
        }
    }

    fn key_down(
        &mut self,
        event: &KeyDownEvent,
        spots: &[Spot],
        menus: &[Option<(String, Target)>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.picked_at(spots).unwrap_or(0);
        let Some(spot) = spots.get(at).cloned() else {
            return;
        };
        if design::asks_for_menu(&event.keystroke) {
            if let Some(Some((id, target))) = menus.get(at) {
                let at = (self.carrying.drawn(id)).map(|bounds| bounds.bottom_left());
                self.open_menu(target.clone(), at, window, cx);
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

    fn picked_at(&self, spots: &[Spot]) -> Option<usize> {
        let picked = self.picked.as_ref()?;
        spots.iter().position(|spot| spot == picked)
    }

    fn step_right(&mut self, spot: &Spot, next: Option<&Spot>, cx: &mut Context<Self>) {
        let opened = match (spot, self.node_of(spot), self.held_of(spot)) {
            (Spot::Group(group), ..) => Some(self.fold_group(group, false, cx)),
            (_, Some(node), _) => Some(self.fold_node(node, true, cx)),
            (_, None, Some(holder)) => Some(self.fold_held(holder, true, cx)),
            (_, None, None) => None,
        };
        if opened == Some(false) {
            let inside = next.filter(|next| self.parent_spot(next).as_ref() == Some(spot));
            if let Some(inside) = inside {
                self.picked = Some(inside.clone());
            }
        }
    }

    fn step_left(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        let node = (self.node_of(spot)).filter(|node| self.unfolded.contains(node));
        let holder = (self.held_of(spot)).filter(|holder| self.opened.contains(holder));
        let closed = match (spot, node, holder) {
            (Spot::Group(group), ..) => Some(self.fold_group(group, true, cx)),
            (_, Some(node), _) => Some(self.fold_node(node, false, cx)),
            (_, None, Some(holder)) => Some(self.fold_held(holder, false, cx)),
            (_, None, None) => None,
        };
        let parent = closed.is_none().then(|| self.parent_spot(spot)).flatten();
        if let Some(parent) = parent {
            self.picked = Some(parent);
        }
    }

    fn held_of(&self, spot: &Spot) -> Option<Holder> {
        match spot {
            Spot::Folder(folder) => Some(Holder::Folder(*folder)),
            Spot::Filed(address) => {
                let holds = (self.mode_lines().into_iter()).any(|(_, line)| {
                    matches!(line, Line::Filed { address: held, holds: true, .. } if held == *address)
                });
                holds.then(|| Holder::Entry(address.clone()))
            }
            _ => None,
        }
    }

    fn mode_lines(&self) -> Vec<(usize, Line)> {
        match self.mode {
            Mode::Workspace => self.workspace_lines(),
            Mode::Resources => self.resource_lines(),
        }
    }

    fn open_menu(
        &mut self,
        target: Target,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if at.is_some() {
            window.focus(MENU);
        }
        self.close_preview(cx);
        self.naming = None;
        self.menu = Some(Menu {
            target,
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
        self.leaving = None;
        if let Some(menu) = self.menu.take() {
            self.focus_list(menu.target.list(), window);
            cx.notify();
        }
    }

    fn focus_list(&self, list: &'static str, window: &mut Window) {
        let drawn = match list {
            DESK => !self.phone.held(),
            _ => self.draws_the_list(),
        };
        if drawn {
            window.focus(list);
        }
    }

    fn group_of(&self, row: &Picked) -> Option<&str> {
        let key = self.rows.key(&row.program, &row.item);
        self.rows.open.get(&key)?.shown_group()
    }

    fn offers(&self, menu: &Menu) -> Vec<Offer> {
        let item = match &menu.target {
            Target::Folder(folder) => {
                let kept = folder.is_none().then_some(Offer::NewKept);
                let made = (0..self.creatables.rows.len()).map(Offer::New);
                let mut offers: Vec<Offer> = (std::iter::once(Offer::NewFolder).chain(kept))
                    .chain(made)
                    .collect();
                if folder.is_some() {
                    offers.extend([Offer::Rename, Offer::Describe, Offer::Delete]);
                }
                return offers;
            }
            Target::Item(item) | Target::Row(item) => item,
            Target::Group(group) => {
                let moves = ([Way::Up, Way::Down].into_iter())
                    .filter(|way| self.rows.unit_beside(group, *way).is_some())
                    .map(Offer::Move);
                return (std::iter::once(Offer::Rename).chain(moves))
                    .chain([Offer::Delete])
                    .collect();
            }
            Target::Into { row, groups } => {
                let out = self.group_of(row).is_some().then_some(Offer::Out);
                return (std::iter::once(Offer::NewGroup))
                    .chain((0..groups.len()).map(Offer::Into))
                    .chain(out)
                    .collect();
            }
            Target::Leaving => return vec![Offer::Leave, Offer::Stay],
            Target::Tidier { .. } => {
                return (0..self.tidy.agents.len()).map(Offer::Tidier).collect();
            }
        };
        let held = (self.rows.open).contains_key(&self.rows.key(&item.program, &item.item));
        let desk = (!held).then_some(Offer::Desk);
        let files = self.ungrouped_here(item).then_some(Offer::File);
        let stands_loose = matches!(menu.target, Target::Row(_))
            & !self.rows.is_starred(&item.program, &item.item);
        let groups = stands_loose.then_some(Offer::Groups);
        (desk.into_iter().chain(groups).chain(files))
            .chain([Offer::Star])
            .collect()
    }

    fn run_offer(&mut self, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        let list = menu.target.list();
        match (offer, menu.target) {
            (Offer::NewFolder, Target::Folder(parent)) => {
                if let Some(parent) = parent {
                    self.fold_held(Holder::Folder(parent), true, cx);
                }
                self.show_workspace(cx);
                self.follow_workspace(cx);
                self.start_naming(Naming::NewFolder(parent), String::new(), window, cx);
            }
            (Offer::NewKept, Target::Folder(None)) => {
                self.show_workspace(cx);
                self.follow_workspace(cx);
                self.start_naming(Naming::NewKept, String::new(), window, cx);
            }
            (Offer::New(at), Target::Folder(folder)) => {
                self.create(at, folder, cx);
                self.focus_list(list, window);
            }
            (Offer::Rename, Target::Folder(Some(folder))) => {
                let name = self.folder_row(folder).map(|row| row.name.clone());
                let name = name.unwrap_or_default();
                self.start_naming(Naming::Rename(folder), name, window, cx);
            }
            (Offer::Describe, Target::Folder(Some(folder))) => {
                let said = self.folder_row(folder).map(|row| row.description.clone());
                let said = said.unwrap_or_default();
                self.start_naming(Naming::Describe(folder), said, window, cx);
            }
            (Offer::Delete, Target::Folder(Some(folder))) => {
                self.fold_held(Holder::Folder(folder), false, cx);
                self.send_op(hierarchy_contract::Op::DeleteFolder { folder }, cx);
                self.focus_list(list, window);
            }
            (Offer::Rename, Target::Group(group)) => {
                self.start_naming(Naming::Group(group.clone()), group, window, cx);
            }
            (Offer::Move(way), Target::Group(group)) => {
                if let Some(onto) = self.rows.unit_beside(&group, way) {
                    self.write(self.rows.group_placed(&group, onto), cx);
                }
                self.focus_list(list, window);
            }
            (Offer::Delete, Target::Group(group)) => {
                self.write(self.rows.regrouped(&group, None), cx);
                self.focus_list(list, window);
            }
            (Offer::Groups, Target::Row(row)) => {
                let groups = self.rows.groups();
                self.open_menu(Target::Into { row, groups }, menu.at, window, cx);
            }
            (Offer::NewGroup, Target::Into { row, .. }) => {
                let key = self.rows.key(&row.program, &row.item);
                self.start_naming(Naming::NewGroup(key), String::new(), window, cx);
            }
            (Offer::Into(at), Target::Into { row, groups }) => {
                let key = self.rows.key(&row.program, &row.item);
                if let Some(group) = groups.get(at) {
                    self.write(self.rows.put_in(&key, Some(group)), cx);
                }
                self.focus_list(list, window);
            }
            (Offer::Out, Target::Into { row, .. }) => {
                let key = self.rows.key(&row.program, &row.item);
                self.write(self.rows.put_in(&key, None), cx);
                self.focus_list(list, window);
            }
            (Offer::Desk, Target::Item(item) | Target::Row(item)) => {
                self.put_on_desk(&item, cx);
                self.focus_list(list, window);
            }
            (Offer::File, Target::Item(item) | Target::Row(item)) => {
                let filings = (workspace::address(&item.program, &item.item).into_iter())
                    .map(|address| hierarchy_contract::Filing {
                        address,
                        parent: hierarchy_contract::Parent::Top,
                        spot: hierarchy_contract::Spot::Last,
                    })
                    .collect();
                self.file(filings, cx);
                self.show_workspace(cx);
                self.focus_list(list, window);
            }
            (Offer::Star, Target::Item(item) | Target::Row(item)) => {
                self.star(&item.program, &item.item, &item.title, cx);
                self.focus_list(list, window);
            }
            (Offer::Leave, Target::Leaving) => {
                if let Some((held, landing)) = self.leaving.take() {
                    self.landed(held, landing, cx);
                }
                self.focus_list(list, window);
            }
            (Offer::Stay, Target::Leaving) => {
                self.leaving = None;
                self.focus_list(list, window);
            }
            (Offer::Tidier(at), Target::Tidier { then_tidy }) => {
                self.tidier_picked(at, then_tidy, cx);
                self.focus_list(list, window);
            }
            _ => {}
        }
        cx.notify();
    }

    fn folder_row(&self, folder: u64) -> Option<&hierarchy_contract::Folder> {
        let rows = self.levels.values().filter_map(Held::shown);
        rows.flat_map(|rows| rows.page.items.iter())
            .find_map(|row| match row {
                workspace::Row::Folder(row) if row.id == folder => Some(row),
                _ => None,
            })
    }

    fn create(&mut self, at: usize, folder: Option<u64>, cx: &mut Context<Self>) {
        let Some(creatable) = self.creatables.rows.get(at).cloned() else {
            return;
        };
        let program = creatable.program.clone();
        let asked = cx.host().ask::<SlotCreate>(creatable);
        cx.land(asked, move |view, created, cx| match created {
            Ok(Created::Made(item)) => view.made(&program, &item, folder, cx),
            Ok(Created::Cancelled) => {}
            Err(refused) => cx.log_refused("the slot's create", &refused),
        })
        .detach();
    }

    fn made(&mut self, program: &str, item: &str, folder: Option<u64>, cx: &mut Context<Self>) {
        let (Some(folder), Some(address)) = (folder, workspace::address(program, item)) else {
            return;
        };
        let filing = hierarchy_contract::Filing {
            address,
            parent: hierarchy_contract::Parent::Folder(folder),
            spot: hierarchy_contract::Spot::Last,
        };
        self.file(vec![filing], cx);
    }

    fn start_naming(
        &mut self,
        naming: Naming,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &naming {
            Naming::Rename(folder) | Naming::Describe(folder) => {
                self.picked = Some(Spot::Folder(*folder));
            }
            Naming::Group(group) => self.picked = Some(Spot::Group(group.clone())),
            Naming::NewFolder(_) | Naming::NewKept | Naming::NewGroup(_) => {}
        }
        self.naming = Some(Writing {
            naming,
            field: TextField::new(text),
        });
        self.settle_naming();
        window.focus(NAMING);
        cx.notify();
    }

    fn named(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(writing) = self.naming.take() else {
            return;
        };
        let text = writing.field.text();
        let list = writing.naming.list();
        let op = match writing.naming {
            Naming::Group(group) => {
                self.name_group(&text, |rows, name| rows.regrouped(&group, Some(name)), cx);
                self.focus_list(list, window);
                return;
            }
            Naming::NewGroup(row) => {
                self.name_group(&text, |rows, name| rows.put_in(&row, Some(name)), cx);
                self.focus_list(list, window);
                return;
            }
            Naming::NewFolder(parent) => hierarchy_contract::Op::CreateFolder {
                name: text,
                description: String::new(),
                parent,
                spot: hierarchy_contract::Spot::Last,
            },
            Naming::NewKept => hierarchy_contract::Op::CreateKept {
                name: text,
                description: String::new(),
                spot: hierarchy_contract::Spot::Last,
            },
            Naming::Rename(folder) => hierarchy_contract::Op::RenameFolder { folder, name: text },
            Naming::Describe(folder) => hierarchy_contract::Op::DescribeFolder {
                folder,
                description: text,
            },
        };
        self.send_op(op, cx);
        self.focus_list(list, window);
        cx.notify();
    }

    fn name_group(
        &mut self,
        written: &str,
        named: impl Fn(&Rows, &str) -> Writes,
        cx: &mut Context<Self>,
    ) {
        if let Some(name) = groups::group_name(written) {
            self.write(named(&self.rows, name), cx);
            self.picked = Some(Spot::Group(name.to_owned()));
        }
        cx.notify();
    }

    fn settle_naming(&mut self) {
        let unit = match self.naming.as_ref().map(|writing| &writing.naming) {
            Some(Naming::Group(group)) => self.rows.unit_of_group(group),
            Some(Naming::NewGroup(row)) => self.rows.unit_of_row(row),
            _ => return,
        };
        if unit.is_none() {
            self.naming = None;
        }
    }

    fn new_place(&self, row: &str, over: &str, lands: design::Lands) -> Option<Onto> {
        let held = self.holding(row)?;
        let Some(child) = held.child() else {
            return Some(Onto::Desk(over.to_owned(), lands));
        };
        let landing = self.landing_on(&held, &self.line_of(over)?, lands)?;
        let place = self.settled(&child, &landing);
        let stands_there = self.stands(&child).as_ref() == Some(&place);
        (!stands_there).then_some(Onto::Land(place))
    }

    fn holding(&self, id: &str) -> Option<Holding> {
        let group = resources::desk_group(id);
        match (self.rows.open.contains_key(id), group) {
            (true, _) => Some(Holding::Row(id.to_owned())),
            (false, Some(group)) => Some(Holding::Group(group.to_owned())),
            (false, None) => self.held_in_the_tree(id),
        }
    }

    fn line_of(&self, id: &str) -> Option<Line> {
        (self.mode_lines().into_iter())
            .map(|(_, line)| line)
            .find(|line| line.id() == id)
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

    fn node_of(&self, spot: &Spot) -> Option<Node> {
        match spot {
            Spot::Shelf(name) => Some(Node::Shelf(name.clone())),
            Spot::Ungrouped(program) => Some(Node::Ungrouped(program.clone())),
            Spot::Program(program) => {
                let lists = self.by_level(program).is_some();
                lists.then(|| Node::Level((program.clone(), None)))
            }
            _ => None,
        }
    }

    fn toggle(&mut self, node: Node, cx: &mut Context<Self>) {
        let unfolded = !self.unfolded.contains(&node);
        self.fold_node(node, unfolded, cx);
        cx.notify();
    }

    fn fold_node(&mut self, node: Node, unfolded: bool, cx: &mut Context<Self>) -> bool {
        let changed = match unfolded {
            true => self.unfolded.insert(node.clone()),
            false => self.unfolded.remove(&node),
        };
        if changed {
            self.carrying.rest();
            shape::keep_node(&cx.store(), &node, unfolded);
            self.follow_unfolded(cx);
        }
        changed
    }

    fn shaped(&mut self, shape: Shape, cx: &mut Context<Self>) {
        self.mode = self.phone.mode().unwrap_or(shape.mode);
        (self.opened, self.unfolded) = (shape.opened, shape.unfolded);
        (self.desk_folded, self.desk_height) = (shape.desk_folded, shape.desk_height);
        self.follow_unfolded(cx);
        self.follow_workspace(cx);
        cx.notify();
    }

    fn shape(&self) -> Shape {
        Shape {
            mode: self.mode,
            opened: self.opened.clone(),
            unfolded: self.unfolded.clone(),
            desk_folded: self.desk_folded,
            desk_height: self.desk_height,
        }
    }

    fn parent_spot(&self, spot: &Spot) -> Option<Spot> {
        if let Spot::Row(key) = spot {
            let group = self.rows.open.get(key)?.shown_group()?;
            return Some(Spot::Group(group.to_owned()));
        }
        let lines = self.mode_lines();
        let at = (lines.iter()).position(|(_, line)| spot_of(line).as_ref() == Some(spot))?;
        let depth = lines[at].0;
        (lines[..at].iter().rev())
            .find(|(above, _)| *above < depth)
            .and_then(|(_, line)| spot_of(line))
    }

    fn follow_unfolded(&mut self, cx: &mut Context<Self>) {
        let wanted: BTreeMap<Level, bool> = match self.mode {
            Mode::Resources => (self.resource_lines().into_iter())
                .filter_map(|(_, line)| self.followed_by(line))
                .collect(),
            Mode::Workspace => BTreeMap::new(),
        };
        let held = self.followed.len();
        self.followed.retain(|level, _| wanted.contains_key(level));
        if self.followed.len() != held {
            self.offer(cx);
        }
        for (level, by_level) in wanted {
            let kept = (self.followed.get(&level))
                .is_some_and(|fold| !fold.ended() & (fold.by_level == by_level));
            if !kept {
                self.follow_level(level, by_level, self.fits.max(1), cx);
            }
        }
        self.follow_workspace(cx);
    }

    fn followed_by(&self, line: Line) -> Option<(Level, bool)> {
        match line {
            Line::Program {
                program,
                unfolded: true,
                ..
            } => {
                let by_level = self.by_level(&program)?;
                Some(((program, None), by_level))
            }
            _ => None,
        }
    }

    fn refit(&mut self, cx: &mut Context<Self>) {
        let wider: Vec<(Level, bool)> = (self.followed.iter())
            .filter(|(_, fold)| fold.limit < self.fits)
            .map(|(level, fold)| (level.clone(), fold.by_level))
            .collect();
        for (level, by_level) in wider {
            self.follow_level(level, by_level, self.fits, cx);
        }
        self.follow_unfolded(cx);
    }

    fn follow_again(&mut self, level: &Level, cx: &mut Context<Self>) {
        let Some(fold) = self.followed.get(level) else {
            return;
        };
        let (limit, by_level) = (fold.limit, fold.by_level);
        self.follow_level(level.clone(), by_level, limit, cx);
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
        let fold = self.followed.entry(level).or_default();
        if fold.by_level != by_level {
            fold.rows.clear();
        }
        let asks_afresh = fold.rows.is_empty() || !matches!(fold.state, FoldState::Shown);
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
        let Some(fold) = self.followed.get_mut(level) else {
            return;
        };
        fold.state = match listing {
            Ok(FolderListing::Page(page)) => {
                (fold.rows, fold.more, fold.answered) = (page.rows, page.more, fold.limit);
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
        self.offer(cx);
        self.follow_unfolded(cx);
        cx.notify();
    }

    fn offered(&self) -> impl Iterator<Item = &SlotRow> {
        (self.rail.rows.iter()).filter(|row| shelved(row) & !self.doorless.contains(&row.program))
    }

    fn resource_lines(&self) -> Vec<(usize, Line)> {
        let mut lines = Vec::new();
        if let Some(refused) = &self.refused {
            lines.push((0, Line::Refused(refused.clone())));
        }
        if self.phone.held() {
            let entered = self.offered().find(|row| self.phone.entered(&row.program));
            if let Some(row) = entered {
                self.program_lines(row, 0, &mut lines);
            }
            return lines;
        }
        let mut shelves: Vec<&str> = Vec::new();
        for row in self.offered() {
            let Some(name) = row.group.as_deref() else {
                self.program_lines(row, 0, &mut lines);
                continue;
            };
            if shelves.contains(&name) {
                continue;
            }
            shelves.push(name);
            let unfolded = self.unfolded.contains(&Node::Shelf(name.to_owned()));
            lines.push((
                0,
                Line::Shelf {
                    name: name.to_owned(),
                    unfolded,
                },
            ));
            if !unfolded {
                continue;
            }
            let shelf = (self.offered()).filter(|row| row.group.as_deref() == Some(name));
            for row in shelf {
                self.program_lines(row, 1, &mut lines);
            }
        }
        lines
    }

    fn program_lines(&self, row: &SlotRow, depth: usize, lines: &mut Vec<(usize, Line)>) {
        let program = row.program.clone();
        let lists = self.by_level(&program).is_some();
        let level: Level = (program.clone(), None);
        let kept_unfolded = self.unfolded.contains(&Node::Level(level.clone()));
        let unfolded = lists & (kept_unfolded | self.phone.entered(&program));
        lines.push((
            depth,
            Line::Program {
                program: program.clone(),
                label: row.label.clone(),
                icon: self.icon(&program),
                lists,
                unfolded,
            },
        ));
        if unfolded {
            self.ungrouped_lines(&program, depth + 1, lines);
            self.level_lines(&level, depth + 1, lines);
        }
    }

    fn level_lines(&self, level: &Level, depth: usize, lines: &mut Vec<(usize, Line)>) {
        let (program, folder) = level;
        let icon = self.icon(program);
        let end = |words: String, failed: bool| Line::End {
            program: program.clone(),
            folder: folder.clone(),
            words,
            failed,
        };
        let Some(fold) = self.followed.get(level) else {
            lines.push((depth, end(UNLISTED.to_owned(), false)));
            return;
        };
        for row in &fold.rows {
            let (item, title) = match row {
                FolderRow::Item(listed) => (listed.item.clone(), listed.title.clone()),
                FolderRow::Folder { path, title, own } => {
                    (own.clone().unwrap_or(path.clone()), title.clone())
                }
            };
            let entry = Line::Entry {
                program: program.clone(),
                item,
                title,
                icon: icon.clone(),
            };
            lines.push((depth, entry));
        }
        let reads_more = fold.more & (fold.limit > fold.answered);
        let ends_in = match &fold.state {
            FoldState::Asking => Some(Line::Reading(format!("fold-end-{program}"))),
            FoldState::Failed(why) => Some(end(why.clone(), true)),
            FoldState::Ended(why) => Some(end(why.clone(), false)),
            FoldState::Shown if reads_more => Some(Line::Reading(format!("fold-end-{program}"))),
            FoldState::Shown if fold.more => Some(Line::More {
                list: Longer::Fold(level.clone()),
                asked: fold.answered,
            }),
            FoldState::Shown => None,
        };
        lines.extend(ends_in.map(|line| (depth, line)));
    }
}

fn spot_of(line: &Line) -> Option<Spot> {
    Some(match line {
        Line::Group { name, .. } => Spot::Group(name.clone()),
        Line::Shelf { name, .. } => Spot::Shelf(name.clone()),
        Line::Program { program, .. } => Spot::Program(program.clone()),
        Line::Folder { folder, .. } => Spot::Folder(*folder),
        Line::Filed { address, .. } => Spot::Filed(address.clone()),
        Line::Entry { program, item, .. } => Spot::Entry(program.clone(), item.clone()),
        Line::Held(holder, ..) => Spot::Held(holder.clone()),
        Line::Refused(_) => Spot::Refused,
        Line::Ungrouped { program, .. } => Spot::Ungrouped(program.clone()),
        Line::Head(..) | Line::Naming | Line::Reading(_) | Line::More { .. } => return None,
        Line::End {
            program, folder, ..
        } => Spot::End((program.clone(), folder.clone())),
    })
}

fn target_of(line: &Line) -> Option<Target> {
    match line {
        Line::Folder { folder, .. } => Some(Target::Folder(Some(*folder))),
        line => resources::picked(line).map(Target::Item),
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
    wanted: BTreeSet<String>,
) -> Result<BTreeMap<String, (String, Tint)>, Error> {
    let (_, running, views) = host.query(programs_contract::ask::Roster).await?;
    let codes: BTreeMap<String, BlobId> = (running.into_iter())
        .map(|entry| (entry.program, entry.code))
        .chain(views.into_iter().map(|view| (view.name, view.view)))
        .collect();
    let mut asks = Vec::new();
    for program in wanted {
        let ask = (codes.get(&program)).map(|code| host.ask::<BlobManifest>(blob_name(code)));
        asks.push((program, ask));
    }
    let mut icons = BTreeMap::new();
    for (program, ask) in asks {
        let manifested = match ask {
            Some(ask) => match ask.await {
                Err(unreached) if view::host::unreached(&unreached) => return Err(unreached),
                Err(refusal) => {
                    host.log(format!("Sidebar: {program}'s manifest: {refusal}"));
                    None
                }
                Ok(manifested) => manifested,
            },
            None => None,
        };
        let carried = manifested.and_then(|manifested| manifested.view);
        let manifest = carried.and_then(|carried| carried.manifest);
        icons.insert(
            program,
            (manifest.map(|manifest| (manifest.icon, manifest.tint))).unwrap_or_default(),
        );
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

fn notice_page(page: PageResponse<Notice>) -> (Vec<Notice>, bool) {
    (page.items, page.next.is_none())
}

fn shelved(row: &SlotRow) -> bool {
    row.program != sidebar_contract::PROGRAM && row.group.as_deref() != Some(SETTINGS_GROUP)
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
