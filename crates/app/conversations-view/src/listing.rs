//! A pane's list as both designs keep it (the desktop's grid and the
//! phone's rows draw over it): which rows it holds and under which keys,
//! the list state those keys splice, where a landed room opens, and the
//! intro, closing line and unread marker around the rows. A pane is laid once the conversation, or
//! its thread, moved (`Conversation::lay`), and the drawing reads how it lies.
use std::collections::BTreeMap;
use std::rc::Rc;

use conversations_contract::{MsgRow, frame::Row};
use view::methods::{ReadPart, WatchReadParts};
use view::motion::Motion;
use view::prelude::*;

use crate::message::{ChatMessage, Comes, day_label, day_of, new_day, unread_seq};
use crate::state::{FirstPost, ShortOfRows};
use crate::threads_open::ListFit;
use crate::{Aim, Arriving, Closing, Conversation, Drawn, Pane, Shape};
use view::design::Ladder;

const OWN_POST_RISES: f32 = 22.;

const POST_RISES: f32 = 8.;

impl Shape {
    fn of(chat: &Conversation, pane: Pane) -> Self {
        let room = chat.room.as_ref();
        let landed = room.is_some_and(|room| room.landed);
        let tagged = room.is_some_and(|room| room.filter.is_some());
        let goes_on = || chat.timeline_drawn.borrow().goes_on_off_its_tail();
        match (pane, tagged, landed) {
            (Pane::Thread(_), _, _) => Self::Thread,
            (Pane::Timeline, true, _) => Self::Tagged,
            (Pane::Timeline, false, true) if goes_on() => Self::OffItsTail,
            (Pane::Timeline, false, true) => Self::Landed,
            (Pane::Timeline, false, false) if chat.at_the_end.is_some() => Self::Flow,
            (Pane::Timeline, false, false) => Self::Tail,
        }
    }
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Tail | Self::Flow | Self::OffItsTail => "chat-message-rows",
            Self::Landed => "chat-landed-rows",
            Self::Thread => "chat-thread-rows",
            Self::Tagged => "chat-tagged-rows",
        }
    }
    fn alignment(self) -> ListAlignment {
        match self {
            Self::Tail | Self::OffItsTail | Self::Tagged => ListAlignment::Bottom,
            Self::Landed | Self::Thread | Self::Flow => ListAlignment::Top,
        }
    }
    fn follow(self, whole: bool) -> FollowMode {
        match (self, whole) {
            (Self::Tail | Self::Flow | Self::Tagged, _) | (Self::Thread, true) => FollowMode::Tail,
            (Self::OffItsTail | Self::Landed, _) | (Self::Thread, false) => FollowMode::Normal,
        }
    }
    /// Whether a list laid as `held` is this one still.
    fn goes_on_from(self, held: Self) -> bool {
        held == self || matches!((held, self), (Self::Tail | Self::Flow, Self::OffItsTail))
    }
}

