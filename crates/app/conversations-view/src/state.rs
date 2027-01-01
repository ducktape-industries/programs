//! State stored by the root view and its panes.
use conversations_contract::Principal;
use conversations_contract::{MsgRow, SomeReactors};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use view::prelude::*;
use view::sentence;

use crate::message::ChatMessage;
use view::accounts::{Accounts, Found, Names};
use view::stamped::Stamped;

#[derive(Serialize, Deserialize, Default)]
pub struct Conversation {
    #[serde(default)]
    pub(crate) slid: design::Slid,
    #[serde(skip)]
    pub(crate) shared: files_sealed::settings::Shared,
    #[serde(skip)]
    pub(crate) in_debug: bool,
    #[serde(skip)]
    pub(crate) origins: crate::origins::Origins,
    #[serde(skip)]
    pub(crate) working: Option<Entity<crate::working::Working>>,
    #[serde(skip)]
    pub(crate) work_said: design::Moves<String, String>,
    #[serde(skip)]
    pub(crate) heard: working_view::Heard,
    /// Whether the reader asked to feel an answer being written.
    #[serde(skip)]
    pub(crate) feels_writing: bool,
    #[serde(skip)]
    pub(crate) swipe: crate::swipe::Swipe,
    #[serde(skip)]
    pub(crate) previews: crate::previews::Previews,
    #[serde(skip)]
    pub(crate) linked: Option<Entity<crate::linked::Linked>>,
    #[serde(skip)]
    pub(crate) stood: design::Moves<String, crate::linked::Drawn>,
    #[serde(skip)]
    pub(crate) linkings: crate::linking::Linkings,
    #[serde(default)]
    pub(crate) offers: crate::offers::Offers,
    #[serde(default)]
    pub(crate) chat: view::Seat,
    #[serde(default)]
    pub(crate) agents: view::Seat,
    #[serde(default)]
    pub(crate) models: view::Seat,
    /// The program that keeps the network's accounts, whose screen shows who somebody is.
    #[serde(default)]
    pub(crate) accounts_kept: view::Seat,
    #[serde(skip)]
    pub(crate) quotes: crate::quoting::Quotes,
    #[serde(default)]
    pub(crate) folds: crate::folds::Folds,
    #[serde(skip)]
    pub(crate) full_width: bool,
    #[serde(default)]
    pub(crate) asked_full_width: bool,
    #[serde(default)]
    pub(crate) floats: bool,
    #[serde(skip)]
    pub(crate) ground: conversations_contract::frame::Ground,
    #[serde(skip)]
    pub(crate) fences: fence_view::Fences,
    #[serde(skip)]
    pub(crate) proposals: crate::proposals::Proposals,
    pub(crate) session: Session,
    // whether the host has handed a session yet: until it has, the panes draw their
    // placeholders, never "Not connected"
    #[serde(skip)]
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
    #[serde(skip)]
    pub(crate) began: Session,
    #[serde(skip)]
    pub(crate) statuses: crate::statuses::Statuses,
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
    pub(crate) drafts: crate::drafts::Drafts,
    #[serde(default)]
    pub(crate) writer: Option<u64>,
    #[serde(skip)]
    pub(crate) records: crate::kept_drafts::Records,
    #[serde(skip)]
    pub(crate) account_drafts: crate::account_drafts::AccountDrafts,
    #[serde(default)]
    pub(crate) delivery_number: u64,
    #[serde(skip)]
    pub(crate) next_name: crate::delivery::NextName,
    #[serde(skip)]
    pub(crate) outbox: crate::delivery::Outbox,
    #[serde(skip)]
    pub(crate) due: Option<u64>,
    #[serde(skip)]
    pub(crate) by_id: BTreeMap<String, view::Standing>,
    #[serde(skip)]
    pub(crate) web_pages: crate::web_pages::WebPages,
    /// the line over the room: what was last refused, until it was read or the reader moves on
    pub(crate) notice: String,
    pub(crate) layout: Layout,
    #[serde(skip)]
    pub(crate) lift: crate::ui::phone::lifted::Lift,
    #[serde(default)]
    pub(crate) reads: crate::read::Reads,
    #[serde(default)]
    pub(crate) hosted: crate::hosted::Hosted,
    #[serde(skip)]
    pub(crate) opened: crate::sealed::Opened,
    #[serde(skip)]
    pub(crate) proof: crate::proof::Proof,
    #[serde(skip)]
    pub(crate) seals: crate::seals::Seals,
    #[serde(default)]
    pub(crate) tag: Option<String>,
    #[serde(skip)]
    pub(crate) offered: crate::accessories::Offered,
    #[serde(skip)]
    pub(crate) named: crate::named::Named,
    #[serde(skip)]
    pub(crate) framing: Option<view::methods::Framing>,
    /// The embedder's `Given::start`.
    #[serde(skip)]
    pub(crate) embedder_start: u64,
    #[serde(skip)]
    pub(crate) root_handed: Option<MsgRow>,
    #[serde(default)]
    pub(crate) inline: bool,
    /// Whether what embeds this frame is itself in a card, cut off at the card's edge.
    #[serde(default)]
    pub(crate) in_a_card: bool,
    /// Whether a link's card frames it itself, by a link in conversations' own form.
    #[serde(default)]
    pub(crate) a_cards_own: bool,
    #[serde(default)]
    pub(crate) routed: Option<(String, u64)>,
    /// The route of a link that names no conversation, said where one would stand.
    #[serde(skip)]
    pub(crate) nowhere: Option<String>,
    #[serde(default)]
    pub(crate) routed_thread: Option<u64>,
    #[serde(skip)]
    pub(crate) route_landing: Option<crate::room::RouteLanding>,
    #[serde(skip)]
    pub(crate) stands: crate::stands::Stands,
    #[serde(default)]
    pub(crate) sight: crate::sight::Sight,
    #[serde(default)]
    pub(crate) intro: Option<String>,
    #[serde(skip)]
    pub(crate) posts: bool,
    #[serde(skip)]
    pub(crate) files_here: conversations_contract::frame::FilesHere,
    #[serde(default)]
    pub(crate) opens_latest: bool,
    #[serde(default)]
    pub(crate) tells: bool,
    #[serde(skip)]
    pub(crate) at_the_end: Option<conversations_contract::frame::AtTheEnd>,
    #[serde(default)]
    pub(crate) said_alone: bool,
    #[serde(default)]
    pub(crate) writes_to: Option<String>,
    pub(crate) menu: Option<Menu>,
    // the reaction whose choosers `Mode::Reactors` names
    #[serde(default)]
    pub(crate) reactors_of: String,
    #[serde(skip)]
    pub(crate) reactors_shown: Option<view::Paged<Principal, Conversation>>,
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
    pub(crate) stored: crate::programs::Programs,
    #[serde(skip)]
    pub(crate) rooms_shown: Rc<crate::links::Rooms>,
    #[serde(skip)]
    pub(crate) stored_followed: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) adding: Option<crate::custom::Adding>,
    #[serde(skip)]
    pub(crate) hovered: Option<Hovered>,
    /// the reader's day the chain's newest head falls on (days since the
    /// epoch, in the reader's zone): a phone's separator says "Today"
    #[serde(skip)]
    pub(crate) today: Option<u64>,
    #[serde(skip)]
    pub(crate) is_taken_over: bool,
    #[serde(skip)]
    pub(crate) opens_panes: bool,
    /// Whether the host has said which conversation it opened this view with, if any.
    #[serde(skip)]
    pub(crate) knows_its_place: bool,
    /// The message the arrows are on in the room, and in the thread.
    #[serde(skip)]
    pub(crate) timeline_cursor: Cursor,
    /// The item the arrows are on in the open message menu.
    #[serde(skip)]
    pub(crate) menu_cursor: usize,
    #[serde(skip)]
    pub(crate) menu_scroll: ScrollHandle,
    // the open message menu came from a right press: it hangs from the
    // press, not under the strip's ⋯
    #[serde(skip)]
    pub(crate) menu_at_pointer: bool,
    #[serde(skip)]
    pub(crate) host_copies_pictures: bool,
    /// Whether this app sends a file sealed and opens one, once it said so.
    #[serde(skip)]
    pub(crate) host_seals_files: Option<bool>,
    #[serde(skip)]
    pub(crate) host_reads_links: bool,
    #[serde(skip)]
    pub(crate) host_reads_pages: bool,
    #[serde(default)]
    pub(crate) host_draws_embeds: bool,
    #[serde(skip)]
    pub(crate) host_keeps_voices: bool,
    #[serde(skip)]
    pub(crate) host_plays_voices: bool,
    #[serde(skip)]
    pub(crate) host_draws_tokens: bool,
    #[serde(skip)]
    pub(crate) host_draws_ranges: bool,
    #[serde(skip)]
    pub(crate) host_selects_where_only_read: bool,
    #[serde(skip)]
    pub(crate) network_away: Option<view::methods::NetworkAway>,
    #[serde(skip)]
    pub(crate) voices: crate::voice::Voices,
    #[serde(skip)]
    pub(crate) menu_on: Option<crate::pressed_on::PressedOn>,
    /// The draft whose files the person is picking on this device.
    #[serde(skip)]
    pub(crate) picks_for: Option<String>,
    /// What was last copied, in the words the line over the messages answers with.
    #[serde(skip)]
    pub(crate) copied: String,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
    #[serde(skip)]
    pub(crate) copy: Option<CopyRange>,
    #[serde(skip)]
    pub(crate) find: Option<crate::find::RoomFind>,
    #[serde(default, with = "crate::handover")]
    pub(crate) timeline_drawn: Rc<RefCell<Drawn>>,
    #[serde(skip)]
    pub(crate) uploads: crate::attach::Uploads,
    #[serde(default)]
    pub(crate) files: Option<view::Entity<crate::attach::files::Files>>,
    // the picture a click opened whole over the room
    #[serde(skip)]
    pub(crate) enlarged: Option<crate::attach::Enlarged>,
    #[serde(skip)]
    pub(crate) up: Option<crate::attach::gallery::Up>,
    #[serde(skip)]
    pub(crate) opening: Option<crate::attach::Opening>,
    /// The files the host is keeping on this device and has not answered for.
    #[serde(skip)]
    pub(crate) downloading: BTreeSet<crate::attach::FileKey>,
    // what the attach button opened over its composer
    #[serde(skip)]
    pub(crate) picking: Option<crate::attach::picking::Picking>,
    #[serde(default)]
    pub(crate) framed: bool,
    /// Its embedder heads what it draws.
    #[serde(default)]
    pub(crate) titled: bool,
    #[serde(default)]
    pub(crate) closable: bool,
    #[serde(default)]
    pub(crate) frame_layout: view::methods::FrameLayout,
    #[serde(skip)]
    pub(crate) composer_keyboard: crate::compose::Keyboard,
    #[serde(default)]
    pub(crate) to_write: crate::compose::ToWrite,
    #[serde(default)]
    pub(crate) handed_in: crate::attach::handed_in::HandedIn,
    #[serde(skip)]
    pub(crate) replying: crate::compose::Replying,
    #[serde(skip)]
    pub(crate) standing: view::scroll::Keeper,
    #[serde(skip)]
    pub(crate) trust: Option<Entity<trust_view::Trust>>,
    #[serde(skip)]
    pub(crate) reporting: crate::reporting::Reporting,
    #[serde(default)]
    pub(crate) reports: crate::reports::Reports,
    #[serde(default)]
    pub(crate) saved_page: crate::saved_page::SavedPage,
    #[serde(skip)]
    pub(crate) message_policy: policy_view::Held,
    #[serde(skip)]
    pub(crate) typing: crate::typing::Typing,
    #[serde(skip)]
    pub(crate) telling: crate::heard::RoomTelling,
}

