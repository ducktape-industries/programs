//! State stored by the root view and its panes.
use crate::ChannelInfo;
use chat::{MemberRow, Principal};
use conversations::MsgRow;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use view::prelude::*;

use crate::composer::{Draft, Place};
use crate::message::ChatMessage;
use crate::stamped::Stamped;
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
    pub(crate) post_debug: crate::post_debug::PostDebug,
    #[serde(skip)]
    pub(crate) origins: crate::origins::Origins,
    #[serde(skip)]
    pub(crate) previews: crate::previews::Previews,
    #[serde(skip)]
    pub(crate) huddles: crate::huddles::Huddles,
    #[serde(skip)]
    pub(crate) quotes: crate::quoting::Quotes,
    #[serde(skip)]
    pub(crate) folds: crate::folds::Folds,
    #[serde(skip)]
    pub(crate) settings: crate::settings::Settings,
    #[serde(default)]
    pub(crate) threads_open: crate::threads_open::ThreadsOpening,
    #[serde(skip)]
    pub(crate) answers_after_a_thread_closed: Thread,
    #[serde(skip)]
    pub(crate) peek: crate::peek::Peek,
    #[serde(skip)]
    pub(crate) armor: crate::armored::Armoring,
    #[serde(skip)]
    pub(crate) specs: crate::specs::Specs,
    #[serde(skip)]
    pub(crate) proposals: crate::proposals::Proposals,
    pub(crate) session: Session,
    // whether the host has handed a session yet: until it has, the panes draw their
    // placeholders, never "Not connected"
    #[serde(skip)]
    pub(crate) session_heard: bool,
    #[serde(skip)]
    pub(crate) names: Loadable<Names>,
    /// whom each agent of the roster answers besides its manager, by
    /// number, as identity keeps it
    #[serde(skip)]
    pub(crate) ownerships: Loadable<BTreeMap<u64, identity::Ownership>>,
    #[serde(skip)]
    pub(crate) faces: Faces,
    #[serde(skip)]
    pub(crate) accounts: view::LiveAll<identity::Account>,
    #[serde(skip)]
    pub(crate) narrowed: view::LiveAll<(u64, identity::Ownership)>,
    #[serde(skip)]
    pub(crate) linked: BTreeMap<conversations::LinkId, String>,
    pub(crate) channels: Loadable<Vec<ChannelInfo>>,
    /// what the reader chose for each room's notices, read while the
    /// details are open; a room not named is at its default
    #[serde(skip)]
    pub(crate) choices: Loadable<BTreeMap<String, crate::choices::Choice>>,
    #[serde(skip)]
    pub(crate) managed_choices: Loadable<Vec<(u64, crate::choices::Choice)>>,
    #[serde(skip)]
    pub(crate) switches: BTreeMap<String, Loadable<Vec<(conversations::Switch, bool)>>>,
    pub(crate) room: Option<Room>,
    #[serde(skip)]
    pub(crate) inbox: Option<Entity<crate::inbox::Inbox>>,
    #[serde(default)]
    pub(crate) inbox_open: bool,
    #[serde(default)]
    pub(crate) inbox_side: Option<f32>,
    pub(crate) drafts: BTreeMap<String, Draft>,
    /// the banner over the room: the last refusal, until the reader moves on
    pub(crate) notice: String,
    #[serde(skip)]
    pub(crate) seals: crate::sealing::Seals,
    pub(crate) search: Search,
    pub(crate) create: Option<ChannelCreate>,
    pub(crate) dm_pick: Option<DmPick>,
    pub(crate) browse: Option<Browse>,
    #[serde(skip)]
    pub(crate) invite_ask: Option<InviteAsk>,
    pub(crate) details: Option<Details>,
    pub(crate) layout: Layout,
    pub(crate) reads: Reads,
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
    pub(crate) stored: conversations::view::Stored,
    #[serde(skip)]
    pub(crate) adding: Option<crate::custom::Adding>,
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
    #[serde(skip)]
    pub(crate) posted: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) seated: Option<BTreeSet<String>>,
    #[serde(skip)]
    pub(crate) seated_asked: Vec<String>,
    #[serde(skip)]
    pub(crate) order: Vec<crate::room_list::Entry>,
    #[serde(skip)]
    pub(crate) order_kept: Option<String>,
    // the sidebar's channel rows where layout last put them, and the row held down to drag
    #[serde(skip)]
    pub(crate) drawn_rows: crate::room_list::Drawn,
    #[serde(skip)]
    pub(crate) drag: Option<crate::room_list::Drag>,
    // the block height each room's newest message last moved at, as this
    // session heard it: what `#` offers first
    #[serde(skip)]
    pub(crate) active: BTreeMap<String, u64>,
    // the room list's folders the reader closed, by path; kept on the device
    #[serde(default)]
    pub(crate) closed_folders: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) hovered: Option<Hovered>,
    #[serde(skip)]
    pub(crate) tapped: Option<(Pane, u64)>,
    /// The working conversation whose draft is open under its mark.
    #[serde(skip)]
    pub(crate) draft_open: Option<u64>,
    /// the reader's day the chain's newest head falls on (days since the
    /// epoch, in the reader's zone): a phone's separator says "Today"
    #[serde(skip)]
    pub(crate) today: Option<u64>,
    #[serde(skip)]
    pub(crate) opens_panes: bool,
    /// The room the arrows are on in the sidebar's list; the open room
    /// until they move.
    #[serde(skip)]
    pub(crate) rooms_cursor: Option<crate::room_list::Spot>,
    #[serde(skip)]
    pub(crate) dm_heads: crate::rooms::DmHeads,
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
    pub(crate) picture_pressed_for_menu: Option<crate::attach::FileKey>,
    #[serde(skip)]
    pub(crate) menu_picture: Option<crate::attach::FileKey>,
    // the menu of a room in the sidebar, while one is open
    #[serde(skip)]
    pub(crate) room_menu: Option<RoomMenu>,
    #[serde(skip)]
    pub(crate) notices_menu: Option<NoticesMenu>,
    /// The line over the room saying a copy landed: not a refusal, so not
    /// the `notice` banner.
    #[serde(skip)]
    pub(crate) confirmation: String,
    pub(crate) copy: Option<CopyRange>,
    #[serde(skip)]
    pub(crate) find: Option<crate::find::Find>,
    #[serde(skip)]
    pub(crate) timeline_drawn: RefCell<Drawn>,
    #[serde(skip)]
    pub(crate) no_thread_drawn: RefCell<Drawn>,
    /// the window's title last sent
    #[serde(skip)]
    pub(crate) title: Option<String>,
    /// the room last named to the host as the one shown (`host.showing`)
    #[serde(skip)]
    pub(crate) showing: Option<String>,
    /// the channel list read again while the one on screen stays
    #[serde(skip)]
    pub(crate) rereading_channels: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) catch_ups_asked: u64,
    // what chat blocks moved of the channel list since that read (`notifier::Moved`)
    #[serde(skip)]
    pub(crate) moved_channels: crate::notifier::Moved,
    // each draft file's put, by its draft and id: dropped, it stops
    #[serde(skip)]
    pub(crate) uploads: BTreeMap<(String, u64), view::Task<()>>,
    // what each file a message carries is, once read, by path and snapshot
    #[serde(skip)]
    pub(crate) shown_files: BTreeMap<(String, [u8; 32]), crate::attach::Shown>,
    #[serde(skip)]
    pub(crate) unread_files: BTreeMap<
        crate::attach::FileKey,
        (conversations::message::Attachment, crate::attach::Unread),
    >,
    #[serde(skip)]
    pub(crate) files_moved: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) files_seen: Option<files::BlobId>,
    #[serde(skip)]
    pub(crate) files_diffing: bool,
    #[serde(skip)]
    pub(crate) files_diff_again: bool,
    #[serde(skip)]
    pub(crate) files_turns: std::collections::VecDeque<crate::attach::FileKey>,
    #[serde(skip)]
    pub(crate) file_out: Option<crate::attach::FileKey>,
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
    // the rooms opened this session and left, by id
    #[serde(skip)]
    pub(crate) visited: BTreeMap<String, Visited>,
    #[serde(skip)]
    pub(crate) trail: Vec<crate::trail::Waypoint>,
    #[serde(default)]
    pub(crate) framed: bool,
    #[serde(default)]
    pub(crate) inline: bool,
    #[serde(default)]
    pub(crate) routed: Option<(String, u64)>,
    #[serde(skip)]
    pub(crate) titles: crate::titles::Titles,
    #[serde(skip)]
    pub(crate) standing: view::scroll::Keeper,
    // the widgets the open room names, what they show and what they read
    #[serde(skip)]
    pub(crate) widgets: crate::widget::Widgets,
    // who can edit the open room, and the message whose menu is open (`policies.rs`)
    #[serde(skip)]
    pub(crate) room_policy: policy_view::Editing,
    #[serde(skip)]
    pub(crate) message_policy: policy_view::Editing,
    // the open room's rules as its details read them (`rules.rs`)
    #[serde(skip)]
    pub(crate) rules: crate::rules::Rules,
    #[serde(skip)]
    pub(crate) typing: crate::typing::Typing,
    #[serde(skip)]
    pub(crate) questions_answered: bool,
    #[serde(skip)]
    pub(crate) listening_question: Option<crate::questions::Question>,
    #[serde(skip)]
    pub(crate) posted_question: Option<crate::questions::Question>,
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
        if self.enlarged.take().is_some() {
            return;
        }
        if self.adding.take().is_some() {
            return;
        }
        if std::mem::take(&mut self.settings.open) {
            return;
        }
        if self.close_peek() {
            return;
        }
        if self.menu.take().is_some()
            || self.create.take().is_some()
            || self.dm_pick.take().is_some()
            || self.browse.take().is_some()
        {
            return;
        }
        if self.message_policy.sheet.take().is_some() || self.room_policy.sheet.take().is_some() {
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
            Page::Room => self.back_from_room(cx),
            Page::Search => self.search_clear(),
            Page::Inbox => self.inbox_open = false,
            // a dialog above: closed first
            Page::New | Page::NewMessage | Page::Browse | Page::Rooms => {}
        }
    }

    /// The open room left: the list alone shows. Its draft stays in
    /// `drafts`; its reads were saved when it was chosen.
    pub(crate) fn close_room(&mut self) {
        self.keep_room();
        self.trail.clear();
        self.details = None;
        self.menu = None;
        self.copy = None;
        self.hovered = None;
        self.tapped = None;
        self.find = None;
        self.room_policy = Default::default();
        self.message_policy = Default::default();
    }
}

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
    pub(crate) filter: Option<u64>,
    pub(crate) thread: Option<(u64, Option<u64>)>,
    pub(crate) opened: Option<u64>,
    pub(crate) in_channel: Option<u64>,
}

