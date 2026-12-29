//! State stored by the root view and its panes.
use crate::ChannelInfo;
use crate::channel_meta::MetaText;
use conversations_contract::MsgRow;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use view::prelude::*;
use view::sentence;

use view::Standing;
use view::accounts::{Accounts, Found};
use view::design::{Pages, SidePane};

#[derive(Serialize, Deserialize, Default)]
pub struct Chat {
    #[serde(skip)]
    pub(crate) huddles: crate::huddles::Huddles,
    #[serde(default)]
    pub(crate) folds: crate::folds::Folds,
    #[serde(default)]
    pub(crate) full_width: crate::full_width::FullWidth,
    #[serde(skip)]
    pub(crate) laid: crate::laid::Laid,
    #[serde(skip)]
    pub(crate) rooms_board: crate::rooms_board::RoomsBoard,
    #[serde(skip)]
    pub(crate) fences: fence_view::Fences,
    #[serde(skip)]
    pub(crate) settings: crate::settings::Settings,
    #[serde(default)]
    pub(crate) threads_open: crate::threads_open::ThreadsOpening,
    #[serde(skip)]
    pub(crate) frames: crate::frame::Frames,
    pub(crate) session: Session,
    #[serde(default)]
    pub(crate) whose: view::Whose,
    // whether the host has handed a session yet: until it has, the panes draw their
    // placeholders, never "Not connected"
    #[serde(default)]
    pub(crate) session_heard: bool,
    /// Why who reads is not known, until the host hands a session.
    #[serde(skip)]
    pub(crate) session_unread: Option<String>,
    // this network's device key as the host hands it (`host.key`), once heard
    #[serde(skip)]
    pub(crate) key: Option<view::methods::KeyState>,
    #[serde(skip)]
    pub(crate) accounts: Accounts,
    #[serde(skip)]
    pub(crate) people: Found,
    pub(crate) channels: Reread<Vec<ChannelInfo>>,
    #[serde(skip)]
    pub(crate) choices: Reread<BTreeMap<String, crate::choices::Choice>>,
    #[serde(skip)]
    pub(crate) managed: Reread<Vec<u64>>,
    #[serde(skip)]
    pub(crate) managed_choices: Reread<Vec<(u64, crate::choices::Choice)>>,
    #[serde(skip)]
    pub(crate) choosing: crate::choosing::Choosing,
    pub(crate) room: Option<Room>,
    #[serde(skip)]
    pub(crate) inbox: Option<Entity<crate::inbox::Inbox>>,
    #[serde(default)]
    pub(crate) inbox_open: bool,
    #[serde(default)]
    pub(crate) inbox_side: Option<f32>,
    /// the line over the room: what was last refused, until it was read or the reader moves on
    pub(crate) notice: String,
    #[serde(skip)]
    pub(crate) seals: crate::sealing::Seals,
    #[serde(skip)]
    pub(crate) deliveries_revised: u64,
    #[serde(skip)]
    pub(crate) said_in: sentence::Spoken,
    pub(crate) search: Search,
    pub(crate) create: Option<ChannelCreate>,
    pub(crate) dm_pick: Option<DmPick>,
    pub(crate) browse: Option<Browse>,
    pub(crate) details: Option<Details>,
    #[serde(default)]
    pub(crate) unsaved: crate::unsaved::Unsaved,
    pub(crate) layout: Layout,
    pub(crate) reads: Reads,
    #[serde(skip)]
    pub(crate) opened: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) opened_kept: Option<String>,
    #[serde(skip)]
    pub(crate) newcomers_room: Reread<Option<String>>,
    #[serde(skip)]
    pub(crate) named: crate::listed::Named,
    #[serde(skip)]
    pub(crate) spoken: Reread<BTreeMap<String, u64>>,
    // where the workspace files each room of the list, and each folder that holds one
    #[serde(skip)]
    pub(crate) filed: Reread<crate::filed::Placings>,
    #[serde(skip)]
    pub(crate) top_positions: Reread<crate::filed::Positions>,
    #[serde(skip)]
    pub(crate) folders: BTreeMap<u64, Reread<Option<hierarchy_contract::Folder>>>,
    // the rooms `#` names, and what moves as they do: the frame's `Given::rooms`
    #[serde(skip)]
    pub(crate) rooms_told: Vec<conversations_contract::frame::NamedRoom>,
    #[serde(skip)]
    pub(crate) rooms_named: u64,
    #[serde(skip)]
    pub(crate) offered: crate::offered::Offered,
    #[serde(skip)]
    pub(crate) channels_spoken: crate::channels_spoken::ChannelsSpoken,
    #[serde(skip)]
    pub(crate) list_sought: view::design::wanted::Wanted<bool>,
    #[serde(default)]
    pub(crate) is_list_drawn: bool,
    // the room list's workspace folders the reader closed, as the shared settings hold them
    #[serde(default)]
    pub(crate) folded: BTreeSet<u64>,
    #[serde(skip)]
    pub(crate) shared: files_sealed::settings::Shared,
    // what the reader chose has been read on this device, or there was nothing to ask: it stays so
    // while the settings are read again, and in the newer view that takes this one's place, so a
    // room once drawn is never taken away for them
    #[serde(default)]
    pub(crate) choices_read: bool,
    #[serde(skip)]
    pub(crate) opens_panes: bool,
    /// The row the arrows are on in the sidebar's list; the first until
    /// they move.
    #[serde(skip)]
    pub(crate) rooms_cursor: Option<crate::room_list::Spot>,
    // the menu of a room in the sidebar, while one is open
    #[serde(skip)]
    pub(crate) room_menu: Option<RoomMenu>,
    #[serde(skip)]
    pub(crate) notices_menu: Option<NoticesMenu>,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
    /// What the details' controls sent that the network has not answered yet, by its room.
    #[serde(skip)]
    pub(crate) pressed: BTreeSet<(String, Press)>,
    // each room the reader asked to join (true) or to leave, until their seat there says so
    #[serde(skip)]
    pub(crate) seats_asked: BTreeMap<String, bool>,
    #[serde(skip)]
    pub(crate) telling: crate::heard::Telling,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
    #[serde(default)]
    pub(crate) visit: view::VisitNumber,
    /// How often the reader pressed to write, the number the next press takes (`Room::to_write`).
    #[serde(default)]
    pub(crate) presses_to_write: u64,
    #[serde(default)]
    pub(crate) framed: bool,
    #[serde(default)]
    pub(crate) inline: bool,
    /// Whether the host has said what frames the view. Until it has, chat draws nothing: its screen
    /// fills what it stands in, and in a link's card that is all the height the card may have.
    #[serde(default)]
    pub(crate) framing_heard: bool,
    #[serde(default)]
    pub(crate) routed: Option<(String, u64)>,
    #[serde(skip)]
    pub(crate) titles: crate::titles::Titles,
    // the widgets the open room names, what they show and what they read
    #[serde(skip)]
    pub(crate) widgets: crate::widget::Widgets,
    // who can edit the open room (`policies.rs`)
    #[serde(skip)]
    pub(crate) room_policy: policy_view::Held,
    // the open room's rules as its details read them (`rules.rs`)
    #[serde(skip)]
    pub(crate) rules: crate::rules::Rules,
}