impl Conversation {
    /// The id of the list that holds the messages of `pane`.
    pub(crate) fn list_of(&self, pane: Pane) -> &'static str {
        Shape::of(self, pane).id()
    }

    /// Whether the list `pane` was laid with is no longer the one it is to have, by where it rests.
    pub(crate) fn is_to_take_another_shape(&self, pane: Pane) -> bool {
        let shape = Shape::of(self, pane);
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        (drawn.list.as_ref()).is_some_and(|(held, _)| *held != shape)
    }

    pub(crate) fn has_places_for_rows(&self, messages: &[ChatMessage]) -> bool {
        self.room.as_ref().is_some_and(|room| {
            let is_silent = room.filter.is_none() && room.messages.ready().is_some();
            is_silent || !messages.is_empty()
        })
    }

    pub(crate) fn hosted_among(&self, pane: Pane, messages: &[ChatMessage]) -> &[Rc<Row>] {
        let has_places = pane == Pane::Timeline && self.has_places_for_rows(messages);
        let Some(room) = self.room.as_ref().filter(|_| has_places) else {
            return &[];
        };
        let rows = self.hosted.rows.as_slice();
        let is_whole = room.filter.is_none();
        let read = room.messages.ready().filter(|_| is_whole);
        let time_of = |row: Option<&MsgRow>| row.map(|row| row.time);
        let oldest = read.and_then(|read| time_of(read.first()).filter(|_| room.has_older));
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let held_back = drawn.folded.as_ref().and_then(|was| was.held_back.as_ref());
        let oldest = time_of(held_back).or(oldest);
        let newest = read.and_then(|read| time_of(read.last()).filter(|_| room.landed));
        let newer_than = |time: u64| rows.partition_point(|row| row.time > time);
        let from = newest.map_or(0, newer_than);
        let to = oldest.map_or(rows.len(), newer_than);
        &rows[from..to.max(from)]
    }

    pub(crate) fn thread_alone(&self) -> Option<u64> {
        self.alone().filter(|_| self.inline_post().is_none())
    }

    pub(crate) fn arrives(&self, pane: Pane, id: &str) -> bool {
        let drawn = self.drawn(pane);
        let arriving = &drawn.borrow().arriving;
        arriving.as_ref().is_some_and(|post| post.id == id)
    }

    pub(crate) fn rises(&self, pane: Pane, id: &str) -> Option<Motion> {
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let arriving = drawn.arriving.as_ref().filter(|post| post.id == id)?;
        let below = match arriving.own {
            true => OWN_POST_RISES,
            false => POST_RISES,
        };
        Some(design::arrives_from(below))
    }

    /// How far a message is that comes word by word, as an agent's does that is all a room holds, to a
    /// reader who looked at nothing there yet. It is hidden while either is not told yet, since one that stood
    /// whole could not begin again.
    pub(crate) fn comes_in_turn(&self, pane: Pane, message: &ChatMessage) -> Option<Comes> {
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let post = (drawn.first_post.as_ref()).filter(|post| post.id == message.id)?;
        let is_a_persons = self.names().kind(&message.from).is_some() && !message.agent;
        let stands_whole =
            is_a_persons || post.was_looked_at == Some(true) || !self.host_draws_ranges;
        let comes = match post.has_begun() {
            true => Comes::Turn(0),
            false => Comes::Hidden,
        };
        (!stands_whole).then_some(comes)
    }

    /// The post the timeline opens with where it is the only one of its room and another's.
    fn first_post(&self, pane: Pane, messages: &[ChatMessage]) -> Option<FirstPost> {
        let [post] = messages else { return None };
        let room = self.room.as_ref().filter(|_| pane == Pane::Timeline)?;
        let is_all_there_is = !room.has_older && !room.landed && room.filter.is_none();
        let is_a_room = crate::place::room(crate::place::address(&room.id)).is_some();
        let is_said = post.seq != 0 && !post.deleted && post.unlisted.is_none();
        let is_a_line = post.system.is_some() || post.joined;
        let is_the_readers = self.me().as_ref() == Some(&post.from);
        let comes = is_all_there_is && is_a_room && is_said && !is_a_line && !is_the_readers;
        comes.then(|| FirstPost {
            id: post.id.clone(),
            ..FirstPost::default()
        })
    }

    pub(crate) fn settle_first_post(&mut self, cx: &mut Context<Self>) {
        let mut drawn = self.timeline_drawn.borrow_mut();
        let post = (drawn.first_post.as_mut()).filter(|post| post.asking.is_none());
        let (Some(post), Some(room)) = (post, &self.room) else {
            return;
        };
        let at = crate::place::address(&room.id);
        let ask = vec![ReadPart {
            conversation: conversations_contract::link::path(&at, None).join("/"),
            thread: None,
        }];
        let of = post.id.clone();
        post.asking = Some(cx.follow::<WatchReadParts>(ask, move |chat, told, cx| {
            let was_looked_at = match told {
                Ok(parts) => {
                    let mut parts = parts.iter();
                    parts.any(|part| part.read_to.is_some() && part.unseen_notices == 0)
                }
                Err(refusal) => {
                    cx.log_refused("whether this room was read", &refusal);
                    true
                }
            };
            let mut drawn = chat.timeline_drawn.borrow_mut();
            if let Some(post) = drawn.first_post.as_mut().filter(|post| post.id == of) {
                post.was_looked_at.get_or_insert(was_looked_at);
                cx.notify();
            }
        }));
    }

    pub(crate) fn first_post_in_sight(&mut self, cx: &mut Context<Self>) {
        let mut drawn = self.timeline_drawn.borrow_mut();
        if let Some(post) = &mut drawn.first_post {
            post.is_in_sight = true;
            cx.notify();
        }
    }

    pub(crate) fn lay_panes(&mut self, cx: &mut Context<Self>) {
        for pane in self.panes() {
            self.lay(pane, cx);
        }
    }

    pub(crate) fn lay(&mut self, pane: Pane, cx: &mut Context<Self>) {
        self.fold(pane);
        if self.keeps_the_rows_it_laid(pane, cx.touch()) {
            return;
        }
        let listing = self.lists(pane, cx).then(|| listing(self, pane, cx));
        let room = self.room_id();
        for run in listing.iter().flat_map(|listing| listing.groups.values()) {
            if self.folds.follow_run(&room, pane, &run.held) {
                cx.notify();
            }
        }
        let ends = Ends::of(self, pane);
        let drawn = self.drawn(pane);
        let mut drawn = drawn.borrow_mut();
        let is_drawn = listing.is_some() && pane == Pane::Timeline;
        if let Some(room) = self.room.as_mut().filter(|_| is_drawn) {
            room.opens_with = None;
        }
        drawn.listing = listing;
        drawn.ends = ends;
        drop(drawn);
        self.keep_the_line_of_work(pane);
    }

    pub(crate) fn listing(&self, pane: Pane) -> Option<Listing> {
        self.drawn(pane).borrow().listing.clone()
    }

    // Whether the pane shows its rows in a list of its own: a thread of a place without threads is
    // drawn in the timeline's flow, a thread shown alone leaves no timeline, a phone shows no row
    // until all are read and a desktop shows those it has. A room away, whose rows no phone could
    // wait for, shows there too what its reader wrote.
    fn lists(&self, pane: Pane, cx: &App) -> bool {
        let Some(room) = &self.room else { return false };
        let alone = self.thread_alone();
        let is_drawn = match (pane, alone) {
            (Pane::Timeline, alone) => alone.is_none(),
            (Pane::Thread(root), Some(alone)) => root == alone,
            (Pane::Thread(root), None) => self.boxed_below_its_message(root),
        };
        let has_nothing_to_say =
            !is_drawn || self.has_yet_to_show_a_row(pane) || self.opens_first(pane);
        if has_nothing_to_say {
            return false;
        }
        let is_away = self.game(pane).is_some();
        if !cx.touch() || is_away {
            let messages = self.messages(pane);
            let has_rows = !messages.is_empty() || !self.hosted_among(pane, &messages).is_empty();
            return has_rows || self.stands_under_its_intro_alone(pane) || self.task_foot(pane);
        }
        let thread = pane.root().and_then(|root| room.threads.get(root));
        let rows = match pane {
            Pane::Timeline => Some(&room.messages),
            Pane::Thread(_) => thread.as_ref().map(|thread| &thread.replies),
        };
        !rows.is_some_and(|rows| matches!(rows, Loadable::Loading(_) | Loadable::Failed(_)))
    }

    /// What stands over the first message of `pane`, once it was read and nothing older is left to read:
    /// what its reader wrote stands there without a read too, and says nothing of what is above it.
    fn over_the_first(&self, pane: Pane) -> Option<OverTheFirst> {
        let room = self.room.as_ref().filter(|_| pane == Pane::Timeline)?;
        let is_read = room.messages.ready().is_some();
        let begins_here = is_read && !room.has_older && room.filter.is_none();
        if !begins_here || self.inline_post().is_some() {
            return None;
        }
        let intro = self.intro.clone().map(OverTheFirst::Intro);
        intro.or(self.floats.then_some(OverTheFirst::Clear))
    }

    fn stands_under_its_intro_alone(&self, pane: Pane) -> bool {
        let has_an_intro = matches!(self.over_the_first(pane), Some(OverTheFirst::Intro(_)));
        self.game(pane).is_none() && has_an_intro
    }
}

