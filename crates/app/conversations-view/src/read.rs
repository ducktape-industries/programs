//! Each visible row advances only its part. The centre holds the positions; the conversation
//! follows the threads its timeline offers and tells the centre what entered the viewport.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use conversations_contract::frame::{Given, SHOWN, Shown, THREAD_FOLLOWED, ThreadFollowed};
use serde::{Deserialize, Serialize};
use view::methods::{
    FrameAsking, FrameTell, Framing, PartRead, ReadPart, ReadPlace, TellShown, WatchReadParts,
};
use view::prelude::*;

use crate::message::{ChatMessage, ReadTo};
use crate::{Conversation, Pane};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Reads {
    pub(crate) boundary: u64,
    #[serde(skip)]
    pub(crate) visible: bool,
    #[serde(skip)]
    pub(crate) hears: bool,
    #[serde(skip)]
    pub(crate) whole: bool,
    #[serde(skip)]
    followed_beside: Option<u64>,
    #[serde(skip)]
    followed_here: Option<(String, u64)>,
    #[serde(skip)]
    scoped: bool,
    #[serde(skip)]
    window: WindowReads,
}

#[derive(Default)]
pub(crate) struct Timeline {
    last: Option<u64>,
    replies: BTreeMap<u64, u64>,
    /// The threads whose replies stand in it too, their roots held or not.
    shows_of: BTreeSet<u64>,
    left_out: BTreeMap<u64, bool>,
}

impl Timeline {
    pub(crate) fn include(&mut self, row: &conversations_contract::MsgRow) {
        let stands = row.seq != 0 && !row.deleted;
        if !stands {
            return;
        }
        if let Some(root) = row.thread {
            self.shows_of.insert(root);
            return;
        }
        self.last = self.last.max(Some(row.seq));
        self.left_out.insert(row.seq, false);
        if let Some(last) = row.last_reply_seq.filter(|_| row.reply_count != 0) {
            self.replies.insert(row.seq, last);
        }
    }

    pub(crate) fn leave_out(&mut self, row: &conversations_contract::MsgRow) {
        self.left_out.insert(row.seq, true);
    }

    fn read_with(&self, seq: u64) -> u64 {
        let below = self.left_out.range(seq + 1..);
        let below = below.take_while(|(_, is_left_out)| **is_left_out);
        below.last().map_or(seq, |(seq, _)| *seq)
    }
}

#[derive(Default)]
struct WindowReads {
    place: Rc<String>,
    timeline: Rc<Timeline>,
    whole_at_foot: bool,
    parts: BTreeMap<u64, PartRead>,
    /// How far what is said at the place itself was read, beside its threads.
    own: Option<PartRead>,
    followed: Vec<Option<u64>>,
    following: Option<view::Task<()>>,
    appeared: BTreeMap<Option<u64>, u64>,
    sent: BTreeMap<Option<u64>, u64>,
}

impl Reads {
    pub(crate) fn reset(&mut self) {
        self.window = WindowReads::default();
    }

    pub(crate) fn offered(&mut self, scoped: bool) {
        self.scoped = scoped;
    }

    fn unread(&self, root: u64) -> bool {
        let Some(part) = self.window.parts.get(&root) else {
            return false;
        };
        let latest = self.window.timeline.replies.get(&root).copied();
        part.unread_notices != 0 || read_to(part).is_some_and(|seq| latest > Some(seq))
    }
}

impl WindowReads {
    fn part(&self, thread: Option<u64>) -> Option<&PartRead> {
        match thread {
            Some(root) => self.parts.get(&root),
            None => self.own.as_ref(),
        }
    }
}

fn read_to(part: &PartRead) -> Option<u64> {
    part.read_to.max(part.display_after)
}

impl Conversation {
    pub(crate) fn read_to(&self, pane: Pane) -> Option<ReadTo> {
        let seq = self.reads.boundary;
        let is_the_rooms_timeline = pane == Pane::Timeline && self.inline_post().is_none();
        let is_handed = is_the_rooms_timeline && seq > 0;
        is_handed.then(|| ReadTo {
            seq,
            reader: self.me(),
        })
    }