impl Conversation {}

/// A row opened at with less than a screenful under it, and the top its list rests at meanwhile.
pub(crate) struct ShortOfRows {
    pub(crate) stands: Aim,
    pub(crate) rests_at: Option<view::ListOffset>,
}

impl ShortOfRows {
    pub(crate) fn under(stands: Aim) -> Self {
        Self {
            stands,
            rests_at: None,
        }
    }
}

/// Whether the reader is still where the list was last sent, for the reply a landing waits for.
#[derive(Debug, Default, PartialEq)]
pub(crate) enum Stayed {
    /// The list was not heard from since.
    #[default]
    Unheard,
    At(Aim),
    WentOn,
}

impl Stayed {
    fn heard(self, stands: Option<Aim>) -> Self {
        match (self, stands) {
            (Self::Unheard, Some(stands)) => Self::At(stands),
            (Self::At(was), Some(stands)) if was != stands => Self::WentOn,
            (held, _) => held,
        }
    }

    fn sent(self, to: &Aim) -> Self {
        match (self, to) {
            (Self::WentOn, _) | (_, Aim::End | Aim::Posted) => Self::WentOn,
            (Self::Unheard | Self::At(_), _) => Self::Unheard,
        }
    }
}

#[derive(Default)]
pub struct Drawn {
    pub(crate) list: Option<(Shape, view::ListState)>,
    pub(crate) stayed: Stayed,
    /// The message the reader was brought to, for as long as these rows are drawn.
    pub(crate) opened_on: Option<u64>,
    pub(crate) aim: Option<Aim>,
    pub(crate) stood_before_a_tag: Option<Aim>,
    pub(crate) short_of_rows_below: Option<ShortOfRows>,
    pub(crate) keys: Vec<String>,
    /// The code before had heard from this list where it stands.
    pub(crate) was_laid: bool,
    pub(crate) shown: std::ops::Range<usize>,
    pub(crate) first_shown_unless_at_foot: Option<String>,
    pub(crate) last_shown: Option<String>,
    /// The list was heard to rest with its first row, or some of it, out of sight: it is taller than its pane.
    pub(crate) rested_past_its_top: bool,
    pub(crate) folded: Option<Folded>,
    pub(crate) projected: Option<crate::bursts::Projected>,
    pub(crate) stood: design::Stood,
    pub(crate) newest: Option<String>,
    pub(crate) arriving: Option<Arriving>,
    pub(crate) first_post: Option<FirstPost>,
    pub(crate) listing: Option<crate::listing::Listing>,
    pub(crate) ends: crate::listing::Ends,
    /// A line said here who is at work. Its room stays until the reader leaves, so that what they read
    /// over it stands still as the work is over.
    pub(crate) had_a_line_of_work: bool,
    // whether each agent was at work, and the message its newest face stood beside
    pub(crate) stirred: design::Moves<u64, (bool, String)>,
    pub(crate) telling: crate::heard::Telling,
}

