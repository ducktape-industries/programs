//! State stored by the root view and its panes.
use chat_contract::Principal;
use conversations_contract::MsgRow;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use view::prelude::*;

use crate::composer::Draft;
use crate::message::ChatMessage;
use crate::stamped::Stamped;
use conversations_contract::view::Names;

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
pub struct Conversation {
    #[serde(skip)]
    pub(crate) shared: files_sealed::settings::Shared,
    #[serde(skip)]
    pub(crate) post_debug: crate::post_debug::PostDebug,
    #[serde(skip)]
    pub(crate) origins: crate::origins::Origins,
    #[serde(skip)]
    pub(crate) previews: crate::previews::Previews,
    #[serde(skip)]
    pub(crate) linked: crate::linked::Linked,
    #[serde(skip)]
    pub(crate) chat: view::Running,
    #[serde(skip)]
    pub(crate) quotes: crate::quoting::Quotes,
    #[serde(skip)]
    pub(crate) folds: crate::folds::Folds,
    #[serde(skip)]
    pub(crate) answers_after_a_thread_closed: Thread,
    #[serde(skip)]
    pub(crate) peek: crate::peek::Peek,
    #[serde(skip)]
    pub(crate) specs: crate::specs::Specs,
    #[serde(skip)]
    pub(crate) proposals: crate::proposals::Proposals,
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
    #[serde(skip)]
    pub(crate) begun: crate::session::Begun,
    #[serde(skip)]
    pub(crate) roster: Reread<conversations_contract::view::Accounts>,
    /// whom each agent of the roster answers besides its manager, by
    /// number, as identity keeps it
    #[serde(skip)]
    pub(crate) ownerships: Reread<BTreeMap<u64, identity_contract::Ownership>>,
    // each account's picture, read again on identity's heads
    #[serde(skip)]
    pub(crate) faces: Faces,
    pub(crate) room: Option<Room>,
    /// the blocks that write the open room
    #[serde(skip)]
    pub(crate) room_feed: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) left: BTreeMap<String, LeftRoom>,
    #[serde(skip)]
    pub(crate) head: Option<u64>,
    #[serde(default)]
    pub(crate) threads_open: crate::threads_open::ThreadsOpening,
    #[serde(skip)]
    pub(crate) titles: crate::titles::Titles,
    pub(crate) drafts: BTreeMap<String, Draft>,
    #[serde(default)]
    pub(crate) delivery_number: u64,
    #[serde(skip)]
    pub(crate) outbox: crate::delivery::Outbox,
    #[serde(skip)]
    pub(crate) due: Option<u64>,
    /// the banner over the room: the last refusal, until the reader moves on
    pub(crate) notice: String,
    pub(crate) layout: Layout,
    #[serde(skip)]
    pub(crate) reads: crate::read::Reads,
    #[serde(skip)]
    pub(crate) hosted: crate::hosted::Hosted,
    #[serde(skip)]
    pub(crate) opened: crate::sealed::Opened,
    #[serde(skip)]
    pub(crate) tag: Option<String>,
    #[serde(skip)]
    pub(crate) noted: crate::notes::Noted,
    #[serde(skip)]
    pub(crate) offered: crate::accessories::Offered,
    #[serde(skip)]
    pub(crate) named: crate::named::Named,
    #[serde(skip)]
    pub(crate) framing: Option<view::methods::Framing>,
    #[serde(skip)]
    pub(crate) inline: bool,
    #[serde(default)]
    pub(crate) routed: Option<(String, u64)>,
    #[serde(default)]
    pub(crate) routed_thread: Option<u64>,
    #[serde(skip)]
    pub(crate) route_landing: Option<crate::room::RouteLanding>,
    #[serde(default)]
    pub(crate) sight: crate::sight::Sight,
    #[serde(skip)]
    pub(crate) intro: Option<String>,
    #[serde(skip)]
    pub(crate) posts: bool,
    #[serde(skip)]
    pub(crate) opens_latest: bool,
    pub(crate) menu: Option<Menu>,
    // the reaction whose choosers `Mode::Reactors` names
    #[serde(default)]
    pub(crate) reactors_of: String,
    /// The reaction picker's search and tab while it is open.
    #[serde(skip)]
    pub(crate) picker: Picker,
    /// The reader's reactions, newest first: the picker's frequent row.
    #[serde(default)]
    pub(crate) recent_emoji: Vec<String>,
    #[serde(default)]
    pub(crate) skin_tone: usize,
    #[serde(skip)]
    pub(crate) custom: crate::custom::Custom,
    #[serde(skip)]
    pub(crate) stored: conversations_contract::view::Stored,
    #[serde(skip)]
    pub(crate) adding: Option<crate::custom::Adding>,
    #[serde(skip)]
    pub(crate) hovered: Option<Hovered>,
    #[serde(skip)]
    pub(crate) tapped: Option<(Pane, u64)>,
    /// the reader's day the chain's newest head falls on (days since the
    /// epoch, in the reader's zone): a phone's separator says "Today"
    #[serde(skip)]
    pub(crate) today: Option<u64>,
    #[serde(skip)]
    pub(crate) opens_panes: bool,
    /// The message the arrows are on in the room, and in the thread.
    #[serde(skip)]
    pub(crate) timeline_cursor: Cursor,
    #[serde(skip)]
    pub(crate) no_thread_cursor: Cursor,
    /// The item the arrows are on in the open message menu.
    #[serde(skip)]
    pub(crate) menu_cursor: usize,
    // the open message menu came from a right press: it hangs from the
    // press, not under the strip's ⋯
    #[serde(skip)]
    pub(crate) menu_at_pointer: bool,
    #[serde(skip)]
    pub(crate) host_copies_pictures: bool,
    #[serde(skip)]
    pub(crate) host_reads_links: bool,
    #[serde(skip)]
    pub(crate) host_plays_videos: bool,
    #[serde(skip)]
    pub(crate) host_draws_embeds: bool,
    #[serde(skip)]
    pub(crate) shows: Option<view::file_preview::Shows>,
    #[serde(skip)]
    pub(crate) picture_pressed_for_menu: Option<crate::attach::FileKey>,
    #[serde(skip)]
    pub(crate) menu_picture: Option<crate::attach::FileKey>,
    /// The line over the room saying a copy landed: not a refusal, so not
    /// the `notice` banner.
    #[serde(skip)]
    pub(crate) confirmation: String,
    // the Copy control whose code the clipboard holds
    #[serde(skip)]
    pub(crate) copied_code: Option<String>,
    pub(crate) copy: Option<CopyRange>,
    #[serde(skip)]
    pub(crate) find: Option<crate::find::RoomFind>,
    #[serde(skip)]
    pub(crate) timeline_drawn: RefCell<Drawn>,
    #[serde(skip)]
    pub(crate) no_thread_drawn: RefCell<Drawn>,
    /// the window's title last sent
    #[serde(skip)]
    pub(crate) title: Option<String>,
    #[serde(skip)]
    pub(crate) catch_ups_asked: u64,
    // each draft file's put, by its draft and id: dropped, it stops
    #[serde(skip)]
    pub(crate) uploads: BTreeMap<(String, u64), view::Task<()>>,
    // what each file a message carries is, once read, by path and snapshot
    #[serde(skip)]
    pub(crate) shown_files: BTreeMap<(String, [u8; 32]), crate::attach::Shown>,
    #[serde(skip)]
    pub(crate) unread_files: BTreeMap<
        crate::attach::FileKey,
        (
            conversations_contract::message::Attachment,
            crate::attach::Unread,
        ),
    >,
    #[serde(skip)]
    pub(crate) files_moved: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) file_changes: crate::attach::FileChanges,
    #[serde(skip)]
    pub(crate) file_reads: BTreeMap<crate::attach::FileKey, view::Task<()>>,
    // the picture a click opened whole over the room
    #[serde(skip)]
    pub(crate) enlarged: Option<crate::attach::Enlarged>,
    #[serde(skip)]
    pub(crate) opening: Option<crate::attach::Opening>,
    #[serde(skip)]
    pub(crate) playing: Option<crate::attach::Playing>,
    #[serde(skip)]
    pub(crate) sound_refused: Option<(crate::attach::FileKey, String)>,
    #[serde(skip)]
    pub(crate) watching: Option<crate::attach::Watching>,
    #[serde(skip)]
    pub(crate) watch_refused: BTreeMap<crate::attach::FileKey, String>,
    #[serde(default)]
    pub(crate) framed: bool,
    #[serde(default)]
    pub(crate) closable: bool,
    #[serde(default)]
    pub(crate) frame_layout: view::methods::FrameLayout,
    #[serde(skip)]
    pub(crate) composer_keyboard: crate::compose::Keyboard,
    #[serde(skip)]
    pub(crate) standing: view::scroll::Keeper,
    #[serde(skip)]
    pub(crate) message_policy: policy_view::Editing<Self>,
    #[serde(skip)]
    pub(crate) typing: crate::typing::Typing,
    #[serde(skip)]
    pub(crate) questions_answered: bool,
}

