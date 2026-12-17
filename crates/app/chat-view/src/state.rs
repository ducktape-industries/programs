//! State stored by the root view and its panes.
use crate::ChannelInfo;
use chat::MemberRow;
use conversations::MsgRow;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use view::prelude::*;

use conversations::view::Names;
use view::design::Pages;

// Each account's picture by its card's blob (identity's), and the pictures
// read so far: a face asks `of` for the one it draws.
#[derive(Clone, Default)]
pub(crate) struct Faces {
    pub(crate) avatars: Rc<BTreeMap<u64, abi::BlobId>>,
    pub(crate) pictures: Option<Entity<view::pictures::Pictures>>,
}

impl Faces {
    // Account `account`'s picture, once read; its first ask reads it.
    pub(crate) fn of(
        &self,
        account: u64,
        cx: &mut impl view::AppContext,
    ) -> Option<std::sync::Arc<view::Image>> {
        let blob = self.avatars.get(&account)?;
        let pictures = self.pictures.as_ref()?;
        pictures.update(cx, |pictures, cx| pictures.get(blob, cx))
    }

    // What a kept row's face reads: the account's blob, and whether its
    // picture is read yet; a row whose deps hold it draws again when either
    // moves.
    pub(crate) fn dep(
        &self,
        account: u64,
        cx: &mut impl view::AppContext,
    ) -> (Option<abi::BlobId>, bool) {
        let blob = self.avatars.get(&account).cloned();
        (blob, self.of(account, cx).is_some())
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Chat {
    #[serde(skip)]
    pub(crate) preferences: view::store::Preferences,
    #[serde(skip)]
    pub(crate) preference_reads: Option<BTreeMap<String, view::Task<()>>>,
    #[serde(skip)]
    pub(crate) huddles: crate::huddles::Huddles,
    #[serde(skip)]
    pub(crate) folds: crate::folds::Folds,
    #[serde(skip)]
    pub(crate) settings: crate::settings::Settings,
    #[serde(default)]
    pub(crate) threads_open: crate::threads_open::ThreadsOpening,
    #[serde(skip)]
    pub(crate) frames: crate::frame::Frames,
    pub(crate) session: Session,
    // whether the host has handed a session yet: until it has, the panes draw their
    // placeholders, never "Not connected"
    #[serde(skip)]
    pub(crate) session_heard: bool,
    // this network's device key as the host hands it (`host.key`), once heard
    #[serde(skip)]
    pub(crate) key: Option<view::methods::KeyState>,
    #[serde(skip)]
    pub(crate) names: Loadable<Names>,
    /// whom each agent of the roster answers besides its manager, by
    /// number, as identity keeps it
    #[serde(skip)]
    pub(crate) ownerships: Loadable<BTreeMap<u64, identity::Ownership>>,
    #[serde(skip)]
    pub(crate) faces: Faces,
    #[serde(skip)]
    pub(crate) accounts: Vec<identity::Account>,
    #[serde(skip)]
    pub(crate) linked: BTreeMap<conversations::LinkId, String>,
    pub(crate) channels: Loadable<Vec<ChannelInfo>>,
    /// what the reader chose for each room's notices, read while the
    /// details are open; a room not named is at its default
    #[serde(skip)]
    pub(crate) choices: Loadable<BTreeMap<String, crate::choices::Choice>>,
    #[serde(skip)]
    pub(crate) managed_choices: Loadable<Vec<(u64, crate::choices::Choice)>>,
    pub(crate) room: Option<Room>,
    #[serde(skip)]
    pub(crate) inbox: Option<Entity<crate::inbox::Inbox>>,
    #[serde(default)]
    pub(crate) inbox_open: bool,
    #[serde(default)]
    pub(crate) inbox_side: Option<f32>,
    /// the banner over the room: the last refusal, until the reader moves on
    pub(crate) notice: String,
    #[serde(skip)]
    pub(crate) seals: crate::sealing::Seals,
    #[serde(skip)]
    pub(crate) deliveries_revised: u64,
    pub(crate) search: Search,
    pub(crate) create: Option<ChannelCreate>,
    pub(crate) dm_pick: Option<DmPick>,
    pub(crate) browse: Option<Browse>,
    #[serde(skip)]
    pub(crate) invite_ask: Option<InviteAsk>,
    pub(crate) details: Option<Details>,
    pub(crate) layout: Layout,
    pub(crate) reads: Reads,
    #[serde(skip)]
    pub(crate) stored: conversations::view::Stored,
    // the rooms the reader opened on this device (`kept.rs`) and the ones
    // they listen to: the phone lists both as theirs
    #[serde(skip)]
    pub(crate) opened: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) opened_kept: Option<String>,
    #[serde(skip)]
    pub(crate) listening: BTreeSet<String>,
    // asked this session: both lists and `#` read them
    #[serde(skip)]
    pub(crate) listening_asked: bool,
    #[serde(skip)]
    pub(crate) unsettled: crate::settle::Moved,
    #[serde(skip)]
    pub(crate) settling: bool,
    // the rooms the reader has written in: the phone lists them as theirs
    #[serde(skip)]
    pub(crate) posted: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) seated: Loadable<BTreeSet<String>>,
    #[serde(skip)]
    pub(crate) seated_asked: Vec<String>,
    // where the workspace files each room of the list, and each folder that holds one
    #[serde(skip)]
    pub(crate) filed: Live<crate::filed::Placings>,
    #[serde(skip)]
    pub(crate) top_positions: Reread<crate::filed::Positions>,
    #[serde(skip)]
    pub(crate) folders: BTreeMap<u64, Live<Option<hierarchy::Folder>>>,
    // moves each time the rooms `#` names do: what the frame's `Given::rooms` says
    #[serde(skip)]
    pub(crate) rooms_named: u64,
    // the block height each room's newest message last moved at, as this
    // session heard it: what `#` offers first
    #[serde(skip)]
    pub(crate) active: BTreeMap<String, u64>,
    // the room list's workspace folders the reader closed; kept on the device
    #[serde(default)]
    pub(crate) folded: BTreeSet<u64>,
    #[serde(skip)]
    pub(crate) opens_panes: bool,
    /// The room the arrows are on in the sidebar's list; the open room
    /// until they move.
    #[serde(skip)]
    pub(crate) rooms_cursor: Option<crate::room_list::Spot>,
    #[serde(skip)]
    pub(crate) dm_heads: crate::rooms::DmHeads,
    // the menu of a room in the sidebar, while one is open
    #[serde(skip)]
    pub(crate) room_menu: Option<RoomMenu>,
    #[serde(skip)]
    pub(crate) notices_menu: Option<NoticesMenu>,
    /// The line over the room saying a copy landed: not a refusal, so not
    /// the `notice` banner.
    #[serde(skip)]
    pub(crate) confirmation: String,
    /// the window's title last sent
    #[serde(skip)]
    pub(crate) title: Option<String>,
    /// the room last named to the host as the one shown (`host.showing`)
    #[serde(skip)]
    pub(crate) showing: Option<String>,
    /// the channel list read again while the one on screen stays
    #[serde(skip)]
    pub(crate) rereading_channels: Option<view::Task<()>>,
    // what chat blocks moved of the channel list since that read (`notifier::Moved`)
    #[serde(skip)]
    pub(crate) moved_channels: crate::notifier::Moved,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
    #[serde(default)]
    pub(crate) framed: bool,
    #[serde(default)]
    pub(crate) inline: bool,
    #[serde(default)]
    pub(crate) routed: Option<(String, u64)>,
    #[serde(skip)]
    pub(crate) titles: crate::titles::Titles,
    // the widgets the open room names, what they show and what they read
    #[serde(skip)]
    pub(crate) widgets: crate::widget::Widgets,
    // who can edit the open room (`policies.rs`)
    #[serde(skip)]
    pub(crate) room_policy: policy_view::Editing<Self>,
    // the open room's rules as its details read them (`rules.rs`)
    #[serde(skip)]
    pub(crate) rules: crate::rules::Rules,
}

