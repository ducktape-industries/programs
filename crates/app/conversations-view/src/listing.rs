//! A pane's list as both designs keep it (the desktop's grid and the
//! phone's rows draw over it): which rows it holds and under which keys,
//! the list state those keys splice, where a landed room opens, and the
//! intro, closing line and unread marker around the rows.
use std::collections::HashMap;
use std::ops::Range;

use view::motion::Motion;
use view::prelude::*;

use crate::message::{ChatMessage, unread_seq};
use crate::threads_open::ListFit;
use crate::{Aim, Arriving, Conversation, Drawn, Pane, Shape};
use view::design::Ladder;

pub(crate) const OVERDRAW: f32 = 600.;

const OWN_POST_RISES: f32 = 22.;

const POST_RISES: f32 = 8.;

impl Shape {
    fn of(chat: &Conversation, pane: Pane) -> Self {
        let room = chat.room.as_ref();
        let landed = room.is_some_and(|room| room.landed);
        let tagged = room.is_some_and(|room| room.filter.is_some());
        match (pane, tagged, landed) {
            (Pane::Thread(_), _, _) => Self::Thread,
            (Pane::Timeline, true, _) => Self::Tagged,
            (Pane::Timeline, false, true) => Self::Landed,
            (Pane::Timeline, false, false) => Self::Tail,
        }
    }
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Tail => "chat-message-rows",
            Self::Landed => "chat-landed-rows",
            Self::Thread => "chat-thread-rows",
            Self::Tagged => "chat-tagged-rows",
        }
    }
    fn alignment(self) -> ListAlignment {
        match self {
            Self::Tail | Self::Tagged => ListAlignment::Bottom,
            Self::Landed | Self::Thread => ListAlignment::Top,
        }
    }
    fn follow(self, whole: bool) -> FollowMode {
        match (self, whole) {
            (Self::Tail | Self::Tagged, _) | (Self::Thread, true) => FollowMode::Tail,
            (Self::Landed, _) | (Self::Thread, false) => FollowMode::Normal,
        }
    }
}

impl Conversation {
    pub(crate) fn steps_only(&self, pane: Pane, messages: &[ChatMessage]) -> bool {
        messages.is_empty()
            && pane == Pane::Timeline
            && !self.hosted.rows.is_empty()
            && self
                .room
                .as_ref()
                .is_some_and(|room| room.filter.is_none() && room.messages.ready().is_some())
    }

    pub(crate) fn arrives(&self, pane: Pane, id: &str) -> bool {
        let drawn = self.drawn(pane).borrow();
        drawn.arriving.as_ref().is_some_and(|post| post.id == id)
    }

    pub(crate) fn rises(&self, pane: Pane, id: &str) -> Option<Motion> {
        let drawn = self.drawn(pane).borrow();
        let arriving = drawn.arriving.as_ref().filter(|post| post.id == id)?;
        let below = match arriving.own {
            true => OWN_POST_RISES,
            false => POST_RISES,
        };
        Some(design::arrives_from(below))
    }
}

pub(crate) struct Listing {
    pub shape: Shape,
    pub steps_only: bool,
    pub intro: Option<String>,
    pub bare: bool,
    pub state: ListState,
    pub unread: Option<u64>,
    // who is answering in the pane, after its rows (`Chat::answering`)
    pub answering: Vec<crate::typing::Typist>,
    pub activity: bool,
    pub busy: Option<conversations_contract::Holder>,
    pub held_draft: Option<conversations_contract::Holder>,
}

