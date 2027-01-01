//! The sidebar: Now on top, what waits on the reader and Desk under it, then Workspace or Resources.
//! What the host, the network or the person does changes only what the sidebar holds; `settle` then
//! asks for what follows from that and tells the host what moved, before the draw, which only reads.

#[macro_use(as_is, say)]
extern crate view as _;

mod acts;
mod answering;
mod apps;
mod asking;
mod begins;
mod carried;
mod choices;
mod coming;
mod deleting;
mod desk;
mod errands;
mod find;
mod finding;
mod glances;
mod groups;
mod help;
mod involved;
mod lately;
mod lists;
mod local_titles;
mod made;
mod menu;
mod menu_bar;
mod model;
mod new_tab;
mod notes;
mod notices;
mod notifier;
mod now;
mod offered;
mod phone;
mod picks;
mod read;
mod recent;
mod render;
mod resources;
mod rows;
mod rows_shown;
mod said;
mod settled;
mod shape;
mod sharing;
mod slot;
#[cfg(test)]
mod tests;
mod tidy;
mod titles;
mod told;
mod trails;
mod waits;
mod words;
mod workspace;

pub use notifier::SidebarNotices;
view::export_notifier!(SidebarNotices);

use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use files_sealed::settings::{Seat, Shared};
use futures::future::join_all;
use futures::join;
use serde::{Deserialize, Serialize};
use view::accounts::Accounts;
use view::labels::{Glances, Labels, Things};
use view::methods::{
    Findable, HostRoute, HostSession, HostVisible, KeyState, Session, SetSlotFindable,
    SetSlotTrails, SlotFindable, SlotTrails, StoreChanges, WatchKey,
};
use view::prelude::*;
use view::stamped::Stamped;
use view::store::Store;
use view::{Task, design};

use apps::Apps;
use desk::{Desk, DeskDrawn, Previewing};
use finding::{Finder, Finds, Sought};
use lists::List;
use menu::Over;
use model::{FOLLOWS_SHARED, KeptRow, NOTICED, OPEN, OpenItem, RETIRED, names_an_app};
use notices::Notices;
use recent::Recent;
use settled::{Settled, Step};
use shape::{Read, Shape};
use slot::Slot;
use workspace::{Holder, Workspace};