/// The row over the first message there is.
#[derive(Clone)]
pub(crate) enum OverTheFirst {
    Intro(String),
    /// The room that keeps the first message clear of where the words fade out.
    Clear,
}

impl OverTheFirst {
    fn key(&self) -> String {
        let key = match self {
            OverTheFirst::Intro(_) => "intro",
            OverTheFirst::Clear => "clear",
        };
        key.to_owned()
    }
}

#[derive(Clone)]
pub(crate) struct Listing {
    pub messages: Rc<[ChatMessage]>,
    pub places: Rc<[Stands]>,
    pub groups: BTreeMap<String, crate::bursts::Burst>,
    pub shape: Shape,
    pub over_the_first: Option<OverTheFirst>,
    pub bare: bool,
    pub state: ListState,
    pub unread: Option<u64>,
    // who is answering in the pane, after its rows (`Chat::answering`)
    pub answering: Vec<crate::typing::Typist>,
    pub activity: bool,
    pub busy: Option<conversations_contract::Holder>,
    pub held_draft: Option<conversations_contract::Holder>,
}

impl Listing {
    pub(crate) fn lead(&self) -> usize {
        usize::from(self.over_the_first.is_some())
    }

    pub(crate) fn rests_at_its_end(&self) -> bool {
        self.state.is_following_tail()
    }