    pub(crate) fn has_unread_replies(&self, root: u64) -> bool {
        let replies = self.messages(Pane::Thread(root));
        let holds_the_newest = self.thread(root).is_some_and(|thread| !thread.has_newer);
        let me = self.me();
        let newest = replies.last().filter(|_| holds_the_newest);
        let newest_is_the_readers = newest.is_some_and(|reply| me.as_ref() == Some(&reply.from));
        let is_followed_beside = self.reads.followed_beside == Some(root);
        !newest_is_the_readers && !is_followed_beside && self.reads.unread(root)
    }

    pub(crate) fn follow_frame(&mut self, cx: &mut Context<Self>) {
        cx.follow_framing(|chat, framing, cx| match framing {
            Ok(framing) => chat.framed_by(framing, cx),
            Err(refusal) => {
                cx.log_refused("what the embedder hands", &refusal);
                chat.framing.get_or_insert_default();
                cx.notify();
            }
        })
        .detach();
    }

    fn framed_by(&mut self, framing: Framing, cx: &mut Context<Self>) {
        if self.framing.as_ref() == Some(&framing) {
            return;
        }
        self.a_cards_own = view::Given::of(&framing.given).inline;
        let given = match self.a_cards_own {
            true => Given::a_cards_message(),
            false => conversations_contract::frame::decode(&framing.given).unwrap_or_default(),
        };
        self.framed = !framing.given.is_empty() || framing.hears;
        self.frame_layout = framing.layout;
        self.closable = framing.hears && given.close_only;
        self.composer_keyboard = self.composer_keyboard.framed(given.compose);
        self.to_write.asked = given.write;
        self.take_handed_root(&given.root_row);
        self.reads.hears = framing.hears && !given.close_only;
        self.reads.whole = given.whole;
        self.reads.followed_beside = given.followed_beside;
        self.reads.boundary = given.entry.unwrap_or(0);
        self.folds.on = given.fold;
        self.asked_full_width = given.full_width;
        if !given.hidden {
            self.lists_topics(given.topics, cx);
        }
        self.lays(self.layout.ladder);
        self.tag = given.tag;
        self.offered.given = given.accessories;
        self.named.given = given.rooms;
        self.opened.given = given.seal;
        self.inline = given.inline;
        self.in_a_card = given.in_a_card;
        self.intro = given.intro.clone();
        self.posts = given.posts;
        self.opens_latest = given.latest | given.inline;
        self.tells = given.story;
        self.said_alone = given.said_alone;
        self.writes_to = given.writes_to;
        self.hosted.given(given.rows);
        self.framing = Some(framing);
        self.sighted(given.hidden, cx);
        self.show_visit(given.visit, cx);
        self.tell_landing(cx);
        self.hand_on(cx);
        cx.notify();
    }

    pub(crate) fn lays(&mut self, ladder: design::Ladder) {
        self.layout.ladder = ladder;
        self.full_width = self.asked_full_width || self.layout.narrow();
    }

    pub(crate) fn appearance(
        &self,
        pane: Pane,
        message: &ChatMessage,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let served = message.seq != 0 && !message.pending && !message.deleted;
        let to = (message.thread, message.seq);
        served
            .then(|| self.reads_on_sight(pane, &message.id, to, cx))
            .flatten()
    }