impl Drawn {
    pub(crate) fn holds_the_rows_of(&self, event: &view::ListScrollEvent) -> bool {
        self.list.is_some() && event.count == self.keys.len()
    }

    pub(crate) fn is_laid(&self) -> bool {
        self.was_laid || !self.shown.is_empty()
    }

    pub(crate) fn in_sight(&self) -> &[String] {
        self.keys.get(self.shown.clone()).unwrap_or_default()
    }

    /// Goes to the row of a message a link in these rows named.
    pub(crate) fn brings_to(&mut self, message: u64, row: Aim) {
        let mut under_another = self.in_sight().iter().skip(1);
        let is_seen_under_another = under_another.any(|key| row.row() == Some(key.as_str()));
        if !is_seen_under_another {
            self.opened_on = Some(message);
        }
        self.aim = Some(row);
    }

    pub(crate) fn lands_under(&mut self, root: Option<&str>) {
        self.stayed = Stayed::Unheard;
        let holds_the_root = self.keys.iter().any(|key| root == Some(key.as_str()));
        let list = self.list.as_ref().filter(|_| holds_the_root);
        if let Some((_, state)) = list {
            state.pause_following_tail();
        }
    }

    pub(crate) fn takes_its_aim(&mut self) -> Option<Aim> {
        let aim = self.aim.take()?;
        self.short_of_rows_below = None;
        self.stayed = std::mem::take(&mut self.stayed).sent(&aim);
        Some(aim)
    }