pub struct Folded {
    pub(crate) stamps: RowStamps,
    // older rows than the oldest held remain: that row only says how the first drawn one opens
    pub(crate) held_above: bool,
    pub(crate) rows: Vec<MsgRow>,
    pub(crate) names: Names,
    pub(crate) rooms: crate::links::Rooms,
    pub(crate) facts: Vec<harness::PostFacts>,
    pub(crate) boundary: Option<u64>,
    pub(crate) zone: u64,
    pub(crate) messages: Rc<[ChatMessage]>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Room {
    #[serde(skip)]
    pub(crate) working: Live<crate::working::Work>,
    #[serde(skip)]
    pub(crate) working_limit: Option<u64>,
    pub(crate) id: String,
    pub(crate) messages: Loadable<Stamped<Vec<MsgRow>>>,
    pub(crate) members: Loadable<Vec<MemberRow>>,
    #[serde(default)]
    pub(crate) threads: BTreeMap<u64, Thread>,
    #[serde(skip)]
    pub(crate) pending: Stamped<Vec<MsgRow>>,
    pub(crate) has_older: bool,
    #[serde(default)]
    pub(crate) in_channel: Stamped<BTreeSet<u64>>,
    #[serde(skip)]
    pub(crate) placement_asked: BTreeSet<u64>,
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
    #[serde(skip)]
    pub(crate) deliveries: Deliveries,
    #[serde(skip)]
    pub(crate) linked: Option<bool>,
    #[serde(skip)]
    pub(crate) seal: Option<crate::sealing::Shared>,
    #[serde(skip)]
    pub(crate) seal_heard: bool,
    #[serde(default)]
    pub(crate) reader: Option<u64>,
    #[serde(skip)]
    pub(crate) kept_thread: Option<KeptThread>,
    // the reads of what blocks wrote still out, and what they read again
    #[serde(skip)]
    pub(crate) reading: usize,
    #[serde(skip)]
    pub(crate) unsettled: conversations::view::Written,
    #[serde(skip)]
    pub(crate) unread: conversations::view::Written,
    #[serde(skip)]
    pub(crate) row_read_at: BTreeMap<u64, u64>,
    #[serde(skip)]
    pub(crate) tail_read_at: u64,
    // the whole window read again, until it lands
    #[serde(skip)]
    pub(crate) rereading_all: bool,
    #[serde(skip)]
    pub(crate) busy: Live<Option<conversations::Holder>>,
    #[serde(skip)]
    pub(crate) filter: Option<crate::filters::Filter>,
    #[serde(skip)]
    pub(crate) rows_question: Option<(crate::questions::Question, crate::questions::RowsAsked)>,
    #[serde(skip)]
    pub(crate) members_question: Option<crate::questions::Question>,
    #[serde(skip)]
    pub(crate) reactors_question: Option<crate::questions::Question>,
}

#[derive(Default)]
pub struct KeptThread {
    pub(crate) root: u64,
    pub(crate) replies: Vec<MsgRow>,
    pub(crate) earlier: bool,
    pub(crate) has_more: bool,
    pub(crate) next: Option<Vec<u8>>,
    pub(crate) anchor: Option<Anchor>,
}

#[derive(Default)]
pub struct Visited {
    pub(crate) rows: Vec<MsgRow>,
    pub(crate) has_older: bool,
    pub(crate) members: Vec<MemberRow>,
    pub(crate) members_moved: bool,
    pub(crate) reactors: Reactors,
    pub(crate) in_channel: BTreeSet<u64>,
    pub(crate) threads: Vec<KeptThread>,
    pub(crate) closed_thread: Option<KeptThread>,
    pub(crate) anchor: Option<Anchor>,
    pub(crate) written: conversations::view::Written,
}

impl Visited {
    pub(crate) fn landing(&self) -> Option<u64> {
        let anchor = self.anchor.as_ref()?;
        let held = self.rows.iter().any(|row| row.message_id == anchor.id);
        (!held).then_some(anchor.seq)
    }
}

pub use view::scroll::Anchor;

// Who chose each reaction, by message seq and emoji.
pub(crate) type Reactors = BTreeMap<u64, BTreeMap<String, Vec<Principal>>>;

pub(crate) type Deliveries = BTreeMap<String, chat::PeerDelivery>;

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
    pub(crate) replies: Loadable<Stamped<Vec<MsgRow>>>,
    pub(crate) has_more: bool,
    pub(crate) next: Option<Vec<u8>>,
    #[serde(skip)]
    pub(crate) earlier: bool,
    #[serde(skip)]
    pub(crate) paging: Option<view::Task<()>>,
    /// the replies read again while the ones on screen stay
    #[serde(skip)]
    pub(crate) rereading: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) busy: Live<Option<conversations::Holder>>,
    #[serde(skip)]
    pub(crate) question: Option<crate::questions::Question>,
    #[serde(skip)]
    pub(crate) cursor: Cursor,
    #[serde(skip)]
    pub(crate) drawn: RefCell<Drawn>,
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
    // the name's folder chip as the field last held it (`room_list::chip`)
    #[serde(skip)]
    pub(crate) chip: Option<String>,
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

