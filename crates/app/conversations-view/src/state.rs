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
use view::faces::Faces;

#[derive(Serialize, Deserialize, Default)]
pub struct Conversation {
    #[serde(skip)]
    pub(crate) shared: files_sealed::settings::Shared,
    #[serde(skip)]
    pub(crate) post_debug: crate::post_debug::PostDebug,
    #[serde(skip)]
    pub(crate) origins: crate::origins::Origins,
    #[serde(skip)]
    pub(crate) murmurs: crate::working::Murmurs,
    #[serde(skip)]
    pub(crate) swipe: crate::swipe::Swipe,
    #[serde(skip)]
    pub(crate) previews: crate::previews::Previews,
    #[serde(skip)]
    pub(crate) linked: crate::linked::Linked,
    #[serde(skip)]
    pub(crate) offers: crate::offers::Offers,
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
    pub(crate) fences: fence_view::Fences,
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
    pub(crate) began: Session,
    #[serde(skip)]
    pub(crate) roster: Reread<crate::queries::Roster>,
    /// whom each agent of the roster answers besides its manager, by
    /// number, as identity keeps it
    #[serde(skip)]
    pub(crate) ownerships: Reread<BTreeMap<u64, identity_contract::Ownership>>,
    #[serde(skip)]
    pub(crate) statuses: crate::statuses::Statuses,
    #[serde(skip)]
    pub(crate) faces: Faces,
    #[serde(skip)]
    pub(crate) stirred: view::design::Moves<(Pane, u64), (bool, String)>,
    pub(crate) room: Option<Room>,
    #[serde(skip)]
    pub(crate) away: Option<crate::away::Away>,
    #[serde(skip)]
    pub(crate) left: BTreeMap<String, LeftRoom>,
    #[serde(skip)]
    pub(crate) head: Option<u64>,
    #[serde(default)]
    pub(crate) threads_open: crate::threads_open::ThreadsOpening,
    #[serde(skip)]
    pub(crate) titles: crate::titles::Titles,
    #[serde(serialize_with = "crate::kept_drafts::in_the_snapshot")]
    pub(crate) drafts: BTreeMap<String, Draft>,
    #[serde(default)]
    pub(crate) writer: Option<u64>,
    #[serde(skip)]
    pub(crate) records: crate::kept_drafts::Records,
    #[serde(default)]
    pub(crate) delivery_number: u64,
    #[serde(skip)]
    pub(crate) outbox: crate::delivery::Outbox,
    #[serde(skip)]
    pub(crate) due: Option<u64>,
    #[serde(skip)]
    pub(crate) unsure: BTreeMap<String, view::Standing>,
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
    pub(crate) proof: crate::proof::Proof,
    #[serde(skip)]
    pub(crate) seals: crate::seals::Seals,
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
    pub(crate) custom_followed: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) stored: conversations_contract::view::Stored,
    #[serde(skip)]
    pub(crate) stored_followed: Option<view::Task<()>>,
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
    pub(crate) host_shrinks_pictures: bool,
    #[serde(skip)]
    pub(crate) host_draws_embeds: bool,
    #[serde(skip)]
    pub(crate) host_keeps_voices: bool,
    #[serde(skip)]
    pub(crate) host_plays_voices: bool,
    #[serde(skip)]
    pub(crate) host_draws_tokens: bool,
    #[serde(skip)]
    pub(crate) voices: crate::voice::Voices,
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
    pub(crate) file_follows: BTreeMap<crate::attach::FileKey, view::Task<()>>,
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
    pub(crate) trust: trust_view::Trust,
    #[serde(default)]
    pub(crate) reports: crate::reports::Reports,
    #[serde(skip)]
    pub(crate) message_policy: policy_view::Editing<Self>,
    #[serde(skip)]
    pub(crate) typing: crate::typing::Typing,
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
    pub(crate) stood: design::Stood,
    pub(crate) newest: Option<String>,
    pub(crate) arriving: Option<Arriving>,
}

impl Drawn {
    pub(crate) fn rested(&mut self, event: &view::ListScrollEvent) {
        let of_these_rows = event.count == self.keys.len();
        let shown = (self.keys.get(event.visible_range.clone())).unwrap_or_default();
        let post = self.arriving.take();
        self.arriving = post.filter(|post| !of_these_rows || shown.contains(&post.id));
    }
}

/// The post that just came to a list's foot and rises into its place there.
pub(crate) struct Arriving {
    pub(crate) id: String,
    pub(crate) own: bool,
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
    pub(crate) hears: bool,
    pub(crate) filter: Option<u64>,
    pub(crate) forming: Option<u64>,
}