/// The open room's facts: conversations-view draws its messages (`frame.rs`).
#[derive(Serialize, Deserialize, Default)]
pub struct Room {
    pub(crate) id: String,
    #[serde(skip)]
    pub(crate) seated: Reread<u64>,
    /// the thread open in the pane beside the room (the phone's thread page), by its root
    #[serde(default)]
    pub(crate) thread: Option<u64>,
    #[serde(skip)]
    pub(crate) thread_root: Vec<u8>,
    #[serde(default)]
    pub(crate) thread_followed: bool,
    /// the message a link opened the room on: conversations-view lands on it
    #[serde(default)]
    pub(crate) landing: Option<u64>,
    #[serde(default)]
    pub(crate) landing_untaken: Option<u64>,
    #[serde(default)]
    pub(crate) thread_landing_untaken: Option<u64>,
    /// the thread a link named with its message, opened with the room: finding the message opens it no second time
    #[serde(default)]
    pub(crate) thread_named: Option<u64>,
    /// where the reader last pressed to write in this room: the frame there gives its composer the keys
    #[serde(skip)]
    pub(crate) to_write: Option<conversations_contract::frame::ToWrite>,
    #[serde(skip)]
    pub(crate) accessories: u64,
    #[serde(skip)]
    pub(crate) linked: bool,
    #[serde(skip)]
    pub(crate) _peer: Option<Standing>,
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
    pub(crate) fn pages(&self, cx: &App) -> Pages<Page> {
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
            if self.thread_beside(cx).is_some() {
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

    pub(crate) fn open_details_sheet(&mut self, sheet: DetailsSheet) {
        if let Some(details) = &mut self.details {
            details.sheet = Some(sheet);
        }
    }

    pub(crate) fn close_details_sheet(&mut self) {
        let Some(details) = &mut self.details else {
            return;
        };
        match details.sheet.take() {
            Some(DetailsSheet::Add) => details.member_draft.reset(""),
            Some(DetailsSheet::Rename) => details.name_draft.reset(details.name_was.clone()),
            Some(DetailsSheet::Remove(_) | DetailsSheet::Notices(_)) | None => {}
        }
    }

    /// The phone's Back: a dialog closes first, then the top page.
    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.back_one(cx);
        cx.notify();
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
        if self.room_policy.close_sheet(cx) {
            return;
        }
        let sheet = self.details.as_ref().and_then(|details| details.sheet);
        if sheet.is_some() {
            return self.close_details_sheet();
        }
        match self.pages(cx).top() {
            Page::Details => self.details = None,
            Page::Thread => self.close_thread_beside(cx),
            Page::Room => self.close_room(),
            Page::Search => self.search_clear(),
            Page::Inbox => self.close_inbox(),
            // a dialog above: closed first
            Page::New | Page::NewMessage | Page::Browse | Page::Rooms => {}
        }
    }

    /// The open room left: the list alone shows. Its reads were saved when it was chosen.
    pub(crate) fn close_room(&mut self) {
        self.leave_room();
        self.visits.replaces();
    }

    /// The open room gone from the screen, its visit left standing.
    pub(crate) fn leave_room(&mut self) {
        self.room = None;
        self.widgets.files.clear();
        self.let_go_of_seals();
        self.details = None;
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
    /// While a new query's read runs, `Reloading` holds the last query's hits.
    #[serde(serialize_with = "answered")]
    pub(crate) hits: Loadable<Hits>,
    #[serde(skip)]
    pub(crate) paging: Option<view::Task<()>>,
    /// Why the page after the hits did not come.
    #[serde(skip)]
    pub(crate) refused: Option<view::host::Error>,
}

impl Search {
    pub(crate) fn further(&self) -> view::design::Further<'_> {
        let goes_on = matches!(&self.hits, Loadable::Ready(hits) if hits.has_more);
        view::design::Further::of(goes_on, self.paging.is_some(), self.refused.as_ref())
    }
}

// Another query's hits are not kept: the restored view reads its own query again.
fn answered<S: serde::Serializer>(hits: &Loadable<Hits>, to: S) -> Result<S::Ok, S::Error> {
    match hits {
        Loadable::Reloading(..) => Loadable::<Hits>::Idle.serialize(to),
        hits => hits.serialize(to),
    }
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
pub struct Hits {
    pub(crate) rows: Vec<MsgRow>,
    pub(crate) has_more: bool,
    pub(crate) next_after: Option<Vec<u8>>,
}

/// Why the channel a form asks for is not made.
#[derive(Clone, Debug)]
pub(crate) enum Unmade {
    Nameless,
    Refused(String),
}

impl Unmade {
    pub(crate) fn said(&self) -> String {
        match self {
            Unmade::Nameless => say!(enter_channel_name).to_owned(),
            Unmade::Refused(said) => said.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct ChannelCreate {
    pub(crate) name: TextField,
    pub(crate) members_only: bool,
    #[serde(default)]
    pub(crate) invite_query: TextField,
    #[serde(skip)]
    pub(crate) invited: Vec<chat_contract::Principal>,
    #[serde(skip)]
    pub(crate) problem: Option<Unmade>,
    #[serde(skip)]
    pub(crate) busy: bool,
    // which form this is: a channel made for one a person closed is no answer to the next
    #[serde(skip)]
    pub(crate) form: std::rc::Rc<()>,
    #[serde(skip)]
    pub(crate) asked: Option<view::create::Asked>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct DmPick {
    pub(crate) query: TextField,
    pub(crate) cursor: Option<u64>,
    #[serde(skip)]
    pub(crate) entered: Option<String>,
    /// The most people listed since it opened, and whether Show more stood under them: it stays as
    /// tall as they made it while fewer are found.
    #[serde(skip)]
    pub(crate) most: usize,
    #[serde(skip)]
    pub(crate) went_on: bool,
}

impl DmPick {
    pub(crate) fn cursor(&self) -> Option<chat_contract::Principal> {
        self.cursor.map(chat_contract::Principal::Account)
    }

    pub(crate) fn point(&mut self, peer: Option<&chat_contract::Principal>) {
        self.cursor = peer.and_then(chat_contract::Principal::account);
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Browse {
    pub(crate) query: TextField,
    #[serde(skip)]
    pub(crate) counts: Reread<BTreeMap<String, u64>>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Details {
    pub(crate) name_draft: TextField,
    #[serde(default)]
    pub(crate) name_was: String,
    #[serde(default)]
    pub(crate) rules_draft: TextField,
    #[serde(default)]
    pub(crate) description_draft: TextField,
    #[serde(skip)]
    pub(crate) metadata_pending: bool,
    #[serde(default)]
    pub(crate) seen: BTreeMap<String, MetaText>,
    pub(crate) member_draft: TextField,
    /// the notices choice the arrows are on, until one is chosen
    #[serde(default)]
    pub(crate) notices_at: Option<usize>,
    /// the sheet open over the phone's details page
    pub(crate) sheet: Option<DetailsSheet>,
    #[serde(skip)]
    pub(crate) seats: Option<crate::members::Seats>,
    #[serde(skip)]
    pub(crate) sit_here: Reread<BTreeMap<u64, bool>>,
    #[serde(skip)]
    pub(crate) sealable: Reread<bool>,
}

impl Details {
    pub(crate) fn is_name_untouched(&self) -> bool {
        self.name_draft.text().trim() == self.name_was
    }

    /// Rename has something to send.
    pub(crate) fn is_renamed(&self) -> bool {
        !self.name_draft.is_blank() & !self.is_name_untouched()
    }
}

/// A control of the details whose op may be on its way.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Press {
    Rename,
    Archive,
    Member,
    Remove(u64),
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

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(default)]
pub struct Layout {
    pub(crate) details: f32,
    pub(crate) thread: f32,
    /// a thread whose words take their whole width, once its reader dragged it: it has its share of the
    /// window until then
    pub(crate) wide_thread: Option<f32>,
    /// where the pointer last pressed: a menu opens there
    pub(crate) press: (f32, f32),
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            details: 320.,
            thread: 330.,
            wide_thread: None,
            press: (0., 0.),
        }
    }
}

/// The details pane's width bounds.
const DETAILS_W: (f32, f32) = (260., 520.);
const THREAD_MIN_W: f32 = 280.;
/// The room keeps the lesser half: in a window of 1400 a thread has its whole column, and a message of the
/// room some fifty letters a line.
const WIDE_THREAD_SHARE: f32 = 0.57;
pub(crate) const ROOM_LEAST_W: f32 = 320.;
/// What a side pane keeps for the room: its narrowest column and the divider.
const ROOM_KEEPS_W: f32 = ROOM_LEAST_W + 20.;

impl Layout {
    pub(crate) fn details_pane(&self) -> SidePane {
        let (least, most) = DETAILS_W;
        SidePane::after(least, ROOM_KEEPS_W)
            .at_most(most)
            .wants(self.details)
    }

    pub(crate) fn thread_pane(&self, is_wide: bool) -> SidePane {
        let pane = SidePane::after(THREAD_MIN_W, ROOM_KEEPS_W);
        match (is_wide, self.wide_thread) {
            (false, _) => pane.wants(self.thread),
            (true, Some(width)) => pane.wants(width),
            (true, None) => pane.wants_share(WIDE_THREAD_SHARE),
        }
    }

    pub(crate) fn thread_dragged(&mut self, is_wide: bool, width: f32) {
        match is_wide {
            true => self.wide_thread = Some(width),
            false => self.thread = width,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Reads {
    #[serde(default)]
    pub(crate) places: crate::read::Places,
    #[serde(skip)]
    pub(crate) scoped: Option<bool>,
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