    /// Whether the list goes on though the room let go of the rows under its reader, or of its place
    /// at its newest: another in its place would take them back to where they were last heard to
    /// stand. Rested at its very end it does not, since a page that lands under its last row would
    /// push that up.
    pub(crate) fn goes_on_off_its_tail(&self) -> bool {
        let held = self.list.as_ref().map(|(held, _)| *held);
        matches!(held, Some(Shape::Tail | Shape::Flow | Shape::OffItsTail))
            && !self.rests_at_its_end()
    }

    /// Whether the list rests past its last row: read down to there, or sent there and not laid yet.
    /// Rows that come under the last one now would push up what is read.
    pub(crate) fn rests_at_its_end(&self) -> bool {
        self.list.as_ref().is_some_and(|(_, state)| {
            let rows = state.item_count();
            rows > 0 && state.logical_scroll_top().item_ix >= rows
        })
    }

    /// The newest message of the run folded into the row `key`, which goes by the run's first.
    pub(crate) fn newest_folded_at(&self, key: &str) -> Option<u64> {
        let run = self.listing.as_ref()?.groups.get(key)?;
        (!run.expanded).then_some(*run.held.end())
    }

    /// The list came to rest on these rows: whether that changes what is drawn, since the post that came
    /// there left it or its first row was not known to be out of sight. A list that hangs from its foot and
    /// rests there names no row, and its newest is in sight.
    pub(crate) fn rested(&mut self, event: &view::ListScrollEvent) -> bool {
        let of_these_rows = self.holds_the_rows_of(event);
        let is_past_its_top = of_these_rows && self.rests_past_its_top();
        let is_first_heard_past_it = is_past_its_top && !self.rested_past_its_top;
        if of_these_rows {
            self.first_shown_unless_at_foot = self.keys.get(event.visible_range.start).cloned();
            let shown = self.keys.get(event.visible_range.clone());
            self.last_shown = shown.and_then(<[String]>::last).cloned();
            let short = self.short_of_rows_below.take();
            self.short_of_rows_below = short.and_then(|short| self.still_short(short, event));
            self.stayed = std::mem::take(&mut self.stayed).heard(self.stood_at());
            self.rested_past_its_top |= is_past_its_top;
        }
        let rests_at_foot = event.visible_range.start >= event.count;
        let shown = (self.keys.get(event.visible_range.clone())).unwrap_or_default();
        let left = |id: &String| of_these_rows && !rests_at_foot && !shown.contains(id);
        let has_arrived = self.arriving.take_if(|post| left(&post.id)).is_some();
        let has_come = self.first_post.take_if(|post| left(&post.id)).is_some();
        has_arrived | has_come | is_first_heard_past_it
    }