    pub(crate) fn times(&self) -> Vec<Option<u64>> {
        let times = self.places.iter().map(|stands| stands.time(&self.messages));
        times.collect()
    }
}

fn listing(chat: &Conversation, pane: Pane, cx: &mut Context<Conversation>) -> Listing {
    let crate::bursts::Projection {
        messages,
        groups,
        original_indices,
        closing,
    } = chat.burst_projection(pane);
    let messages = &messages;
    let room = chat.room.as_ref();
    let shape = Shape::of(chat, pane);
    let over_the_first = chat.over_the_first(pane);
    let lead = usize::from(over_the_first.is_some());
    let thread = pane.root().and_then(|root| room?.threads.get(root));
    let is_read = (thread.as_ref()).is_some_and(|thread| thread.replies.ready().is_some());
    let has_no_replies = thread
        .as_ref()
        .is_some_and(|thread| thread.has_no_replies());
    let root_rows = usize::from(chat.has_root_row(pane));
    let bare = messages.len() <= root_rows && has_no_replies;
    let answering = chat.answering(pane);
    let activity = crate::working::ends_the_rows(chat, pane);
    let (held_draft, busy) = match chat.busy(pane) {
        Some(holder) if drawn_in(&answering, &holder) => (Some(holder), None),
        busy => (None, busy),
    };
    let times = messages.iter().map(|message| message.time);
    let places = places(times, &closing, chat.hosted_among(pane, messages));
    let keys = (over_the_first.iter().map(OverTheFirst::key))
        .chain(places.iter().map(|stands| stands.key(messages)))
        .chain(bare.then_some("no-replies".to_owned()))
        .chain(answering.iter().map(answering_key))
        .chain(activity.then_some("agent-working".to_owned()))
        .chain(busy.as_ref().map(|_| "busy".to_owned()))
        .collect::<Vec<_>>();
    let landing = || match shape {
        Shape::Landed => landing(chat, messages)
            .and_then(|at| row_of(at, &places))
            .map(|row| row + lead),
        Shape::Thread => thread_landing(chat, pane, messages).and_then(|at| row_of(at, &places)),
        Shape::Tail | Shape::Flow | Shape::OffItsTail | Shape::Tagged => None,
    };
    let has_newer = thread.as_ref().is_some_and(|thread| thread.has_newer);
    let whole = is_read && !has_newer;
    stand_on_the_first_reply_as_older_ones_land_under_the_root(chat, pane, messages, &keys);
    stand_on_the_run_that_took_the_row_read(chat, pane, messages, (&keys, &original_indices));
    let may_bring_a_row_below = |key: &str| {
        let place = places.iter().find(|stands| stands.key(messages) == key);
        let time = place.map(|stands| stands.time(messages));
        pane == Pane::Timeline && time.is_some_and(|time| chat.hosted.may_bring_a_row_below(time))
    };
    let opens = Opens {
        landing,
        may_bring_a_row_below: &may_bring_a_row_below,
    };
    let state = list_state(chat, pane, (shape, whole), &keys, opens, cx);
    settle_arriving(chat, pane, (shape, whole), messages, &state);
    let unread = unread_seq(messages, chat.read_to(pane).as_ref());
    Listing {
        messages: messages.clone(),
        places,
        groups,
        shape,
        over_the_first,
        bare,
        state,
        unread,
        answering,
        activity,
        busy,
        held_draft,
    }
}