#[derive(Default, Serialize, Deserialize)]
pub struct Sidebar {
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    opened: Stamped<BTreeSet<Holder>>,
    #[serde(default)]
    closed: Stamped<BTreeSet<Holder>>,
    #[serde(default)]
    unfolded: Stamped<BTreeSet<Node>>,
    #[serde(default)]
    desk_folded: bool,
    #[serde(default)]
    desk_height: Option<f32>,
    /// Whether something waited on the reader as this device drew it last.
    #[serde(default)]
    waited: bool,
    #[serde(default)]
    shape_is_read: bool,
    #[serde(default)]
    stood: Option<coming::Stood>,
    #[serde(default)]
    icons: Reread<BTreeMap<String, (String, Tint)>>,
    #[serde(skip)]
    known: Stamped<titles::Known>,
    #[serde(skip)]
    labels: Labels,
    #[serde(skip)]
    things: Things,
    #[serde(skip)]
    doubted: local_titles::Doubted,
    #[serde(skip)]
    written: Stamped<BTreeMap<titles::Id, String>>,
    #[serde(skip)]
    finder: Finder,
    #[serde(skip)]
    find: Option<find::Find>,
    /// What only an empty tab keeps: this view stands in one, and is none of the slot's.
    #[serde(default)]
    new_tab: Option<new_tab::NewTab>,
    #[serde(default)]
    reader: Reader,
    /// Whether no key opens here, so the workspace everyone shares is read and nobody arranges it.
    #[serde(skip)]
    only_reads: bool,
    #[serde(default)]
    whose: view::Whose,
    #[serde(default)]
    slot: Slot,
    #[serde(skip)]
    renames: Reread<BTreeMap<String, String>>,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(default)]
    shared: Shared,
    #[serde(skip)]
    shared_seat: Option<Seat>,
    #[serde(default)]
    desk: Desk,
    #[serde(skip)]
    desk_drawn: DeskDrawn,
    #[serde(skip)]
    notices: Notices,
    #[serde(skip)]
    begins: Reread<Vec<begins::Followed>>,
    #[serde(skip)]
    involved: involved::Involved,
    #[serde(skip)]
    pressed: BTreeMap<(String, String), read::Pressed>,
    #[serde(skip)]
    workspace: Workspace,
    #[serde(skip)]
    list: Stamped<List>,
    #[serde(default)]
    listers: Stamped<BTreeSet<String>>,
    #[serde(skip)]
    learning_who_lists: Option<Task<()>>,
    #[serde(skip)]
    trails: trails::Trails,
    #[serde(default)]
    now: now::Now,
    #[serde(default)]
    news: view::Seat,
    #[serde(default)]
    keeps_tasks: view::Seat,
    #[serde(default)]
    keeps_rooms: view::Seat,
    #[serde(skip)]
    waits: waits::Waits,
    #[serde(skip)]
    tidy: tidy::Tidy,
    #[serde(default)]
    phone: phone::Phone,
    #[serde(default)]
    recent: Recent,
    #[serde(skip)]
    front: lately::Front,
    #[serde(skip)]
    apps: Apps,
    #[serde(skip)]
    glances: Glances,
    #[serde(skip)]
    attended: Attended,
    #[serde(skip)]
    notes_in_sight: bool,
    #[serde(skip)]
    picked: Option<Spot>,
    #[serde(skip)]
    made: Stamped<Option<made::Made>>,
    #[serde(skip)]
    over: Over,
    #[serde(skip)]
    copy: menu::LinkCopy,
    #[serde(skip)]
    previewing: Option<Previewing>,
    #[serde(skip)]
    hand_at: Option<String>,
    #[serde(skip)]
    desk_holds_the_keys: bool,
    #[serde(skip)]
    carrying: design::Carrying<String>,
    #[serde(skip)]
    told: told::Told,
    #[serde(skip)]
    acts: view::acts::Acts,
    #[serde(skip)]
    handed: Handed,
    #[serde(skip)]
    settled: Settled,
}

/// Whom the sidebar reads for, as the session told it last: no signer until one was told.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Reader {
    chain: String,
    signer: Option<String>,
    account: Option<u64>,
}

impl Reader {
    fn of(session: Session) -> Reader {
        Reader {
            chain: session.chain_id,
            signer: Some(session.signer),
            account: session.account,
        }
    }

    fn whom(&self) -> (String, Option<u64>) {
        (self.chain.clone(), self.account)
    }

    // A device keeps one Desk for each account and one for a key with none, so an account told again
    // is another reader of it too.
    fn is_followed_by_another(&self, next: &Reader, had_an_account: bool) -> bool {
        let another_key = (&self.chain, &self.signer) != (&next.chain, &next.signer);
        let another_account = had_an_account & (self.account != next.account);
        self.signer.is_some() & (another_key | another_account)
    }
}

/// How the person is at the sidebar, as the host told it last.
#[derive(Clone, Copy, Default)]
struct Attended {
    on_screen: bool,
    pointed_at: bool,
    /// Nothing of the sidebar is painted. Off screen it may still be, in a window behind another.
    is_undrawn: bool,
}

/// Something the sidebar lists, by the name it goes by there and the link that opens it.
struct Listed {
    title: String,
    program: String,
    link: String,
}

impl Finds for Sidebar {
    fn finder(&mut self) -> &mut Finder {
        &mut self.finder
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }
}

/// What the host was handed last, so only what moved is handed again.
#[derive(Default)]
struct Handed {
    findable: Option<SlotFindable>,
    trails: Option<SlotTrails>,
}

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

/// What unfolds in Resources: a rail group, or what a program holds Ungrouped in its list.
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
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(crate) enum Node {
    Shelf(String) = 0,
    Ungrouped(String) = 2,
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
    End(String),
    Refused,
    Ungrouped(String),
}

/// A list that may go on past the rows it shows: Desk, a level of Workspace, or a program's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Longer {
    Desk,
    Held(Holder),
    List(String),
}