impl Conversation {}

#[derive(Default)]
pub struct Drawn {
    pub(crate) burst_disclosures: BTreeMap<String, bool>,
    pub(crate) list: Option<(Shape, view::ListState)>,
    pub(crate) aim: Option<Aim>,
    pub(crate) keys: Vec<String>,
    pub(crate) shown: std::ops::Range<usize>,
    pub(crate) folded: Option<Folded>,
    pub(crate) projected: Option<crate::bursts::Projected>,
}

/// Where a pane's list is to go, held until the row it names is in the list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Aim {
    End,
    Posted,
    Row(String),
    Anchor(String, f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Tail,
    Landed,
    Thread,
    Tagged,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct RowStamps {
    pub(crate) messages: Option<u64>,
    pub(crate) pending: Option<u64>,
    pub(crate) thread: Option<(u64, Option<u64>, Option<u64>)>,
    pub(crate) in_channel: Option<u64>,
    pub(crate) opened: Option<u64>,
    pub(crate) filter: Option<u64>,
}

pub struct Folded {
    pub(crate) timeline: Rc<crate::read::Timeline>,
    pub(crate) stamps: RowStamps,
    // older rows than the oldest held remain: that row only says how the first drawn one opens
    pub(crate) held_above: bool,
    pub(crate) rows: Vec<MsgRow>,
    pub(crate) names: Names,
    pub(crate) rooms: crate::links::Rooms,
    pub(crate) stored: conversations_contract::view::Stored,
    pub(crate) facts: Option<crate::origins::Facts>,
    pub(crate) boundary: Option<u64>,
    pub(crate) zone: u64,
    pub(crate) messages: Rc<[ChatMessage]>,
}

impl Conversation {
    pub(crate) fn back(&mut self) {
        if self.enlarged.is_some() {
            self.enlarge(None);
            return;
        }
        if self.adding.take().is_some() {
            return;
        }
        if self.close_peek() {
            return;
        }
        if self.menu.take().is_some() {
            return;
        }
        self.message_policy.sheet.take();
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Room {
    #[serde(skip)]
    pub(crate) filter: Option<crate::tagged::Filter>,
    #[serde(skip)]
    pub(crate) working: Live<crate::working::Work>,
    #[serde(skip)]
    pub(crate) turns: working_view::Turns,
    #[serde(skip)]
    pub(crate) working_limit: Option<u64>,
    pub(crate) id: String,
    #[serde(skip)]
    pub(crate) access: Loadable<Option<conversations_contract::Access>>,
    #[serde(skip)]
    pub(crate) afar: Loadable<Vec<chat_contract::Principal>>,
    #[serde(skip)]
    pub(crate) switches: Loadable<Vec<(conversations_contract::Switch, bool)>>,
    #[serde(skip)]
    pub(crate) sealed: Loadable<bool>,
    pub(crate) messages: Loadable<Stamped<Vec<MsgRow>>>,
    #[serde(default)]
    pub(crate) threads: BTreeMap<u64, Thread>,
    #[serde(skip)]
    pub(crate) pending: Stamped<Vec<MsgRow>>,
    #[serde(skip)]
    pub(crate) indexed: BTreeSet<String>,
    pub(crate) has_older: bool,
    #[serde(default)]
    pub(crate) in_channel: Stamped<BTreeSet<u64>>,
    #[serde(skip)]
    pub(crate) placement_asked: BTreeSet<u64>,
    #[serde(skip)]
    pub(crate) counted: BTreeSet<u64>,
    #[serde(skip)]
    pub(crate) saved: BTreeSet<u64>,
    #[serde(skip)]
    pub(crate) older: Option<view::Task<()>>,
    /// why the last read of older messages failed, until one lands: the
    /// phone says it at the list's end (Expo's), the desktop as its notice
    #[serde(skip)]
    pub(crate) older_failed: Option<String>,
    #[serde(skip)]
    pub(crate) newer: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) read_to: u64,
    /// opened around a landing seq: the window may not reach the head
    pub(crate) landed: bool,
    #[serde(skip)]
    pub(crate) target: u64,
    #[serde(skip)]
    pub(crate) focused: Option<(Pane, u64)>,
    pub(crate) at_tail: bool,
    /// the rows read again while the ones on screen stay
    #[serde(skip)]
    pub(crate) rereading: Option<view::Task<()>>,
    // who chose each reaction on the rows shown, room and thread, by seq
    // and emoji: what a chip's tooltip names
    #[serde(skip)]
    pub(crate) reactors: Reactors,
    // the read of who chose them, until it lands
    #[serde(skip)]
    pub(crate) reading_reactors: Option<view::Task<()>>,
    #[serde(default)]
    pub(crate) reader: Option<u64>,
    #[serde(skip)]
    pub(crate) closed: BTreeMap<u64, KeptThread>,
    #[serde(skip)]
    pub(crate) behind: bool,
    // the reads of what blocks wrote still out, and what they read again
    #[serde(skip)]
    pub(crate) reading: usize,
    #[serde(skip)]
    pub(crate) unsettled: conversations_contract::view::Written,
    #[serde(skip)]
    pub(crate) unread: conversations_contract::view::Written,
    #[serde(skip)]
    pub(crate) row_read_at: BTreeMap<u64, u64>,
    #[serde(skip)]
    pub(crate) tail_read_at: u64,
    // the whole window read again, until it lands
    #[serde(skip)]
    pub(crate) rereading_all: bool,
    #[serde(skip)]
    pub(crate) busy: Live<Option<conversations_contract::Holder>>,
    #[serde(skip)]
    pub(crate) rows_question: Option<(crate::questions::PageQuestion, crate::questions::RowsAsked)>,
    #[serde(skip)]
    pub(crate) reactors_question: Option<crate::questions::Question>,
}

#[derive(Default)]
pub struct LeftRoom {
    pub(crate) room: Room,
    pub(crate) anchor: Option<Anchor>,
}

#[derive(Default)]
pub struct KeptThread {
    pub(crate) root: u64,
    pub(crate) root_row: Option<MsgRow>,
    pub(crate) replies: Vec<MsgRow>,
    pub(crate) has_more: bool,
    pub(crate) next: Option<Vec<u8>>,
    pub(crate) anchor: Option<Anchor>,
}

pub use view::scroll::Anchor;

// Who chose each reaction, by message seq and emoji.
pub(crate) type Reactors = BTreeMap<u64, BTreeMap<String, Vec<Principal>>>;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThreadScroll {
    #[default]
    Reading,
    AtEnd,
    SeekingLatest,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Thread {
    pub(crate) root: u64,
    #[serde(skip)]
    pub(crate) scroll: ThreadScroll,
    // the reply a link opened the thread on (0: none): its pages are read
    // until it is in, and the list opens on it
    #[serde(skip)]
    pub(crate) target: u64,
    #[serde(default)]
    pub(crate) root_row: Stamped<Option<MsgRow>>,
    pub(crate) replies: Loadable<Stamped<Vec<MsgRow>>>,
    pub(crate) has_more: bool,
    pub(crate) next: Option<Vec<u8>>,
    #[serde(skip)]
    pub(crate) paging: Option<view::Task<()>>,
    /// the replies read again while the ones on screen stay
    #[serde(skip)]
    pub(crate) rereading: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) busy: Live<Option<conversations_contract::Holder>>,
    #[serde(skip)]
    pub(crate) question: Option<crate::questions::PageQuestion>,
    #[serde(skip)]
    pub(crate) links: crate::linked::ThreadLinks,
    #[serde(skip)]
    pub(crate) cursor: Cursor,
    #[serde(skip)]
    pub(crate) drawn: RefCell<Drawn>,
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
    /// the room composer's height: the timeline's last rows scroll up from under it
    #[serde(skip)]
    pub(crate) composer: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            viewport: (0., 0.),
            rem: root_size(),
            details: 320.,
            thread: 330.,
            press: (0., 0.),
            composer: 0.,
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
    pub(crate) fn pixels(&self, size: view::Rems) -> f32 {
        f32::from(size.to_pixels(px(self.rem)))
    }

    pub(crate) fn pressed(&self) -> Spot {
        Spot::Window(self.press)
    }
    /// The panes' widths as this viewport allows them: the person's
    /// settings clamped at read, never written back, so a narrow window
    /// leaves no mark on a wide one after it (rule 12).
    pub(crate) fn clamped(&self) -> Layout {
        let (w, _) = self.viewport;
        let side = w - ROOM_KEEPS_W;
        let (lo, hi) = DETAILS_W;
        let details = self.details.clamp(lo, side.clamp(lo, hi));
        let thread = self.thread.clamp(THREAD_MIN_W, side.max(THREAD_MIN_W));
        Layout {
            details,
            thread,
            ..*self
        }
    }

    /// Whether a side pane `side` wide fits beside the room's
    /// narrowest; else it floats over the room.
    pub(crate) fn docks(&self, side: f32) -> bool {
        view::design::docks(self.viewport.0, ROOM_KEEPS_W, side)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Timeline,
    Thread(u64),
}

impl Pane {
    pub(crate) fn root(self) -> Option<u64> {
        match self {
            Pane::Thread(root) => Some(root),
            Pane::Timeline => None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// chosen: the floating actions stay open
    Toolbar,
    More,
    Reactions,
    Editing,
    Delete,
    /// an author's card, opened from their face or name
    Profile,
    // who chose one reaction (`Chat::reactors_of`), from a phone chip's
    // long press
    Reactors,
}

/// The delete confirmation's Cancel, the button that takes the keys as it
/// opens (a stray Enter keeps the message), and its Delete: one id each
/// in both designs' dialogs.
pub(crate) const CANCEL_DELETE: &str = "chat-menu-cancel-delete";
pub(crate) const CONFIRM_DELETE: &str = "chat-menu-confirm-delete";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Menu {
    pub(crate) pane: Pane,
    pub(crate) seq: u64,
    pub(crate) rev: u32,
    pub(crate) mode: Mode,
    pub(crate) at: (f32, f32),
    #[serde(default)]
    pub(crate) keyed: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Spot {
    Window((f32, f32)),
    Keys,
}

impl Menu {
    pub(crate) fn new(pane: Pane, seq: u64, rev: u32, mode: Mode, from: Spot) -> Menu {
        let (at, keyed) = match from {
            Spot::Window(at) => (at, false),
            Spot::Keys => ((0., 0.), true),
        };
        Menu {
            pane,
            seq,
            rev,
            mode,
            at,
            keyed,
        }
    }

    pub(crate) fn spot(&self) -> Spot {
        match self.keyed {
            true => Spot::Keys,
            false => Spot::Window(self.at),
        }
    }
}

/// The message the arrows are on in a pane's grid, and which of its cells:
/// its content (0) or one of its controls, recorded in paint order as the
/// row is drawn so Enter knows what the cell does. The newest message
/// until the arrows move.
#[derive(Default, Debug)]
pub struct Cursor {
    pub(crate) id: Option<String>,
    pub(crate) cell: usize,
    /// the controls of the message `controls_of`, the active row when it
    /// was last drawn; another message's are nobody's
    pub(crate) controls: Vec<Control>,
    pub(crate) controls_of: Option<String>,
}

impl Cursor {
    /// The controls of message `id`, if they are the ones recorded.
    pub(crate) fn controls_of(&self, id: &str) -> &[Control] {
        match self.controls_of.as_deref() == Some(id) {
            true => &self.controls,
            false => &[],
        }
    }
}

/// The message row under the pointer, or its action strip (`strip`): the
/// strip hangs half over the row above and occludes it, so the row itself
/// is not hovered while the pointer is on the strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hovered {
    pub(crate) key: (Pane, u64),
    pub(crate) strip: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pointed {
    Rest,
    Tapped,
    Clicked,
}

/// A control on a message card: what pressing it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// a run's face or name: its author's card
    Profile(u64),
    /// the block link in the header: `link`
    Height(String),
    /// a program post's "Open in …": `link`
    ProgramOpen(String),
    Reaction {
        emoji: String,
        add: bool,
    },
    AddReaction,
    Replies,
    Thread,
    ThumbsUp,
    React,
    More,
    /// the bookmark: saves the message, or takes it out of Saved
    Save,
    /// Show more or Show less under a long message its embedder folds
    Fold(String),
    /// a proposal's Approve: signs and sends its op as the reader
    Approve,
    /// a proposal's Decline
    Decline,
    /// a sent proposal's outcome, posted in its thread again
    PostOutcome,
    /// an agent's working mark: opens that agent's conversation
    Work {
        agent: u64,
        conversation: u64,
    },
    /// what the embedder draws in one slot of the row: the press is told back to it
    Accessory(conversations_contract::frame::Slot),
}

impl Conversation {
    pub(crate) fn pointed(&self, key: (Pane, u64)) -> Pointed {
        let clicked = (self.menu.as_ref()).is_some_and(|menu| (menu.pane, menu.seq) == key);
        let tapped = self.tapped == Some(key);
        match (clicked, tapped) {
            (true, _) => Pointed::Clicked,
            (false, true) => Pointed::Tapped,
            (false, false) => Pointed::Rest,
        }
    }

    pub(crate) fn cursor(&self, pane: Pane) -> &Cursor {
        match pane {
            Pane::Timeline => &self.timeline_cursor,
            Pane::Thread(root) => (self.thread(root)).map_or(&self.no_thread_cursor, |t| &t.cursor),
        }
    }
    pub(crate) fn cursor_mut(&mut self, pane: Pane) -> &mut Cursor {
        match pane {
            Pane::Timeline => &mut self.timeline_cursor,
            Pane::Thread(root) => {
                match self
                    .room
                    .as_mut()
                    .and_then(|room| room.threads.get_mut(&root))
                {
                    Some(thread) => &mut thread.cursor,
                    None => &mut self.no_thread_cursor,
                }
            }
        }
    }
    pub(crate) fn drawn(&self, pane: Pane) -> &RefCell<Drawn> {
        match pane {
            Pane::Timeline => &self.timeline_drawn,
            Pane::Thread(root) => (self.thread(root)).map_or(&self.no_thread_drawn, |t| &t.drawn),
        }
    }

    pub(crate) fn thread(&self, root: u64) -> Option<&Thread> {
        self.room.as_ref()?.threads.get(&root)
    }

    pub(crate) fn panes(&self) -> Vec<Pane> {
        let threads = self
            .room
            .iter()
            .flat_map(|room| room.threads.keys().copied());
        std::iter::once(Pane::Timeline)
            .chain(threads.map(Pane::Thread))
            .collect()
    }

    pub(crate) fn key_spot(&self, pane: Pane) -> (f32, f32) {
        let layout = self.layout.clamped();
        let (width, _) = layout.viewport;
        let side = match pane {
            Pane::Thread(_) => 0.,
            Pane::Timeline => 0.,
        };
        let side = if side > 0. && layout.docks(side) {
            side
        } else {
            0.
        };
        (width - side - 16., 96.)
    }
}

/// The reaction picker: what the search holds, the cell the arrows are on (its line of the
/// list, its place in the line), the list's scroll, the rail's last jump, whether the skin
/// tones are open, and the emoji under the pointer.
#[derive(Default, Debug)]
pub struct Picker {
    pub(crate) query: TextField,
    pub(crate) cursor: (usize, usize),
    pub(crate) scroll: PickerScroll,
    pub(crate) jump: Option<Jump>,
    pub(crate) toning: bool,
    pub(crate) hovered: Option<String>,
}

impl Picker {
    pub(crate) fn searched(&mut self) {
        let searching = !self.query.is_blank();
        if !searching {
            return;
        }
        self.cursor = (0, 0);
        self.jump = None;
        self.hovered = None;
        self.scroll
            .0
            .scroll_to_item_strict(0, view::ScrollStrategy::Top);
    }

    pub(crate) fn hover(&mut self, emoji: String, entered: bool) {
        let left_it = self.hovered.as_deref() == Some(emoji.as_str());
        match (entered, left_it) {
            (true, _) => self.hovered = Some(emoji),
            (false, true) => self.hovered = None,
            (false, false) => {}
        }
    }
}

/// A rail press: the section it jumped to, and whether a frame has lowered the list since,
/// after which the list's top names the section again.
#[derive(Clone, Debug)]
pub struct Jump {
    pub(crate) block: usize,
    pub(crate) landed: Rc<std::cell::Cell<bool>>,
}

/// The picker list's scroll handle.
#[derive(Clone, Default)]
pub struct PickerScroll(pub(crate) view::UniformListScrollHandle);

impl std::fmt::Debug for PickerScroll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PickerScroll")
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct CopyRange {
    pub(crate) pane: Pane,
    pub(crate) anchor: u64,
    pub(crate) head: u64,
}

impl CopyRange {
    pub(crate) fn holds(&self, pane: Pane, seq: u64) -> bool {
        self.pane == pane && seq >= self.anchor.min(self.head) && seq <= self.anchor.max(self.head)
    }
}