pub(crate) fn listing(
    chat: &Conversation,
    pane: Pane,
    messages: &[ChatMessage],
    cx: &mut Context<Conversation>,
) -> Listing {
    let room = chat.room.as_ref();
    let shape = Shape::of(chat, pane);
    let lead =
        pane == Pane::Timeline && room.is_some_and(|room| !room.has_older && room.filter.is_none());
    let intro = lead.then(|| chat.intro.clone()).flatten();
    let lead = usize::from(intro.is_some());
    let thread = pane.root().and_then(|root| room?.threads.get(&root));
    let root_rows = usize::from(chat.root_row(pane).is_some());
    let bare = messages.len() <= root_rows
        && thread.is_some_and(|thread| {
            thread
                .replies
                .ready()
                .is_some_and(|replies| replies.is_empty())
        });
    let answering = chat.answering(pane);
    let activity = crate::working::ends(chat, pane);
    let (held_draft, busy) = match chat.busy(pane) {
        Some(holder) if drawn_in(&answering, &holder) => (Some(holder), None),
        busy => (None, busy),
    };
    let steps_only = chat.steps_only(pane, messages);
    let keys = (intro.as_ref().map(|_| "intro".to_owned()).into_iter())
        .chain(steps_only.then_some("hosted".to_owned()))
        .chain(messages.iter().map(|message| message.id.clone()))
        .chain(bare.then_some("no-replies".to_owned()))
        .chain(answering.iter().map(answering_key))
        .chain(activity.then_some("agent-working".to_owned()))
        .chain(busy.as_ref().map(|_| "busy".to_owned()))
        .collect::<Vec<_>>();
    let landing = || match shape {
        Shape::Landed => landing(chat, messages).map(|at| at + lead),
        Shape::Thread => thread_landing(chat, pane, messages),
        Shape::Tail | Shape::Tagged => None,
    };
    let whole = thread.is_some_and(|thread| thread.replies.ready().is_some());
    let state = list_state(chat, pane, (shape, whole), &keys, landing);
    settle_arriving(chat, pane, (shape, whole), messages, &state, cx);
    state.set_scroll_handler(cx.listener(move |chat, event, _window, cx| {
        chat.list_scrolled(pane, event, cx);
    }));
    let unread = unread_seq(
        messages,
        (pane == Pane::Timeline).then_some(chat.reads.boundary),
    );
    Listing {
        shape,
        steps_only,
        intro,
        bare,
        state,
        unread,
        answering,
        activity,
        busy,
        held_draft,
    }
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
    let room = chat.room.as_ref().filter(|room| room.landed)?;
    let target = room
        .messages
        .ready()
        .and_then(|rows| rows.iter().find(|row| row.seq == room.target))
        .and_then(|row| row.thread)
        .unwrap_or(room.target);
    messages.iter().position(|message| message.seq == target)
}

fn thread_landing(chat: &Conversation, pane: Pane, messages: &[ChatMessage]) -> Option<usize> {
    let target = chat.thread(pane.root()?)?.target;
    let at = messages.iter().position(|message| message.seq == target);
    at.filter(|_| target > 0)
}

fn list_state(
    chat: &Conversation,
    pane: Pane,
    (shape, whole): (Shape, bool),
    keys: &[String],
    landing: impl FnOnce() -> Option<usize>,
) -> ListState {
    let in_page = matches!(chat.list_fit(pane), ListFit::Whole);
    let mut drawn = chat.drawn(pane).borrow_mut();
    let at = |item_ix| ListOffset {
        item_ix,
        offset_in_item: px(0.),
    };
    if let Some((held, state)) = drawn.list.clone()
        && held == shape
    {
        for (old, count) in splices(&drawn.keys, keys).into_iter().rev() {
            state.splice(old, count);
        }
        if drawn.keys != keys {
            drawn.keys = keys.to_vec();
        }
        state.set_follow_mode(shape.follow(whole));
        aim(&mut drawn, &state, keys, in_page);
        return state;
    }
    let state = ListState::new(keys.len(), shape.alignment(), px(OVERDRAW));
    state.set_follow_mode(shape.follow(whole));
    if let Some(item_ix) = landing() {
        state.scroll_to(at(item_ix));
    }
    aim(&mut drawn, &state, keys, in_page);
    drawn.list = Some((shape, state.clone()));
    drawn.keys = keys.to_vec();
    state
}

fn settle_arriving(
    chat: &Conversation,
    pane: Pane,
    (shape, whole): (Shape, bool),
    messages: &[ChatMessage],
    state: &ListState,
    cx: &App,
) {
    let newest = messages.last();
    let id = newest.map(|post| &post.id);
    let mut drawn = chat.drawn(pane).borrow_mut();
    let stood = drawn.stood.until(cx);
    if !stood {
        drawn.arriving = None;
    }
    if drawn.newest.as_ref() == id {
        return;
    }
    let was = std::mem::replace(&mut drawn.newest, id.cloned());
    let stands = |was: String| messages.iter().rev().any(|post| post.id == was);
    let came_after = was.is_some_and(stands);
    let ends_at_newest = matches!(shape.follow(whole), FollowMode::Tail);
    let me = chat.me();
    let own = newest.is_some_and(|post| me.as_ref() == Some(&post.from));
    let in_page = matches!(chat.list_fit(pane), ListFit::Whole);
    let in_sight = own || in_page || state.is_following_tail();
    let rises = stood && came_after && ends_at_newest && in_sight;
    let post = newest.filter(|_| rises);
    drawn.arriving = post.map(|post| Arriving {
        id: post.id.clone(),
        own,
    });
}