    pub(crate) fn reads_on_sight(
        &self,
        pane: Pane,
        id: &str,
        (part, seq): (Option<u64>, u64),
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let window = &self.reads.window;
        let belongs = pane.root().is_none() || pane.root() == part;
        let advances = window.sent.get(&part).is_none_or(|&sent| sent < seq);
        let reads_the_room = self.reads.visible && self.inline_post().is_none();
        let watch = reads_the_room && belongs && advances;
        if !watch {
            return None;
        }
        let place = window.place.clone();
        let show = cx.listener(move |chat, _: &Bounds<Pixels>, _, cx| {
            let window = &mut chat.reads.window;
            if !Rc::ptr_eq(&window.place, &place) {
                return;
            }
            let to = window.appeared.entry(part).or_default();
            if seq > *to {
                *to = seq;
                cx.notify();
            }
        });
        Some(
            sensor(format!("chat-shown-{id}"), div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(show),
        )
    }

    /// How many messages of others came into `pane` under the last its reader read there, leaving out
    /// those they read in their own thread. None while its rows stop short of the newest or a
    /// position one is measured by is not known: it would be the count of a part of them.
    pub(crate) fn new_to_the_reader(&self, pane: Pane) -> usize {
        let holds_the_newest = match pane {
            Pane::Timeline => {
                (self.room.as_ref()).is_some_and(|room| !room.landed & room.filter.is_none())
            }
            Pane::Thread(root) => self.thread(root).is_some_and(|thread| !thread.has_newer),
        };
        let window = &self.reads.window;
        let reader = window.part(pane.root()).and_then(read_to);
        let Some(reader) = reader.filter(|_| holds_the_newest) else {
            return 0;
        };
        let me = self.me();
        let messages = self.messages(pane);
        let under = messages.iter().filter(|message| {
            let is_listed = pane.root().is_none() || pane.root() == message.thread;
            let by_another = Some(&message.from) != me.as_ref();
            is_listed & by_another & !message.deleted & (message.seq > reader)
        });
        let new = under.map(|message| {
            let part = window.part(message.thread)?;
            let is_new = message.seq > read_to(part).unwrap_or_default();
            Some(usize::from(is_new))
        });
        new.sum::<Option<usize>>().unwrap_or_default()
    }

    fn follow_parts(&mut self, cx: &mut Context<Self>) {
        match self.alone() {
            Some(root) => self.follow_read(vec![Some(root)], cx),
            None => self.follow_timeline(cx),
        }
    }

    fn follow_timeline(&mut self, cx: &mut Context<Self>) {
        let wants_timeline = self.reads.scoped || self.reads.whole || self.said_alone;
        if !wants_timeline {
            return;
        }
        self.fold(Pane::Timeline);
        let drawn = self.timeline_drawn.borrow();
        let Some(folded) = &drawn.folded else {
            return;
        };
        let window = &mut self.reads.window;
        let timeline = &folded.timeline;
        let watching = !self.reads.scoped || window.following.is_some();
        let unchanged = Rc::ptr_eq(&window.timeline, timeline) && watching;
        if unchanged {
            return;
        }
        let before = std::mem::replace(&mut window.timeline, timeline.clone());
        let changed_whole = window.whole_at_foot && before.replies != timeline.replies;
        if changed_whole {
            window.sent.remove(&None);
        }
        let answered = timeline.replies.keys();
        let roots: BTreeSet<u64> = answered.chain(&timeline.shows_of).copied().collect();
        let parts = std::iter::once(None)
            .chain(roots.into_iter().map(Some))
            .collect();
        drop(drawn);
        self.follow_read(parts, cx);
    }

    fn follow_read(&mut self, keys: Vec<Option<u64>>, cx: &mut Context<Self>) {
        let window = &mut self.reads.window;
        let is_followed = window.following.is_some() && window.followed == keys;
        let keep = !self.reads.scoped || is_followed;
        if keep {
            return;
        }
        window.parts.retain(|root, _| keys.contains(&Some(*root)));
        window.own = window.own.take().filter(|_| keys.contains(&None));
        window.followed.clone_from(&keys);
        let at = crate::place::address(&window.place);
        let conversation = conversations_contract::link::path(&at, None).join("/");
        let ask = keys
            .iter()
            .map(|&thread| ReadPart {
                conversation: conversation.clone(),
                thread,
            })
            .collect();
        window.following =
            Some(
                cx.follow::<WatchReadParts>(ask, move |chat, result, cx| match result {
                    Ok(rows) => {
                        if rows.len() != keys.len() {
                            return;
                        }
                        let mut told: BTreeMap<_, _> = keys.iter().copied().zip(rows).collect();
                        let window = &mut chat.reads.window;
                        window.own = told.remove(&None);
                        window.parts = (told.into_iter())
                            .filter_map(|(thread, read)| Some((thread?, read)))
                            .collect();
                        cx.notify();
                    }
                    Err(refusal) => cx.log_refused("where these threads were read", &refusal),
                }),
            );
    }

    pub(crate) fn settle_reads(&mut self, cx: &mut Context<Self>) {
        let reads_the_room = self.reads.visible && self.inline_post().is_none();
        let Some(room) = self.room.as_ref().filter(|_| reads_the_room) else {
            self.reads.reset();
            return;
        };
        if *self.reads.window.place != room.id {
            self.reads.reset();
            self.reads.window.place = Rc::new(room.id.clone());
        }
        let at_foot = !room.landed && room.filter.is_none() && room.at_tail;
        let whole_at_foot = self.reads.whole && at_foot && self.alone().is_none();
        let arriving = whole_at_foot && !self.reads.window.whole_at_foot;
        if arriving {
            self.reads.window.sent.remove(&None);
        }
        self.reads.window.whole_at_foot = whole_at_foot;
        let holds_the_start =
            room.filter.is_none() && room.messages.ready().is_some() && !room.has_older;
        self.follow_parts(cx);
        let window = &mut self.reads.window;
        let mut rows = std::mem::take(&mut window.appeared);
        let last_shown = window
            .timeline
            .last
            .is_some_and(|last| rows.get(&None) == Some(&last));
        let read_whole = whole_at_foot && last_shown;
        if read_whole {
            for (&root, &last) in &window.timeline.replies {
                let to = rows.entry(Some(root)).or_default();
                *to = (*to).max(last);
            }
        }
        let seen = rows.get(&None).or(window.sent.get(&None)).copied();
        let seen = seen.or(holds_the_start.then_some(0));
        if let Some(to) = seen.map(|seen| window.timeline.read_with(seen)) {
            rows.insert(None, to);
        }
        rows.retain(|part, seq| {
            let sent = window.sent.entry(*part).or_default();
            if *sent >= *seq {
                return false;
            }
            *sent = *seq;
            true
        });
        if rows.is_empty() {
            return;
        }
        let shown = Shown {
            at: crate::place::address(&window.place),
            read_to: rows.remove(&None),
            threads: rows
                .into_iter()
                .filter_map(|(root, seq)| Some((root?, seq)))
                .collect(),
        };
        cx.host().notify::<TellShown>(ReadPlace {
            conversation: conversations_contract::link::path(&shown.at, None).join("/"),
            read_to: shown.read_to.unwrap_or_default(),
            threads: shown.threads.clone(),
            since: 0,
        });
        if !self.reads.hears {
            return;
        }
        let Ok(body) = borsh::to_vec(&shown) else {
            return;
        };
        let kind = SHOWN.to_owned();
        cx.host().notify::<FrameTell>(FrameAsking { kind, body });
    }

    pub(crate) fn settle_followed(&mut self, cx: &mut Context<Self>) {
        let now = self.thread_followed_here();
        if self.reads.followed_here == now {
            return;
        }
        let before = std::mem::replace(&mut self.reads.followed_here, now.clone());
        let ends = before.map(|thread| (thread, false));
        let begins = now.map(|thread| (thread, true));
        for ((place, root), followed) in ends.into_iter().chain(begins) {
            let told = ThreadFollowed {
                at: crate::place::address(&place),
                root,
                followed,
            };
            cx.host().notify::<FrameTell>(FrameAsking {
                kind: THREAD_FOLLOWED.to_owned(),
                body: conversations_contract::frame::encode(&told),
            });
        }
    }

    fn thread_followed_here(&self) -> Option<(String, u64)> {
        let root = self.alone()?;
        let place = &self.room.as_ref()?.id;
        let is_looked_at = self.reads.hears && self.reads.visible;
        let is_read = self.thread(root)?.replies.ready().is_some();
        let stands_at_its_end = !self.latest_offered(Pane::Thread(root));
        let is_followed = is_looked_at && is_read && stands_at_its_end;
        is_followed.then(|| (place.clone(), root))
    }
}