/// The open room's facts: conversations-view draws its messages (`frame.rs`).
#[derive(Serialize, Deserialize, Default)]
pub struct Room {
    pub(crate) id: String,
    #[serde(skip)]
    pub(crate) members: Loadable<Vec<MemberRow>>,
    /// the thread open in the pane beside the room (the phone's thread page), by its root
    #[serde(default)]
    pub(crate) thread: Option<u64>,
    /// the message a link opened the room on: conversations-view lands on it
    #[serde(default)]
    pub(crate) landing: Option<u64>,
    #[serde(default)]
    pub(crate) landing_untaken: Option<u64>,
    /// the revision of the delivery lines conversations-view asks for: 0 once the room is
    /// linked to no other network
    #[serde(skip)]
    pub(crate) notes: u64,
    #[serde(skip)]
    pub(crate) linked: Option<bool>,
    #[serde(skip)]
    pub(crate) sent_on: crate::delivered::SentOn,
    #[serde(skip)]
    pub(crate) reader: Option<u64>,
    #[serde(skip)]
    pub(crate) filter: Option<String>,
}

/// A page of the view's [`Pages`]: the room list, search, the new-channel
/// form, the open room, its thread, its details. Each is a marker; its
/// data lives on [`Chat`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Rooms,
    /// message search, over the rooms (the phone's own page)
    Search,
    /// the create-channel form (the phone's own page; the desktop's
    /// dialog)
    New,
    // New message, whom a direct message goes to (the phone's own page;
    // the desktop's dialog)
    NewMessage,
    // Browse channels (the phone's own page; the desktop's dialog)
    Browse,
    Inbox,
    Room,
    Thread,
    Details,
}