fn aim(drawn: &mut Drawn, state: &ListState, keys: &[String], in_page: bool) {
    let at = |key: &str| keys.iter().position(|held| held == key);
    match drawn.aim.take() {
        None => {}
        Some(Aim::End | Aim::Anchor(..)) if in_page => {}
        Some(Aim::End | Aim::Posted) => state.scroll_to_end(),
        Some(Aim::Row(key)) => match at(&key) {
            Some(item_ix) => state.scroll_to_reveal_item(item_ix),
            None => drawn.aim = Some(Aim::Row(key)),
        },
        Some(Aim::Anchor(key, offset)) => match at(&key) {
            Some(item_ix) => state.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(offset),
            }),
            None => drawn.aim = Some(Aim::Anchor(key, offset)),
        },
    }
}

pub(crate) fn first_row(chat: &Conversation, pane: Pane) -> String {
    let room = chat.room.as_ref();
    let oldest = match pane {
        Pane::Timeline => room.and_then(|room| room.messages.ready()?.first()),
        Pane::Thread(root) => chat
            .thread(root)
            .and_then(|thread| thread.replies.ready()?.first()),
    };
    format!("chat-first-row-{}", oldest.map_or(0, |row| row.seq))
}

pub(crate) fn edged(
    chat: &Conversation,
    pane: Pane,
    at: usize,
    id: &str,
    row: AnyElement,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    if !chat.before_first(pane, at) {
        return row;
    }
    let edge = match chat.laid_out_whole(pane) {
        true => show_older(pane, cx, theme, ladder),
        false => {
            let seen = cx.listener(move |chat, _: &Bounds<Pixels>, _window, cx| {
                chat.reached_first(pane, cx);
            });
            sensor(first_row(chat, pane), div().size_full())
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

pub(crate) fn splices(old: &[String], new: &[String]) -> Vec<(Range<usize>, usize)> {
    let mut edits = Vec::new();
    diff(old, new, 0, &mut edits);
    edits
}

fn common<'a>(
    old: impl Iterator<Item = &'a String>,
    new: impl Iterator<Item = &'a String>,
) -> usize {
    old.zip(new).take_while(|(a, b)| a == b).count()
}

fn diff(old: &[String], new: &[String], at: usize, edits: &mut Vec<(Range<usize>, usize)>) {
    let prefix = common(old.iter(), new.iter());
    let (old, new) = (&old[prefix..], &new[prefix..]);
    let suffix = common(old.iter().rev(), new.iter().rev());
    let (old, new) = (&old[..old.len() - suffix], &new[..new.len() - suffix]);
    let at = at + prefix;
    let unchanged = old.is_empty() && new.is_empty();
    if unchanged {
        return;
    }
    let Some((i, j, len)) = longest_run(old, new) else {
        edits.push((at..at + old.len(), new.len()));
        return;
    };
    diff(&old[..i], &new[..j], at, edits);
    diff(&old[i + len..], &new[j + len..], at + i + len, edits);
}

fn longest_run(old: &[String], new: &[String]) -> Option<(usize, usize, usize)> {
    let at: HashMap<&str, usize> = old
        .iter()
        .enumerate()
        .map(|(index, key)| (key.as_str(), index))
        .collect();
    let mut longest: Option<(usize, usize, usize)> = None;
    let mut j = 0;
    while j < new.len() {
        let Some(&i) = at.get(new[j].as_str()) else {
            j += 1;
            continue;
        };
        let len = common(old[i..].iter(), new[j..].iter());
        if longest.is_none_or(|(_, _, most)| len > most) {
            longest = Some((i, j, len));
        }
        j += len;
    }
    longest
}