    /// A list that hangs from its foot and rests there names no row, and so tells nothing of its first.
    fn rests_past_its_top(&self) -> bool {
        self.list.as_ref().is_some_and(|(_, state)| {
            let top = state.logical_scroll_top();
            let is_past = top.item_ix > 0 || top.offset_in_item > px(0.);
            is_past && top.item_ix < state.item_count()
        })
    }

    fn still_short(
        &self,
        short: ShortOfRows,
        event: &view::ListScrollEvent,
    ) -> Option<ShortOfRows> {
        let (_, state) = self.list.as_ref()?;
        let top = state.logical_scroll_top();
        let has_rows_below = event.visible_range.end < event.count;
        let is_moved_by_its_reader = short.rests_at.is_some_and(|rested| rested != top);
        let is_done = has_rows_below || is_moved_by_its_reader;
        (!is_done).then_some(ShortOfRows {
            rests_at: Some(top),
            ..short
        })
    }

    pub(crate) fn gives_way_to(&mut self, shape: Shape) {
        let was = self.list.as_ref().map(|(held, _)| *held);
        match (was, shape) {
            (
                Some(Shape::Tail | Shape::Flow | Shape::OffItsTail | Shape::Landed),
                Shape::Tagged,
            ) => {
                self.stood_before_a_tag = self.stood_at();
            }
            (Some(Shape::Tail | Shape::Flow | Shape::OffItsTail), Shape::Landed) => {
                self.aim = self.aim.take().or_else(|| self.stood_at());
            }
            (Some(Shape::Tagged), Shape::Tail | Shape::Flow | Shape::Landed) => {
                let stood = self.stood_before_a_tag.take();
                self.aim = self.aim.take().or(stood);
            }
            (Some(Shape::Landed | Shape::OffItsTail), Shape::Tail | Shape::Flow) => {
                let opened_at = self.short_of_rows_below.take().map(|short| short.stands);
                let stands = opened_at.or_else(|| {
                    let (row, offset) = self.row_the_reader_stands_at()?;
                    Some(Aim::Anchor(row, offset))
                });
                self.aim = self.aim.take().or(stands);
            }
            _ => {}
        }
    }

    /// Where the reader stands, or is to stand once the row is here.
    pub(crate) fn reader_stands(&self) -> Option<Aim> {
        let short = self.short_of_rows_below.as_ref();
        let is_to = self.aim.as_ref().or(short.map(|short| &short.stands));
        is_to.cloned().or_else(|| self.stood_at())
    }

    /// A list that let go of its end and was not moved since rests there, past its last row.
    pub(crate) fn stood_at(&self) -> Option<Aim> {
        let (_, state) = self.list.as_ref()?;
        if state.is_following_tail() {
            return Some(Aim::End);
        }
        let top = state.logical_scroll_top();
        let at_top = self.keys.get(top.item_ix).cloned();
        let stands = at_top.map(|row| Aim::Anchor(row, f32::from(top.offset_in_item)));
        Some(stands.unwrap_or(Aim::End))
    }

    pub(crate) fn row_the_reader_stands_at(&self) -> Option<(String, f32)> {
        let (_, state) = self.list.as_ref()?;
        let listing = self.listing.as_ref()?;
        let top = state.logical_scroll_top();
        let is_among_them = top.item_ix < listing.lead() + listing.places.len();
        let stands = is_among_them && !state.is_following_tail();
        let key = self.keys.get(top.item_ix).filter(|_| stands)?;
        Some((key.clone(), f32::from(top.offset_in_item)))
    }

    pub(crate) fn first_place_shown(&self) -> Option<usize> {
        let (listing, shown) = (
            self.listing.as_ref()?,
            self.first_shown_unless_at_foot.as_ref()?,
        );
        let row = self.keys.iter().position(|key| key == shown)?;
        let place = row.saturating_sub(listing.lead());
        (place < listing.places.len()).then_some(place)
    }