impl Longer {
    fn mark(&self, asked: u32) -> String {
        match self {
            Longer::Desk => format!("more-desk-{asked}"),
            Longer::Held(holder) => format!("more-held-{holder:?}-{asked}"),
            Longer::List(program) => format!("more-list-{program}-{asked}"),
        }
    }
}

impl View for Sidebar {
    const NAME: &'static str = crate::sentences::sidebar.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Link,
        Capability::Clipboard,
        Capability::Store,
        Capability::Program,
        Capability::Blob,
        Capability::Slot,
        Capability::Op,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(200.);
    const PLACES: &'static [view::Place] = phone::PLACES;
    const NOTICES: &'static str = "@ducktape-industries/notices";
    const OVER_ALL: &'static str = "@ducktape-industries/quickchat";
    const SPOTS: &'static [(view::Spot, &'static str)] = &[(view::Spot::NewTab, new_tab::ROUTE)];
    const HELP: &'static [view::HelpSection] = help::SECTIONS;

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        view::acts::Acts::start(cx, |view| &mut view.acts, Self::ran);
        // first, as it says whether this is the sidebar or an empty tab, which asks for less
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.turn_to(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| {
            if let Ok(session) = session {
                view.seated(session, cx);
            }
        })
        .detach();
        cx.follow::<WatchKey>((), |view, key, cx| match key {
            Ok(key) => {
                view.only_reads = key == KeyState::Absent;
                cx.notify();
            }
            Err(refusal) => cx.log_refused("this device's key", &refusal),
        })
        .detach();
        cx.follow::<HostVisible>((), |view, on_screen, cx| match on_screen {
            Ok(on_screen) => view.told_on_screen(on_screen, cx),
            Err(refusal) => cx.log_refused("whether the sidebar is on screen", &refusal),
        })
        .detach();
        cx.observe_drawn(|view, is_drawn, cx| {
            view.attended.is_undrawn = !is_drawn;
            if view.new_tab.is_some() {
                return;
            }
            view.settle_waits(cx);
            view.once_moved(Step::Made, Self::settle_made, cx);
        })
        .detach();
        cx.follow::<StoreChanges>((), |view, key, cx| {
            if let Ok(key) = key {
                view.reread(key, cx);
            }
        })
        .detach();
        self.follow_slot(cx);
        self.read_renames(cx);
        self.follow_who_takes_questions(cx);
        self.follow_who_keeps_what_ends(cx);
        self.follow_who_tells_the_newest(cx);
        self.read_store(cx);
        cx.observe_self(|view, window, cx| match view.new_tab.is_some() {
            true => view.settle_new_tab(window, cx),
            false => view.settle(cx),
        })
        .detach();
        if self.reader.signer.is_some() {
            self.go_on(cx);
        }
    }
}