/// What a list draws in one of its rows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stands {
    Message(usize),
    Closing(Closing),
    Hosted(Rc<Row>),
}

impl Stands {
    fn key(&self, messages: &[ChatMessage]) -> String {
        match self {
            Stands::Message(at) => messages[*at].id.clone(),
            Stands::Closing(place) => place.id.clone(),
            Stands::Hosted(row) => crate::hosted::key(row),
        }
    }

    fn time(&self, messages: &[ChatMessage]) -> Option<u64> {
        match self {
            Stands::Message(at) => messages[*at].time,
            Stands::Closing(place) => Some(place.time),
            Stands::Hosted(row) => Some(row.time),
        }
    }
}

fn places(
    messages: impl Iterator<Item = Option<u64>>,
    closing: &[Closing],
    rows_newest_first: &[Rc<Row>],
) -> Rc<[Stands]> {
    let mut closing = closing.iter().peekable();
    let mut rows = rows_newest_first.iter().rev().peekable();
    let mut places = Vec::new();
    let mut put = |time: Option<u64>, stands: Stands| {
        let is_above = |row: &&Rc<Row>| time.is_none_or(|time| row.time <= time);
        let above = std::iter::from_fn(|| rows.next_if(is_above));
        places.extend(above.cloned().map(Stands::Hosted));
        places.push(stands);
    };
    for (at, time) in messages.enumerate() {
        while let Some(place) = closing.next_if(|place| place.above <= at) {
            put(Some(place.time), Stands::Closing(place.clone()));
        }
        put(time, Stands::Message(at));
    }
    for place in closing {
        put(Some(place.time), Stands::Closing(place.clone()));
    }
    places.extend(rows.cloned().map(Stands::Hosted));
    places.into()
}

pub(crate) fn day_opened(
    places: &[Stands],
    messages: &[ChatMessage],
    row: usize,
    today: Option<u64>,
) -> Option<String> {
    let day = |stands: &Stands| stands.time(messages).map(day_of).or(today);
    let here = places.get(row)?;
    let above = row.checked_sub(1).and_then(|above| places.get(above));
    let is_open = above.is_some_and(|above| day(above) == day(here));
    match here {
        Stands::Message(at) => {
            let is_said_over_a_supplied_row = is_open && matches!(above, Some(Stands::Hosted(_)));
            new_day(messages, *at, today).filter(|_| !is_said_over_a_supplied_row)
        }
        Stands::Hosted(supplied) => (!is_open).then(|| day_label(supplied.time, today)),
        Stands::Closing(_) => None,
    }
}

pub(crate) fn row_of(message: usize, places: &[Stands]) -> Option<usize> {
    let stands_here = |stands: &Stands| matches!(stands, Stands::Message(at) if *at == message);
    places.iter().position(stands_here)
}

fn drawn_in(answering: &[crate::typing::Typist], holder: &conversations_contract::Holder) -> bool {
    answering
        .iter()
        .any(|draft| draft.author == holder.principal)
}

pub(crate) fn answering_key(draft: &crate::typing::Typist) -> String {
    format!("typing-{:?}-{:?}", draft.author, draft.thread)
}

pub(crate) fn landing(chat: &Conversation, messages: &[ChatMessage]) -> Option<usize> {
    let landing = chat.room.as_ref()?.landing()?;
    messages.iter().position(|message| message.seq == landing)
}

fn thread_landing(chat: &Conversation, pane: Pane, messages: &[ChatMessage]) -> Option<usize> {
    let target = chat.thread(pane.root()?)?.target;
    let at = messages.iter().position(|message| message.seq == target);
    at.filter(|_| target > 0)
}