    /// A list that comes onto the screen shows every row in its place.
    pub(crate) fn stands(&mut self, cx: &App) {
        let comes_onto_the_screen = !self.stood.until(cx);
        if comes_onto_the_screen {
            self.arriving = None;
        }
        let comes_back = |post: &mut FirstPost| comes_onto_the_screen && post.has_begun();
        self.first_post.take_if(comes_back);
    }
}

/// The post that just came to a list's foot and rises into its place there.
pub(crate) struct Arriving {
    pub(crate) id: String,
    pub(crate) own: bool,
}

/// The only post of a room. To a reader who looked at nothing there yet it comes word by word, and its words
/// stay drawn each by itself until the row leaves the screen, so that no line breaks anew in sight.
#[derive(Default)]
pub(crate) struct FirstPost {
    pub(crate) id: String,
    pub(crate) asking: Option<view::Task<()>>,
    /// Whether the reader had looked at the room before this post was drawn, once the centre said. A press
    /// on the room's row reads it through and looks at none of it, which leaves the post's notice unread.
    pub(crate) was_looked_at: Option<bool>,
    /// The host drew it before the reader. It plays no `enter` in the first drawing of a view.
    pub(crate) is_in_sight: bool,
}

impl FirstPost {
    pub(crate) fn has_begun(&self) -> bool {
        self.is_in_sight && self.was_looked_at == Some(false)
    }
}

/// Where a pane's list is to go, held until the row it names is in the list.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) enum Aim {
    End,
    Posted,
    Row(String),
    /// The foot of a row at the foot of the pane, though the row fills the pane. A list shows its
    /// top row from the row's head, so there it goes to the row over it first.
    Foot(String),
    Anchor(String, f32),
}