impl Sidebar {
    /// New code draws what the code before it drew, before the host or the store has told it anything:
    /// it holds what those told last, and asks again what follows from that.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        if self.new_tab.is_some() {
            return self.read_icons(cx);
        }
        self.take_shared_rows();
        self.desk.rows.mark_unread();
        self.read_icons(cx);
        self.go_on_with_now(cx);
        cx.notify();
    }

    /// No pointer is over the sidebar and nothing is open there, so what stands in it may move.
    pub(crate) fn is_left_alone(&self) -> bool {
        !self.attended.pointed_at & matches!(self.over, Over::Nothing)
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        self.tell_place(cx);
        self.take_openings(cx);
        self.settle_lately(cx);
        self.once_moved(Step::Judging, Self::settle_rows_by_what_was_said, cx);
        self.settle_naming(cx);
        self.settle_ask();
        self.settle_notes();
        self.settle_now(cx);
        self.settle_waits(cx);
        self.settle_desk(cx);
        self.settle_apps();
        self.settle_tidys_line(cx);
        self.settle_pull();
        self.once_moved(Step::Lists, Self::settle_list, cx);
        self.once_moved(Step::Workspace, Self::follow_workspace, cx);
        self.once_moved(Step::Made, Self::settle_made, cx);
        self.once_moved(Step::Trails, Self::follow_trails, cx);
        self.once_moved(Step::ReadPlaces, Self::follow_read_places, cx);
        self.once_moved(Step::RowsShown, Self::follow_rows_shown, cx);
        self.once_moved(Step::Things, Self::ask_of_things, cx);
        self.once_moved(Step::Labels, Self::ask_labels_of_what_no_program_titles, cx);
        self.once_moved(Step::Known, Self::remember_what_workspace_was_told, cx);
        self.once_moved(Step::Stood, Self::remember_what_desk_stood_as, cx);
        self.follow_glances(cx);
        self.begin_desk(cx);
        self.follow_notices(cx);
        self.follow_waits(cx);
        self.read_tidy(cx);
        self.follow_tidiers(cx);
        self.walk_pressed(cx);
        self.settle_finding(cx);
        self.once_moved(Step::Findable, Self::offer_findable, cx);
        self.once_moved(Step::Strips, Self::offer_trails, cx);
        self.once_moved(Step::Acts, Self::offer_acts, cx);
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let had_an_account = self.whose.account().is_some();
        let somebody_else = self.whose.changes(&session);
        let seat = Seat::of(&session);
        let next = Reader::of(session);
        let another = self.reader.is_followed_by_another(&next, had_an_account);
        let another_network = another & (self.reader.chain != next.chain);
        if another {
            self.begin_again(another_network);
        }
        if somebody_else {
            self.over = Over::default();
            self.copy = menu::LinkCopy::default();
            *self.made = None;
            self.workspace = Workspace::default();
            self.glances = Glances::default();
            self.labels = Labels::default();
            self.waits = waits::Waits::default();
        }
        if self.reader.whom() != next.whom() {
            self.ask_of_things_anew();
        }
        self.reader = next;
        if another_network {
            self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
            self.read_renames(cx);
            self.follow_who_takes_questions(cx);
            self.follow_who_keeps_what_ends(cx);
            self.follow_who_tells_the_newest(cx);
            self.read_icons(cx);
        }
        self.share(seat, cx);
        if another {
            self.read_store(cx);
        }
        if self.new_tab.is_none() {
            self.follow_now(cx);
        }
        self.acts.moved();
        self.settled = Settled::default();
        cx.notify();
    }

    fn begin_again(&mut self, on_another_network: bool) {
        let before = std::mem::take(self);
        let phone = before.phone.at_its_place();
        let nobody_read_it = before.reader.signer.as_deref() == Some("");
        *self = Sidebar {
            mode: phone.mode().unwrap_or_default(),
            phone,
            new_tab: before.new_tab.map(new_tab::NewTab::begun_again),
            attended: before.attended,
            slot: before.slot,
            shared: before.shared,
            desk: before.desk.begun_again(nobody_read_it),
            desk_drawn: before.desk_drawn,
            carrying: before.carrying,
            acts: before.acts,
            whose: before.whose,
            only_reads: before.only_reads,
            over: before.over,
            copy: before.copy,
            workspace: before.workspace.begun_again(),
            ..Sidebar::default()
        };
        self.carrying.rest();
        if on_another_network {
            return;
        }
        self.accounts = before.accounts;
        self.icons = before.icons;
        self.listers = before.listers;
        self.renames = before.renames;
        self.tidy.questions = before.tidy.questions;
        self.keeps_tasks = before.keeps_tasks;
        self.keeps_rooms = before.keeps_rooms;
        self.news = before.news;
        if let Some(renames) = self.renames.ready().cloned() {
            self.desk.rows.renames_heard(renames);
        }
    }

    fn read_store(&mut self, cx: &mut Context<Self>) {
        self.desk.loaded = false;
        let store = cx.store();
        let reading = cx.spawn(async move |this, cx| {
            let (shape, rows, noticed, follows_shared) = join!(
                Shape::read(&store),
                kept_under::<KeptRow>(&store, OPEN),
                kept::<u64>(&store, NOTICED),
                kept::<bool>(&store, FOLLOWS_SHARED),
            );
            let rows = rows.into_iter().map(|(key, row)| (key, row.into()));
            let rows: BTreeMap<String, OpenItem> = rows.collect();
            let _ = this.update(cx, |view, cx| {
                match shape {
                    Read::Kept(shape) => view.shaped(shape),
                    Read::Nothing if view.new_tab.is_none() => view.shape().keep(&store),
                    Read::Nothing | Read::Refused => {}
                }
                view.shape_is_read = true;
                if view.new_tab.is_some() {
                    return cx.notify();
                }
                view.open_shared(cx);
                view.offer_kept_rows(rows, cx);
                view.desk.rows.noticed = noticed;
                view.desk.rows.caught_up = false;
                view.desk.rows.follows_shared = follows_shared.unwrap_or_default();
                view.desk.loaded = true;
                cx.notify();
            });
            for retired in RETIRED {
                for key in store.list(retired).await.unwrap_or_default() {
                    store.remove(&key);
                }
            }
        });
        self.desk.reading = Some(reading);
    }

    fn reread(&mut self, key: String, cx: &mut Context<Self>) {
        if self.new_tab.is_some() {
            return self.lately_written(&key, cx);
        }
        let shown = self.reader.account.map(notifier::shown_key);
        if shown.as_ref() == Some(&key) {
            return self.tell_received(cx);
        }
        if key != NOTICED {
            return;
        }
        let store = cx.store();
        let point = async move { Ok::<_, Error>(kept::<u64>(&store, NOTICED).await) };
        self.desk.reading_point = Some(cx.land(point, |view, point, cx| {
            let point = point.ok().flatten();
            if view.desk.rows.noticed != point {
                view.desk.rows.noticed = point;
                cx.notify();
            }
        }));
    }

    fn read_renames(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.renames,
            |_, reading| {
                let host = reading.host();
                async move {
                    let (height, _, _) = host.query(programs_role::ask::Roster).await?;
                    let renames = host.query(programs_role::ask::Renames(height)).await?;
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
            self.desk.rows.renames_heard(renames);
            cx.notify();
        }
    }

    fn offer_findable(&mut self, cx: &mut Context<Self>) {
        let findable = self.findable();
        if self.handed.findable.as_ref() != Some(&findable) {
            cx.host().notify::<SetSlotFindable>(findable.clone());
            self.handed.findable = Some(findable);
        }
    }

    fn offer_trails(&mut self, cx: &mut Context<Self>) {
        let trails = self.trails_read();
        if self.handed.trails.as_ref() != Some(&trails) {
            cx.host().notify::<SetSlotTrails>(trails.clone());
            self.handed.trails = Some(trails);
        }
    }

    fn settle_finding(&mut self, cx: &mut Context<Self>) {
        let looked_for = self.find.as_ref().map(find::Find::sought);
        if self.slot.asks_finders | looked_for.is_some() {
            self.finder.learn(cx);
        }
        let sought = Sought {
            chain: self.reader.chain.clone(),
            account: self.reader.account,
            text: looked_for.unwrap_or_default(),
        };
        finding::look_for(self, sought, cx);
        self.settle_find();
    }

    fn findable(&self) -> SlotFindable {
        let is_asked = |program: &str| self.slot.asks_finders & self.finder.asks(program);
        let rows = self.listed_unless(is_asked).into_iter();
        let rows = rows.map(|Listed { title, link, .. }| Findable { title, link });
        SlotFindable {
            rows: rows.collect(),
        }
    }

    fn listed_unless(&self, is_asked: impl Fn(&str) -> bool) -> Vec<Listed> {
        let of_a_row = |title: String, program: &str, item: &str| {
            let is_found_there = is_asked(program) & !self.is_found_nowhere_else(program, item);
            let is_offered = !names_an_app(item) & !is_found_there;
            is_offered.then(|| (title, program.to_owned(), item.to_owned()))
        };
        let desk = (self.desk.rows.shown().into_iter())
            .filter_map(|(_, row)| of_a_row(self.row_called(row)?, &row.program, &row.item));
        let list = (self.list.things())
            .filter(|(program, thing)| !(is_asked(program) & thing.is_found))
            .map(|(program, thing)| {
                let title = self.title_shown(program, thing);
                (title, program.clone(), thing.path.join("/"))
            });
        let entries = (self.workspace_entries().into_iter()).filter_map(|(program, item)| {
            let title = self.entry_title(&program, &item).name()?;
            of_a_row(title, &program, &item)
        });
        let lately = (self.lately().into_iter())
            .filter_map(|left| of_a_row(left.title, &left.program, &left.item));
        (desk.chain(list).chain(entries).chain(lately))
            .filter_map(|(title, program, item)| {
                let link = self.listed_link(&program, &item)?;
                Some(Listed {
                    title,
                    program,
                    link,
                })
            })
            .collect()
    }

    fn link(&self, program: &str, tail: &[String]) -> Option<String> {
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        ducklink::mint(&self.reader.chain, program, &tail)
    }

    fn listed_link(&self, program: &str, item: &str) -> Option<String> {
        let tail: Vec<String> = match item {
            "" => Vec::new(),
            item => item.split('/').map(str::to_owned).collect(),
        };
        self.link(program, &tail)
    }

    /// The link a press on the app itself opens: by the name its own screen says it shows, so that it
    /// is found as it was left. Where the app is only named, as Tidy names a row, its link is bare.
    fn app_link(&self, program: &str) -> Option<String> {
        let shown = match self.news.program() == Some(program) {
            true => subscriptions_trait::NOW,
            false => "",
        };
        self.listed_link(program, shown)
    }

    fn item_link(&self, item: &OpenItem) -> Option<String> {
        match item.is_an_app() {
            true => self.app_link(&item.program),
            false => self.listed_link(&item.program, &item.item),
        }
    }

    fn pick_mode(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(mode) = Mode::ALL.get(index).copied() {
            self.set_mode(mode, cx);
        }
    }

    fn show_workspace(&mut self, cx: &mut Context<Self>) {
        self.phone.place = phone::Place::Workspace;
        self.set_mode(Mode::Workspace, cx);
        cx.notify();
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if mode == self.mode {
            return;
        }
        (self.mode, self.picked, self.apps.puts_on_desk) = (mode, None, false);
        self.over.close_menu_or_question();
        self.carrying.rest();
        shape::keep_mode(&cx.store(), mode);
        cx.notify();
    }

    fn shaped(&mut self, shape: Shape) {
        self.mode = self.phone.mode().unwrap_or(shape.mode);
        (self.opened, self.closed) = (shape.opened.into(), shape.closed.into());
        self.unfolded = shape.unfolded.into();
        (self.desk_folded, self.desk_height) = (shape.desk_folded, shape.desk_height);
        self.waited = shape.waited;
        self.stood = shape.stood;
        self.recent = shape.recent;
        self.apps.stand(&self.recent);
        self.known = shape.known.into();
    }

    fn shape(&self) -> Shape {
        Shape {
            mode: self.mode,
            opened: (*self.opened).clone(),
            closed: (*self.closed).clone(),
            unfolded: (*self.unfolded).clone(),
            desk_folded: self.desk_folded,
            desk_height: self.desk_height,
            waited: self.waited,
            stood: self.stood.clone(),
            recent: self.recent.clone(),
            known: (*self.known).clone(),
        }
    }
}

fn fits(cx: &App) -> u32 {
    let row = design::ladder(cx.touch()).row_tall.to_pixels(cx.rem_size());
    let fits = cx.measure(move |size| (size.height / row).floor() as u32);
    fits.max(1)
}

async fn kept<T: BorshDeserialize>(store: &Store, key: &str) -> Option<T> {
    store.get::<T>(key).await.ok().flatten()
}

async fn kept_under<T: BorshDeserialize>(store: &Store, prefix: &str) -> BTreeMap<String, T> {
    let keys = store.list(prefix).await.unwrap_or_default();
    let values = join_all(keys.iter().map(|key| kept::<T>(store, key))).await;
    let read = keys.into_iter().zip(values);
    read.filter_map(|(key, value)| Some((key, value?)))
        .collect()
}

export_view!(Sidebar);

view::sentences!();