fn stand_on_the_first_reply_as_older_ones_land_under_the_root(
    chat: &Conversation,
    pane: Pane,
    messages: &[ChatMessage],
    keys: &[String],
) {
    if !chat.has_root_row(pane) {
        return;
    }
    let drawn = chat.drawn(pane);
    let drawn = drawn.borrow();
    let (Some((_, state)), [root, first, ..]) = (&drawn.list, &drawn.keys[..]) else {
        return;
    };
    let is_moved_down = keys.iter().skip(2).any(|key| key == first);
    let is_a_reply = messages.iter().any(|message| &message.id == first);
    let is_seen_below_the_root =
        state.logical_scroll_top().item_ix == 0 && drawn.shown.contains(&1);
    let is_read_there = is_seen_below_the_root && !state.is_following_tail();
    let lands_between = keys.first() == Some(root) && is_moved_down && is_a_reply;
    if lands_between & is_read_there {
        state.scroll_to(ListOffset {
            item_ix: 1,
            offset_in_item: px(0.),
        });
    }
}

fn stand_on_the_run_that_took_the_row_read(
    chat: &Conversation,
    pane: Pane,
    messages: &[ChatMessage],
    (keys, original_indices): (&[String], &[usize]),
) {
    let drawn = chat.drawn(pane);
    let is_an_anchor = |aim: &Aim| matches!(aim, Aim::Anchor(..));
    let stands = drawn.borrow().aim.clone().filter(is_an_anchor);
    let stood = stands.or_else(|| drawn.borrow().stood_at());
    let Some(Aim::Anchor(read, offset)) = stood.filter(|_| !original_indices.is_empty()) else {
        return;
    };
    if keys.contains(&read) {
        return;
    }
    let whole = chat.messages(pane);
    let Some(at) = whole.iter().position(|message| message.id == read) else {
        return;
    };
    let row = original_indices.partition_point(|first| *first <= at);
    let run = row.checked_sub(1).and_then(|row| messages.get(row));
    if let Some(run) = run {
        let mut drawn = drawn.borrow_mut();
        let goes_elsewhere = drawn.aim.take_if(|aim| !is_an_anchor(aim));
        drawn.aim = goes_elsewhere.or(Some(Aim::Anchor(run.id.clone(), offset)));
    }
}

/// The row a list opens at, and whether a row that stands below one it is to stand on may be on
/// its way.
struct Opens<'a, L> {
    landing: L,
    may_bring_a_row_below: &'a dyn Fn(&str) -> bool,
}

fn list_state(
    chat: &Conversation,
    pane: Pane,
    (shape, whole): (Shape, bool),
    keys: &[String],
    opens: Opens<'_, impl FnOnce() -> Option<usize>>,
    cx: &mut Context<Conversation>,
) -> ListState {
    let in_page = matches!(chat.list_fit(pane), ListFit::Whole);
    let drawn = chat.drawn(pane);
    let mut drawn = drawn.borrow_mut();
    let at = |item_ix| ListOffset {
        item_ix,
        offset_in_item: px(0.),
    };
    if let Some((held, state)) = drawn.list.clone()
        && shape.goes_on_from(held)
    {
        drawn.list = Some((shape, state.clone()));
        state.follow(&drawn.keys, keys);
        if drawn.keys != keys {
            drawn.keys = keys.to_vec();
            let short = drawn.short_of_rows_below.take();
            drawn.aim = drawn.aim.take().or(short.map(|short| short.stands));
        }
        state.set_follow_mode(shape.follow(whole));
        aim(
            &mut drawn,
            &state,
            keys,
            in_page,
            opens.may_bring_a_row_below,
        );
        return state;
    }
    drawn.gives_way_to(shape);
    drawn.first_shown_unless_at_foot = None;
    let state = ListState::new(keys.len(), shape.alignment(), px(0.));
    state.set_scroll_handler(cx.listener(move |chat, event, _window, cx| {
        chat.list_scrolled(pane, event, cx);
    }));
    state.set_follow_mode(shape.follow(whole));
    let is_a_window = shape == Shape::Landed;
    let rests_at_its_first_row = is_a_window && !keys.is_empty();
    let landing = (opens.landing)();
    if let Some(item_ix) = landing.or(rests_at_its_first_row.then_some(0)) {
        state.scroll_to(at(item_ix));
    }
    let landed_on = landing
        .filter(|_| is_a_window)
        .and_then(|row| keys.get(row));
    drawn.short_of_rows_below =
        landed_on.map(|row| ShortOfRows::under(Aim::Anchor(row.clone(), 0.)));
    drawn.list = Some((shape, state.clone()));
    aim(
        &mut drawn,
        &state,
        keys,
        in_page,
        opens.may_bring_a_row_below,
    );
    drawn.keys = keys.to_vec();
    state
}