impl Chat {
    /// Where the reader is, as the phone's screens stack: read off the
    /// data that is open (`search`, `create`, `room`, its `thread`,
    /// `details`), so the stack and the data cannot disagree. The phone
    /// shows the top page alone and Back closes it ([`Self::back`]); the
    /// desktop docks the same data as panes.
    pub(crate) fn pages(&self) -> Pages<Page> {
        let mut pages = Pages::root(Page::Rooms);
        if self.search.shown {
            pages.push(Page::Search);
        }
        if self.create.is_some() {
            pages.push(Page::New);
        }
        if self.dm_pick.is_some() {
            pages.push(Page::NewMessage);
        }
        if self.browse.is_some() {
            pages.push(Page::Browse);
        }
        if self.inbox_open {
            pages.push(Page::Inbox);
        }
        if self.room.is_some() {
            pages.push(Page::Room);
            if self.thread_beside().is_some() {
                pages.push(Page::Thread);
            }
            if self.details.is_some() {
                pages.push(Page::Details);
            }
        }
        pages
    }

    /// The Search page, over the rooms.
    pub(crate) fn open_search(&mut self) {
        self.search.shown = true;
    }

    /// The new-channel form, empty unless one is already being written.
    pub(crate) fn begin_create(&mut self) {
        self.create.get_or_insert_default();
    }

    /// `sheet` over the channel's details, its field fresh: the member's
    /// number empty, the name the channel's own.
    pub(crate) fn open_details_sheet(&mut self, sheet: DetailsSheet) {
        let name = self
            .room_info()
            .map(|info| info.channel.name.clone())
            .unwrap_or_default();
        if let Some(details) = &mut self.details {
            details.member_draft.reset("");
            details.name_draft.reset(name);
            details.sheet = Some(sheet);
        }
    }

    /// The sheet over the channel's details closed; the page stays.
    pub(crate) fn close_details_sheet(&mut self) {
        if let Some(details) = &mut self.details {
            details.sheet = None;
        }
    }