impl Aim {
    pub(crate) fn row(&self) -> Option<&str> {
        match self {
            Aim::Row(id) | Aim::Foot(id) | Aim::Anchor(id, _) => Some(id),
            Aim::End | Aim::Posted => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Tail,
    Flow,
    /// The list of a room at its newest that let go of those rows, in the hands of its reader still.
    OffItsTail,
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
    pub(crate) forming: u64,
    pub(crate) story: u64,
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
    pub(crate) held_above: bool,
    // the oldest row held, while older ones remain and it only says how the first drawn one opens
    pub(crate) held_back: Option<MsgRow>,
    pub(crate) opened_on: Option<u64>,
    pub(crate) said_alone: bool,
    pub(crate) rows: Vec<MsgRow>,
    pub(crate) names: Names,
    pub(crate) rooms: Rc<crate::links::Rooms>,
    pub(crate) stored: crate::programs::Programs,
    pub(crate) facts: crate::origins::Facts,
    pub(crate) origin_labels: crate::origins::PlaceLabels,
    pub(crate) read: Option<crate::message::ReadTo>,
    pub(crate) lay: crate::message::Lay,
    pub(crate) around: crate::message::Around,
    pub(crate) zone: u64,
    pub(crate) spoken: sentence::Spoken,
    pub(crate) today: Option<u64>,
    pub(crate) locks: crate::sealed::Locks,
    pub(crate) messages: Rc<[ChatMessage]>,
    pub(crate) closing: Vec<Closing>,
}

/// The place a deleted message leaves in its list, below as many messages as stand above it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Closing {
    pub(crate) id: String,
    pub(crate) above: usize,
    pub(crate) time: u64,
}

impl Conversation {
    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.enlarged.is_some() {
            self.enlarge(None);
            return;
        }
        if self.adding.take().is_some() {
            return;
        }
        if self.picking.take().is_some() {
            return;
        }
        if self.menu.take().is_some() {
            return;
        }
        self.message_policy.close_sheet(cx);
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Room {
    #[serde(skip)]
    pub(crate) filter: Option<crate::tagged::Filter>,
    #[serde(skip)]
    pub(crate) answers: crate::forming::Answers,
    #[serde(skip)]
    pub(crate) telling: crate::story::Telling,
    #[serde(skip)]
    pub(crate) under_way: Option<Pane>,
    #[serde(skip)]
    pub(crate) spare: Option<usize>,
    pub(crate) id: String,
    #[serde(skip)]
    pub(crate) access: Reread<Option<conversations_contract::Access>>,
    #[serde(skip)]
    pub(crate) afar: Vec<u64>,
    #[serde(skip)]
    pub(crate) afar_followed: Option<view::Standing>,
    #[serde(skip)]
    pub(crate) head_followed: Option<view::Standing>,
    #[serde(skip)]
    pub(crate) switches: Reread<Vec<(conversations_contract::Switch, bool)>>,
    #[serde(skip)]
    pub(crate) seal_followed: Option<crate::seals::Followed>,
    #[serde(skip)]
    pub(crate) starts: crate::message::Starts,
    #[serde(skip)]
    pub(crate) starts_followed: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) reply: crate::sealed_heard::SealedReply,
    pub(crate) messages: Loadable<Stamped<Vec<MsgRow>>>,
    /// Its rows, or why they cannot be read, were on the screen already.
    #[serde(skip)]
    pub(crate) was_shown: bool,
    #[serde(default)]
    pub(crate) threads: crate::threads::Threads,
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
    // by its root, the thread the view around this one is being asked to open beside it
    #[serde(skip)]
    pub(crate) pressed_threads: BTreeMap<u64, view::Task<()>>,
    #[serde(skip)]
    pub(crate) older: Option<view::Task<()>>,
    /// why the last read of older messages failed, until one lands: the
    /// phone says it at the list's end (Expo's), the desktop as its notice
    #[serde(skip)]
    pub(crate) older_failed: Option<String>,
    #[serde(skip)]
    pub(crate) newer: Option<view::Task<()>>,
    /// The rows around a message a link names are being read, the reader still among those held.
    #[serde(default)]
    pub(crate) lands: Option<crate::room::Lands>,
    /// The thread the timeline is first drawn with, by its root, until it is.
    #[serde(skip)]
    pub(crate) opens_with: Option<u64>,
    #[serde(skip)]
    pub(crate) read_to: u64,
    /// opened around a landing seq: the window may not reach the head
    pub(crate) landed: bool,
    /// Rows newer than those held may stand: the window was read around a landing, or let go of its
    /// newest rows.
    #[serde(default)]
    pub(crate) has_newer: bool,
    #[serde(default)]
    pub(crate) target: u64,
    #[serde(default)]
    pub(crate) focused: Option<(Pane, u64)>,
    #[serde(default)]
    pub(crate) card_opens: view::CardOpens,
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
    #[serde(skip)]
    pub(crate) spoken: crate::spoken::Spoken,
    #[serde(skip)]
    pub(crate) voices_followed: Option<view::Standing>,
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
    pub(crate) has_older: bool,
    pub(crate) has_newer: bool,
    pub(crate) anchor: Option<Anchor>,
}

pub use view::scroll::Anchor;

pub(crate) type Reactors = BTreeMap<u64, BTreeMap<String, SomeReactors>>;

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThreadScroll {
    Reading,
    #[default]
    AtEnd,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Thread {
    pub(crate) root: u64,
    pub(crate) scroll: ThreadScroll,
    pub(crate) target: u64,
    pub(crate) root_row: Stamped<Option<MsgRow>>,
    pub(crate) replies: Loadable<Stamped<Vec<MsgRow>>>,
    pub(crate) has_older: bool,
    /// opened on a reply far from its newest: the replies held may not reach it
    pub(crate) has_newer: bool,
    #[serde(skip)]
    pub(crate) older: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) older_failed: bool,
    #[serde(skip)]
    pub(crate) newer: Option<view::Task<()>>,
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
    #[serde(with = "crate::handover")]
    pub(crate) drawn: Rc<RefCell<Drawn>>,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Layout {
    #[serde(skip, default = "root_size")]
    pub(crate) rem: f32,
    #[serde(skip)]
    pub(crate) window: (f32, f32),
    /// where the pointer last pressed: a menu opens there
    pub(crate) press: (f32, f32),
    #[serde(skip, default = "pointed_at")]
    pub(crate) ladder: design::Ladder,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            rem: root_size(),
            window: (0., 0.),
            press: (0., 0.),
            ladder: pointed_at(),
        }
    }
}

fn root_size() -> f32 {
    view::design::ROOT as f32
}

fn pointed_at() -> design::Ladder {
    design::POINTER
}

impl Layout {
    pub(crate) fn narrow(&self) -> bool {
        self.ladder.touch & self.ladder.narrow
    }

    pub(crate) fn pixels(&self, size: view::Rems) -> f32 {
        f32::from(size.to_pixels(px(self.rem)))
    }

    pub(crate) fn corner(&self, at: (f32, f32), size: Option<(f32, f32)>) -> design::Corner {
        let pair = |(x, y): (f32, f32)| view::Size {
            width: px(x),
            height: px(y),
        };
        let at = view::Point {
            x: px(at.0),
            y: px(at.1),
        };
        design::Corner::of(at, pair(size.unwrap_or_default()), pair(self.window))
    }

    pub(crate) fn pressed(&self) -> Spot {
        Spot::Window(self.press)
    }

    pub(crate) fn pressed_by(&mut self, click: &view::ClickEvent) -> Spot {
        match click {
            view::ClickEvent::Keyboard(_) => Spot::Keys,
            by_hand => self.press_at(by_hand.position()),
        }
    }