fn settle_arriving(
    chat: &Conversation,
    pane: Pane,
    (shape, whole): (Shape, bool),
    messages: &[ChatMessage],
    state: &ListState,
) {
    let newest = messages.last();
    let id = newest.map(|post| &post.id);
    let drawn = chat.drawn(pane);
    let mut drawn = drawn.borrow_mut();
    if drawn.newest.as_ref() == id {
        return;
    }
    let was = std::mem::replace(&mut drawn.newest, id.cloned());
    if was.is_none() {
        drawn.first_post = chat.first_post(pane, messages);
    }
    let stands = |was: String| messages.iter().rev().any(|post| post.id == was);
    let came_after = was.is_some_and(stands);
    let ends_at_newest = matches!(shape.follow(whole), FollowMode::Tail);
    let me = chat.me();
    let own = newest.is_some_and(|post| me.as_ref() == Some(&post.from));
    let in_page = matches!(chat.list_fit(pane), ListFit::Whole);
    let in_sight = own || in_page || state.is_following_tail();
    let rises = came_after && ends_at_newest && in_sight;
    let post = newest.filter(|post| rises && !post.is_told_as_written());
    drawn.arriving = post.map(|post| Arriving {
        id: post.id.clone(),
        own,
    });
}

fn aim(
    drawn: &mut Drawn,
    state: &ListState,
    keys: &[String],
    in_page: bool,
    may_bring_a_row_below: &dyn Fn(&str) -> bool,
) {
    let at = |key: &str| keys.iter().position(|held| held == key);
    match drawn.takes_its_aim() {
        None => {}
        Some(Aim::End | Aim::Anchor(..)) if in_page => {}
        Some(Aim::End | Aim::Posted) => state.scroll_to_end(),
        Some(Aim::Row(key)) => match at(&key) {
            Some(item_ix) => state.scroll_to_reveal_item(item_ix),
            None => drawn.aim = Some(Aim::Row(key)),
        },
        Some(Aim::Foot(key)) => match at(&key) {
            Some(item_ix) => show_the_foot_of(state, item_ix),
            None => drawn.aim = Some(Aim::Foot(key)),
        },
        Some(Aim::Anchor(key, offset)) => match at(&key) {
            Some(item_ix) => {
                state.scroll_to(ListOffset {
                    item_ix,
                    offset_in_item: px(offset),
                });
                let is_a_window =
                    matches!(drawn.list, Some((Shape::Landed | Shape::OffItsTail, _)));
                let may_be_short = is_a_window || may_bring_a_row_below(&key);
                let short = ShortOfRows::under(Aim::Anchor(key, offset));
                drawn.short_of_rows_below = Some(short).filter(|_| may_be_short);
            }
            None => drawn.aim = Some(Aim::Anchor(key, offset)),
        },
    }
}

fn show_the_foot_of(state: &ListState, item_ix: usize) {
    let is_at_the_top = state.logical_scroll_top().item_ix == item_ix;
    if let Some(over_it) = item_ix.checked_sub(1).filter(|_| is_at_the_top) {
        state.scroll_to(ListOffset {
            item_ix: over_it,
            offset_in_item: px(0.),
        });
    }
    state.scroll_to_reveal_item(item_ix);
}

fn held_at(chat: &Conversation, pane: Pane, end: fn(&[MsgRow]) -> Option<&MsgRow>) -> u64 {
    let seq = |rows: Option<&view::stamped::Stamped<Vec<MsgRow>>>| {
        rows.and_then(|rows| end(rows)).map(|row| row.seq)
    };
    let held = match pane {
        Pane::Timeline => (chat.room.as_ref()).and_then(|room| seq(room.messages.ready())),
        Pane::Thread(root) => (chat.thread(root)).and_then(|thread| seq(thread.replies.ready())),
    };
    held.unwrap_or(0)
}

/// Where a pane as it was laid is read on from, each end under the name of the sensor that hears it
/// come into view. A page that lands while the pane keeps its rows names no other, so none is asked
/// for until the pane is laid again.
#[derive(Clone, Default)]
pub(crate) struct Ends {
    first: Option<(usize, String)>,
    last: Option<String>,
}