    /// The phone's Back: a dialog closes first, then the top page.
    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.back_one(cx);
        self.settle(crate::settle::Moved::PLACE, cx);
    }

    fn back_one(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.settings.open) {
            return;
        }
        if self.create.take().is_some()
            || self.dm_pick.take().is_some()
            || self.browse.take().is_some()
        {
            return;
        }
        if self.room_policy.sheet.take().is_some() {
            return;
        }
        if let Some(details) = &mut self.details
            && details.sheet.take().is_some()
        {
            return;
        }
        match self.pages().top() {
            Page::Details => self.details = None,
            Page::Thread => self.close_thread_beside(cx),
            Page::Room => self.close_room(),
            Page::Search => self.search_clear(),
            Page::Inbox => self.inbox_open = false,
            // a dialog above: closed first
            Page::New | Page::NewMessage | Page::Browse | Page::Rooms => {}
        }
    }

    /// The open room left: the list alone shows. Its reads were saved when it was chosen.
    pub(crate) fn close_room(&mut self) {
        self.room = None;
        self.visits.replaces();
        self.details = None;
        self.invite_ask = None;
        self.room_policy = Default::default();
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Search {
    /// The phone's Search page is open (the desktop's field is always
    /// beside the rooms).
    pub(crate) shown: bool,
    pub(crate) draft: TextField,
    /// the query the hits answer; "" while no search stands
    pub(crate) query: String,
    pub(crate) hits: Loadable<Hits>,
    #[serde(skip)]
    pub(crate) paging: Option<view::Task<()>>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
pub struct Hits {
    pub(crate) rows: Vec<MsgRow>,
    pub(crate) has_more: bool,
    pub(crate) next_after: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct ChannelCreate {
    pub(crate) name: TextField,
    pub(crate) members_only: bool,
    #[serde(default)]
    pub(crate) invite_query: TextField,
    #[serde(skip)]
    pub(crate) invited: Vec<chat::Principal>,
    pub(crate) error: String,
    #[serde(skip)]
    pub(crate) busy: bool,
    #[serde(skip)]
    pub(crate) asked: Option<view::create::Asked>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct DmPick {
    pub(crate) query: TextField,
    pub(crate) cursor: Option<u64>,
}

impl DmPick {
    pub(crate) fn cursor(&self) -> Option<chat::Principal> {
        self.cursor.map(chat::Principal::Account)
    }

    pub(crate) fn point(&mut self, peer: Option<&chat::Principal>) {
        self.cursor = peer.and_then(chat::Principal::account);
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Browse {
    pub(crate) query: TextField,
    #[serde(skip)]
    pub(crate) counts: BTreeMap<String, u64>,
}

/// A send conversations-view holds while chat asks whether to seat the accounts it mentions
/// (`conversations::frame::SendAsk`): answered once the reader picks.
pub struct InviteAsk {
    pub(crate) ask: u64,
    pub(crate) channel: String,
    pub(crate) missing: Vec<chat::Principal>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Details {
    pub(crate) name_draft: TextField,
    #[serde(default)]
    pub(crate) rules_draft: TextField,
    #[serde(default)]
    pub(crate) description_draft: TextField,
    #[serde(skip)]
    pub(crate) metadata_pending: bool,
    pub(crate) member_draft: TextField,
    /// the notices choice the arrows are on, until one is chosen
    #[serde(default)]
    pub(crate) notices_at: Option<usize>,
    /// the sheet open over the phone's details page
    pub(crate) sheet: Option<DetailsSheet>,
    #[serde(skip)]
    pub(crate) acting: Option<view::act::Acting>,
}

/// A sheet over the details page (the Expo details screen's): add a
/// member, rename the channel, or remove the member with this account.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum DetailsSheet {
    Add,
    Rename,
    Remove(u64),
    Notices(Option<u64>),
}

/// Where the pane lies in the window, as layout last placed it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PanePlace {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl From<&view::Bounds<view::Pixels>> for PanePlace {
    fn from(bounds: &view::Bounds<view::Pixels>) -> Self {
        Self {
            x: bounds.origin.x.into(),
            y: bounds.origin.y.into(),
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Layout {
    /// the pane's size, read from the window each render
    #[serde(skip)]
    pub(crate) viewport: (f32, f32),
    #[serde(skip, default = "root_size")]
    pub(crate) rem: f32,
    pub(crate) details: f32,
    pub(crate) thread: f32,
    /// where the pointer last pressed: a menu opens there
    pub(crate) press: (f32, f32),
    #[serde(default)]
    pub(crate) pane: Option<PanePlace>,
    #[serde(skip)]
    pub(crate) tallest: f32,
    #[serde(skip)]
    pub(crate) touch: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            viewport: (0., 0.),
            rem: root_size(),
            details: 320.,
            thread: 330.,
            press: (0., 0.),
            pane: None,
            tallest: 0.,
            touch: false,
        }
    }
}

/// The details pane's width bounds.
const DETAILS_W: (f32, f32) = (260., 520.);
const THREAD_MIN_W: f32 = 280.;
/// What a side pane leaves the room: its narrowest column and the dividers.
const ROOM_KEEPS_W: f32 = 320. + 20.;

fn root_size() -> f32 {
    view::design::ROOT as f32
}

impl Layout {
    /// The panes' widths as this viewport allows them: the person's
    /// settings clamped at read, never written back, so a narrow window
    /// leaves no mark on a wide one after it (rule 12).
    pub(crate) fn clamped(&self) -> Layout {
        let details = self.details.clamp(DETAILS_W.0, self.details_most());
        let thread = self.thread.clamp(THREAD_MIN_W, self.thread_most());
        Layout {
            details,
            thread,
            ..*self
        }
    }

    pub(crate) fn placed(&mut self, pane: PanePlace) -> bool {
        let pane = PanePlace {
            x: 0.,
            y: 0.,
            ..pane
        };
        let resized = self.pane != Some(pane);
        self.tallest = self.tallest.max(pane.height);
        self.pane = Some(pane);
        resized
    }

    fn details_most(&self) -> f32 {
        let (lo, hi) = DETAILS_W;
        (self.viewport.0 - ROOM_KEEPS_W).clamp(lo, hi)
    }

    fn thread_most(&self) -> f32 {
        (self.viewport.0 - ROOM_KEEPS_W).max(THREAD_MIN_W)
    }

    pub(crate) fn held_details(&self) -> view::design::Held {
        let shown = self.clamped().details;
        view::design::Held::after(shown, DETAILS_W.0, self.details_most())
    }

    pub(crate) fn held_thread(&self) -> view::design::Held {
        let shown = self.clamped().thread;
        view::design::Held::after(shown, THREAD_MIN_W, self.thread_most())
    }

    /// A drag's new width, from the width the pane is drawn at, kept inside
    /// the pane's own bounds: what the viewport allows is settled at read
    /// ([`Self::clamped`]).
    pub(crate) fn drag_details(&mut self, dx: f32) {
        self.details = (self.clamped().details - dx).clamp(DETAILS_W.0, DETAILS_W.1);
    }
    pub(crate) fn drag_thread(&mut self, dx: f32) {
        self.thread = (self.clamped().thread - dx).max(THREAD_MIN_W);
    }

    /// Whether a side pane `side` wide fits beside the room's
    /// narrowest; else it floats over the room.
    pub(crate) fn docks(&self, side: f32) -> bool {
        view::design::docks(self.viewport.0, ROOM_KEEPS_W, side)
    }
}

/// What the reader has read: per room, the head seq when they last had it on
/// screen. `boundary` is the cursor the open room was entered with — the
/// unread divider's row is the first message past it.
#[derive(Serialize, Deserialize, Default)]
pub struct Reads {
    #[serde(default)]
    pub(crate) places: crate::read::Places,
    #[serde(skip)]
    pub(crate) cursors: BTreeMap<String, u64>,
    #[serde(skip)]
    pub(crate) visible: bool,
    #[serde(skip)]
    pub(crate) entering: bool,
    pub(crate) boundary: u64,
}

// A sidebar room's menu: the room, where it opens (the press; from the
// keys, under the room's row once the row says where it is) and the item
// the arrows are on.
#[derive(Clone, Debug)]
pub struct RoomMenu {
    pub(crate) room: String,
    pub(crate) at: Option<view::Point<Pixels>>,
    pub(crate) active: usize,
}

#[derive(Clone, Debug)]
pub struct NoticesMenu {
    pub(crate) whose: Option<u64>,
    pub(crate) at: Option<view::Point<Pixels>>,
    pub(crate) active: usize,
}