pub struct InviteAsk {
    pub(crate) target: crate::composer::Target,
    pub(crate) send: crate::composer::Send,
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
    pub(crate) pane: Option<Place>,
    #[serde(skip)]
    pub(crate) tallest: f32,
    /// the room composer's height: the timeline's last rows scroll up from under it
    #[serde(skip)]
    pub(crate) composer: f32,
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
            composer: 0.,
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
    pub(crate) fn pixels(&self, size: view::Rems) -> f32 {
        f32::from(size.to_pixels(px(self.rem)))
    }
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

    pub(crate) fn room(&self, fits: bool) -> Option<Place> {
        let pane = self.pane?;
        Some(match fits {
            true => Place {
                height: self.viewport.1.max(pane.height),
                ..pane
            },
            false => pane,
        })
    }

    pub(crate) fn placed(&mut self, pane: Place) -> bool {
        let pane = Place {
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
    #[serde(skip)]
    pub(crate) posted: BTreeMap<String, u64>,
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
    /// a long message's Show more or Show less, by the message's id
    Fold(String),
    /// a proposal's Approve: signs and sends its op as the reader
    Approve,
    /// a proposal's Decline
    Decline,
    /// a sent proposal's outcome, posted in its thread again
    PostOutcome,
    /// an agent's working mark: opens or closes that conversation's draft
    Draft(u64),
}

impl Chat {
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

    pub(crate) fn thread_beside(&self) -> Option<&Thread> {
        match self.threads_below() {
            true => None,
            false => self.room.as_ref()?.threads.values().next(),
        }
    }

    /// Where a popup the keys open sits: a key has no pointer position, so
    /// it takes the top-right of the pane's message list, inside the window.
    pub(crate) fn key_spot(&self, pane: Pane) -> (f32, f32) {
        let layout = self.layout.clamped();
        let (width, _) = layout.viewport;
        let side = match pane {
            Pane::Thread(_) => 0.,
            Pane::Timeline if self.details.is_some() && self.room.is_some() => layout.details,
            Pane::Timeline if self.thread_beside().is_some() => layout.thread,
            Pane::Timeline if self.widget_side_shown() => layout.details,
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