    pub(crate) fn press_at(&mut self, at: view::Point<Pixels>) -> Spot {
        self.press = (at.x.into(), at.y.into());
        self.pressed()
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
    /// chosen by the keys or a screen reader: the floating actions stay open
    Toolbar,
    Lifted,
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
    /// The message's words, of which a person on a phone chooses some.
    Selecting,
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
    pub(crate) mode: Mode,
    pub(crate) at: (f32, f32),
    #[serde(default)]
    pub(crate) keyed: bool,
    #[serde(skip)]
    pub(crate) sent: bool,
    #[serde(default)]
    pub(crate) words: Option<TextField>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Spot {
    Window((f32, f32)),
    Keys,
}

impl Menu {
    pub(crate) fn new(pane: Pane, seq: u64, mode: Mode, from: Spot) -> Menu {
        let (at, keyed) = match from {
            Spot::Window(at) => (at, false),
            Spot::Keys => ((0., 0.), true),
        };
        Menu {
            pane,
            seq,
            mode,
            at,
            keyed,
            sent: false,
            words: None,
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
/// its content (0) or one of its controls (`ui::message::controls`). The
/// newest message until the arrows move.
#[derive(Clone, Default, Debug)]
pub struct Cursor {
    pub(crate) id: Option<String>,
    pub(crate) cell: usize,
}

impl Cursor {
    pub(crate) fn on(id: String) -> Self {
        Self {
            id: Some(id),
            cell: 0,
        }
    }
}

/// The message row under the pointer, or its action strip (`strip`): the
/// strip hangs over the row above and occludes it, so the row itself
/// is not hovered while the pointer is on the strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hovered {
    pub(crate) key: (Pane, u64),
    pub(crate) strip: bool,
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
    /// what stands folded under this key: an answer's steps, or the cards past its first ones
    Unfold(String),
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
    /// what the embedder draws in one slot of the row: the press is told back to it, by the
    /// message's id, since posts on their way share the seq 0
    Accessory {
        message: String,
        slot: conversations_contract::frame::Slot,
    },
}

impl Conversation {
    pub(crate) fn has_the_menu(&self, key: (Pane, u64)) -> bool {
        (self.menu.as_ref()).is_some_and(|menu| (menu.pane, menu.seq) == key)
    }

    pub(crate) fn cursor(&self, pane: Pane) -> Cursor {
        match pane {
            Pane::Timeline => self.timeline_cursor.clone(),
            Pane::Thread(root) => {
                let thread = self.thread(root);
                thread
                    .map(|thread| thread.cursor.clone())
                    .unwrap_or_default()
            }
        }
    }

    pub(crate) fn set_cursor(&mut self, pane: Pane, cursor: Cursor) {
        match pane {
            Pane::Timeline => self.timeline_cursor = cursor,
            Pane::Thread(root) => {
                let threads = self.room.as_ref().map(|room| &room.threads);
                if let Some(mut thread) = threads.and_then(|threads| threads.get_mut(root)) {
                    thread.cursor = cursor;
                }
            }
        }
    }

    pub(crate) fn drawn(&self, pane: Pane) -> Rc<RefCell<Drawn>> {
        match pane {
            Pane::Timeline => self.timeline_drawn.clone(),
            Pane::Thread(root) => {
                let thread = self.thread(root);
                thread
                    .map(|thread| thread.drawn.clone())
                    .unwrap_or_default()
            }
        }
    }

    pub(crate) fn thread(&self, root: u64) -> Option<std::cell::Ref<'_, Thread>> {
        self.room.as_ref()?.threads.get(root)
    }

    pub(crate) fn panes(&self) -> Vec<Pane> {
        let threads = self.room.iter().flat_map(|room| room.threads.roots());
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
    pub(crate) told: design::Told,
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

/// The messages Shift takes to copy; with no `head` none yet, only where Shift starts, and nothing shows.
#[derive(Clone, Copy, Debug)]
pub struct CopyRange {
    pub(crate) pane: Pane,
    pub(crate) anchor: u64,
    pub(crate) head: Option<u64>,
}

impl CopyRange {
    pub(crate) fn starts_at(pane: Pane, anchor: u64) -> Self {
        Self {
            pane,
            anchor,
            head: None,
        }
    }

    pub(crate) fn holds(&self, pane: Pane, seq: u64) -> bool {
        let taken = |head: u64| seq >= self.anchor.min(head) && seq <= self.anchor.max(head);
        self.pane == pane && self.head.is_some_and(taken)
    }
}