impl RowStamps {
    pub(crate) fn has_read(&self) -> bool {
        match self.thread {
            Some((_, replies, _)) => replies.is_some(),
            None => self.messages.is_some(),
        }
    }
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
    pub(crate) origin_titles: crate::origins::PlaceTitles,
    pub(crate) boundary: Option<u64>,
    pub(crate) restarts: Vec<u64>,
    pub(crate) zone: u64,
    pub(crate) locks: crate::sealed::Locks,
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
    pub(crate) working: Reread<crate::working::Work>,
    #[serde(skip)]
    pub(crate) turns: working_view::Turns,
    #[serde(skip)]
    pub(crate) writers: BTreeMap<u64, u64>,
    #[serde(skip)]
    pub(crate) forming: Reread<Stamped<Vec<crate::forming::Forming>>>,
    #[serde(skip)]
    pub(crate) working_limit: Option<u64>,
    #[serde(skip)]
    pub(crate) spare: Option<usize>,
    pub(crate) id: String,
    #[serde(skip)]
    pub(crate) access: Reread<Option<conversations_contract::Access>>,
    #[serde(skip)]
    pub(crate) afar: Vec<chat_contract::Principal>,
    #[serde(skip)]
    pub(crate) afar_followed: Option<view::Standing>,
    #[serde(skip)]
    pub(crate) head_followed: Option<view::Standing>,
    #[serde(skip)]
    pub(crate) switches: Reread<Vec<(conversations_contract::Switch, bool)>>,
    #[serde(skip)]
    pub(crate) seal_followed: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) restarts: Vec<u64>,
    #[serde(skip)]
    pub(crate) restarts_followed: Option<view::Task<()>>,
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
    pub(crate) saved: Reread<BTreeSet<u64>>,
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
    #[serde(skip)]
    pub(crate) followed: Option<crate::questions::Followed<crate::questions::Covers>>,
    #[serde(skip)]
    pub(crate) readable: bool,
    // who chose each reaction on the rows shown, room and thread, by seq
    // and emoji: what a chip's tooltip names
    #[serde(skip)]
    pub(crate) reactors: Reactors,
    #[serde(skip)]
    pub(crate) reactors_followed: Option<view::Standing>,
    #[serde(default)]
    pub(crate) reader: Option<u64>,
    #[serde(skip)]
    pub(crate) closed: BTreeMap<u64, KeptThread>,
    #[serde(skip)]
    pub(crate) busy: Reread<Option<conversations_contract::Holder>>,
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
    pub(crate) pages: usize,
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
    #[serde(default)]
    pub(crate) pages: usize,
    #[serde(skip)]
    pub(crate) paging: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) followed: Option<crate::questions::Followed<crate::questions::ThreadCovers>>,
    #[serde(skip)]
    pub(crate) readable: bool,
    #[serde(skip)]
    pub(crate) busy: Reread<Option<conversations_contract::Holder>>,
    #[serde(skip)]
    pub(crate) links: crate::linked::ThreadLinks,
    #[serde(skip)]
    pub(crate) cursor: Cursor,
    #[serde(skip)]
    pub(crate) drawn: RefCell<Drawn>,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Layout {
    #[serde(skip, default = "root_size")]
    pub(crate) rem: f32,
    /// where the pointer last pressed: a menu opens there
    pub(crate) press: (f32, f32),
    /// the room composer's height: the timeline's last rows scroll up from under it
    #[serde(skip)]
    pub(crate) composer: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            rem: root_size(),
            press: (0., 0.),
            composer: 0.,
        }
    }
}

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
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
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
    /// what the network holds of a sealed message
    Proof,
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

/// A thread as a message opens it: its root, and the reply it lands on (0: one with no number yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InThread {
    pub(crate) root: u64,
    pub(crate) reply: Option<u64>,
}

impl InThread {
    pub(crate) fn under(root: u64) -> Self {
        Self { root, reply: None }
    }

    pub(crate) fn of(seq: u64, thread: Option<u64>) -> Self {
        match thread {
            Some(root) => Self {
                root,
                reply: Some(seq),
            },
            None => Self::under(seq),
        }
    }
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
    Replies(InThread),
    Thread(InThread),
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
    /// the lock by a sealed message: what the network holds of it
    Proof,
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
}

pub(crate) fn key_spot(cx: &App) -> (f32, f32) {
    (cx.measure(|size| f32::from(size.width) - 16.), 96.)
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