impl Ends {
    fn of(chat: &Conversation, pane: Pane) -> Self {
        let under_the_root = usize::from(chat.has_root_row(pane));
        let first = || (under_the_root, first_row(chat, pane));
        Self {
            first: chat.goes_on_above(pane).then(first),
            last: chat.goes_on_below(pane).then(|| last_row(chat, pane)),
        }
    }
}

pub(crate) fn first_row(chat: &Conversation, pane: Pane) -> String {
    let oldest = held_at(chat, pane, <[MsgRow]>::first);
    format!("chat-first-row-{oldest}")
}

fn last_row(chat: &Conversation, pane: Pane) -> String {
    let newest = held_at(chat, pane, <[MsgRow]>::last);
    format!("chat-last-row-{newest}")
}

pub(crate) fn edged(
    chat: &Conversation,
    pane: Pane,
    (at, is_last): (usize, bool),
    id: &str,
    row: AnyElement,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let Ends { first, last } = chat.drawn(pane).borrow().ends.clone();
    let row = match last.filter(|_| is_last) {
        None => row,
        Some(last) => {
            let seen = cx.listener(move |chat, _: &Bounds<Pixels>, _window, cx| {
                chat.reached_last(pane, cx);
            });
            let foot = sensor(last, div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(seen);
            div()
                .id(format!("chat-message-{id}-last"))
                .relative()
                .w_full()
                .flex()
                .flex_col()
                .child(foot)
                .child(row)
                .into_any_element()
        }
    };
    let Some((_, first)) = first.filter(|(first, _)| *first == at) else {
        return row;
    };
    let edge = match chat.laid_out_whole(pane) {
        true => show_older(pane, cx, theme, ladder),
        false => {
            let seen = cx.listener(move |chat, _: &Bounds<Pixels>, _window, cx| {
                chat.reached_first(pane, cx);
            });
            sensor(first, div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(seen)
                .into_any_element()
        }
    };
    div()
        .id(format!("chat-message-{id}-first"))
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .child(edge)
        .child(row)
        .into_any_element()
}

fn show_older(
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let older = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.reached_first(pane, cx);
        cx.notify();
    });
    let (id, label) = match pane {
        Pane::Timeline => ("chat-show-older".to_owned(), crate::words::SHOW_OLDER),
        Pane::Thread(root) => (
            format!("chat-thread-{root}-show-older"),
            crate::words::SHOW_OLDER_REPLIES,
        ),
    };
    let button = view::design::button(id, label, ladder, theme, older);
    div()
        .w_full()
        .flex()
        .justify_center()
        .py(view::design::space::SM)
        .child(button.small())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closing_place_and_a_supplied_row_take_rows_and_no_message_changes_its_number() {
        let place = |id: &str, above, time| Closing {
            id: id.into(),
            above,
            time,
        };
        let supplied = |(key, time): (&str, u64)| {
            Rc::new(Row {
                key: key.into(),
                time,
                ..Row::default()
            })
        };
        let named = |places: &[Stands]| -> Vec<String> {
            let named = places.iter().map(|stands| match stands {
                Stands::Message(at) => at.to_string(),
                Stands::Closing(place) => place.id.clone(),
                Stands::Hosted(row) => row.key.clone(),
            });
            named.collect()
        };
        let closing = [place("top", 0, 5), place("one", 2, 22), place("two", 2, 24)];
        let messages = [Some(10), Some(20), Some(30)];
        let rows = [("e", 40), ("d", 30), ("c", 23), ("b", 15), ("a", 3)].map(supplied);
        let stands = places(messages.into_iter(), &closing, &rows);
        assert_eq!(
            named(&stands),
            ["a", "top", "0", "b", "1", "one", "c", "two", "d", "2", "e"]
        );
        let back: Vec<Option<usize>> = (0..4).map(|at| row_of(at, &stands)).collect();
        assert_eq!(back, [Some(2), Some(4), Some(9), None]);
        let with_a_pending_post = places([Some(10), None].into_iter(), &[], &rows[3..]);
        assert_eq!(named(&with_a_pending_post), ["a", "0", "b", "1"]);
        let alone = places(std::iter::empty(), &[], &rows[3..]);
        assert_eq!(named(&alone), ["a", "b"]);
    }
}
