//! Read only loaded visible places, keeping a thread independent from its timeline, save in a direct
//! room, whose timeline in view reads its loaded roots' replies. The host keeps where each room was
//! read (`host.read_places`); the pane tells it each place it moves (`host.shown`).
use crate::{Chat, state::Page};
use conversations::ReadPosition;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::methods::{
    NoticeCounts, NotifySeenAll, ReadPlace, ReadPlaces, TellShown, WatchNoticeCounts,
    WatchReadPlaces,
};
use view::prelude::*;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Places {
    #[serde(skip)]
    pub(crate) positions: BTreeMap<String, ReadPosition>,
    #[serde(default)]
    pub(crate) seen: BTreeMap<String, u64>,
    #[serde(skip)]
    held: BTreeMap<String, ReadPosition>,
    #[serde(skip)]
    seen_written: Option<BTreeMap<String, u64>>,
    #[serde(skip)]
    loaded: bool,
    #[serde(skip)]
    following: Option<view::Task<()>>,
    #[serde(skip)]
    counting: Option<view::Task<()>>,
    #[serde(skip)]
    pub(crate) notices: BTreeMap<String, u32>,
    #[serde(skip)]
    pub(crate) screen: String,
}

fn dot_position(position: &ReadPosition, seen: Option<u64>) -> ReadPosition {
    let mut dot = position.clone();
    dot.join(&ReadPosition::at(seen.unwrap_or(0)));
    dot
}

pub(crate) fn seen_key(signer: &str) -> String {
    format!("read-seen/{signer}")
}

fn kept_key(signer: &str) -> String {
    format!("read-places/{signer}")
}

fn place_key(room: &str) -> String {
    conversations::link::path(&chat::address_of_place(room), None).join("/")
}

fn told(room: &str, position: &ReadPosition) -> ReadPlace {
    ReadPlace {
        conversation: place_key(room),
        read_to: position.timeline,
        threads: (position.threads.iter())
            .map(|(root, to)| (*root, *to))
            .collect(),
        since: position.since,
    }
}

fn room_of(conversation: &str) -> Option<String> {
    let path: Vec<&str> = conversation.split('/').collect();
    let (at, _) = conversations::link::of(&path)?;
    chat::room_of(&at.resource.key()).filter(|_| at.anchor.is_empty())
}

fn room_place(place: &ReadPlace) -> Option<(String, ReadPosition)> {
    let room = room_of(&place.conversation)?;
    let position = ReadPosition {
        since: place.since,
        timeline: place.read_to,
        threads: place.threads.iter().copied().collect(),
    };
    Some((room, position))
}

impl Chat {
    pub(crate) fn follow_reads(&mut self, cx: &mut Context<Self>) {
        if self.reads.places.following.is_some() {
            return;
        }
        let follow =
            cx.follow::<WatchReadPlaces>(chat::PROGRAM.into(), |chat, places, cx| match places {
                Ok(places) => chat.places_landed(places, cx),
                Err(refusal) => cx.log_refused("where each room was read", &refusal),
            });
        self.reads.places.following = Some(follow);
        let counting =
            cx.follow::<WatchNoticeCounts>(chat::PROGRAM.into(), |chat, counts, cx| match counts {
                Ok(counts) => chat.counts_landed(counts, cx),
                Err(refusal) => cx.log_refused("how many notices each room holds unread", &refusal),
            });
        self.reads.places.counting = Some(counting);
    }

    fn counts_landed(&mut self, counts: NoticeCounts, cx: &mut Context<Self>) {
        let notices = &mut self.reads.places.notices;
        for count in counts.counts {
            let Some(room) = room_of(&count.conversation) else {
                continue;
            };
            match count.unread {
                0 => notices.remove(&room),
                unread => notices.insert(room, unread),
            };
        }
        self.settle(crate::settle::Moved::READS, cx);
        cx.notify();
    }

    fn places_landed(&mut self, places: ReadPlaces, cx: &mut Context<Self>) {
        let held: BTreeMap<String, ReadPosition> =
            places.places.iter().filter_map(room_place).collect();
        let reads = &mut self.reads;
        for (room, position) in &held {
            let kept = reads.places.positions.entry(room.clone()).or_default();
            kept.join(position);
            reads.cursors.insert(room.clone(), kept.timeline);
        }
        reads.places.held.extend(held);
        let first = !reads.places.loaded;
        reads.places.loaded = true;
        if first {
            self.carry_reads(cx);
            self.load_seen(cx);
            if let Some(list) = self.channels.ready().cloned() {
                self.channels_landed(list, cx);
            }
        }
        self.save_reads(cx);
        self.settle(crate::settle::Moved::READS, cx);
        cx.notify();
    }

    fn carry_reads(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        let signer = self.session.signer.clone();
        let asked = async move {
            let kept =
                view::store::get::<BTreeMap<String, ReadPosition>>(&host, &kept_key(&signer));
            let legacy = crate::notifier::reads_key(&signer);
            let legacy = view::store::get::<BTreeMap<String, u64>>(&host, &legacy);
            Ok::<_, Error>((kept.await?, legacy.await?))
        };
        cx.land(asked, |chat, carried, cx| {
            let (kept, legacy) = match carried {
                Ok(carried) => carried,
                Err(refusal) => return cx.log_refused("the read positions kept before", &refusal),
            };
            if kept.is_none() && legacy.is_none() {
                return;
            }
            cx.host().notify::<NotifySeenAll>(());
            let legacy = (legacy.unwrap_or_default().into_iter())
                .map(|(room, cursor)| (room, ReadPosition::at(cursor)));
            let reads = &mut chat.reads;
            for (room, position) in legacy.chain(kept.unwrap_or_default()) {
                let held = reads.places.positions.entry(room.clone()).or_default();
                held.join(&position);
                reads.cursors.insert(room, held.timeline);
            }
            chat.save_reads(cx);
            let host = cx.host();
            let signer = &chat.session.signer;
            view::store::set(
                &host,
                &kept_key(signer),
                None::<&BTreeMap<String, ReadPosition>>,
            );
            let legacy = crate::notifier::reads_key(signer);
            view::store::set(&host, &legacy, None::<&BTreeMap<String, u64>>);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn save_reads(&mut self, cx: &mut Context<Self>) {
        let places = &mut self.reads.places;
        if !places.loaded {
            return;
        }
        for (room, position) in &places.positions {
            if places.held.get(room) == Some(position) {
                continue;
            }
            cx.host().notify::<TellShown>(told(room, position));
            places.held.insert(room.clone(), position.clone());
        }
    }

    pub(crate) fn load_seen(&mut self, cx: &mut Context<Self>) {
        let key = seen_key(&self.session.signer);
        let asked = view::store::get::<BTreeMap<String, u64>>(&cx.host(), &key);
        cx.land(asked, |chat, kept, cx| {
            let kept = match kept {
                Ok(kept) => kept.unwrap_or_default(),
                Err(refusal) => return cx.log_refused("the heads each room was seen at", &refusal),
            };
            let places = &mut chat.reads.places;
            let mut rose = false;
            for (room, head) in &kept {
                let held = places.seen.entry(room.clone()).or_default();
                rose |= *head > *held;
                *held = (*held).max(*head);
            }
            places.seen_written = Some(kept);
            chat.save_seen(cx);
            if rose {
                cx.notify();
            }
        })
        .detach();
    }

    fn save_seen(&mut self, cx: &mut Context<Self>) {
        let places = &mut self.reads.places;
        let Some(written) = &places.seen_written else {
            return;
        };
        if *written == places.seen {
            return;
        }
        let key = seen_key(&self.session.signer);
        view::store::set(&cx.host(), &key, Some(&places.seen));
        places.seen_written = Some(places.seen.clone());
    }

    pub(crate) fn settle_reads(&mut self, touch: bool, cx: &mut Context<Self>) {
        let page = *self.pages().top();
        let timeline = !touch || page == Page::Room;
        let thread_visible = !touch || page == Page::Thread;
        self.reads.places.screen = self
            .room
            .as_ref()
            .filter(|_| self.reads.visible)
            .map(
                |room| match self.thread_beside().filter(|_| thread_visible) {
                    Some(thread) => format!("{}/{}", room.id, thread.root),
                    None if timeline => room.id.clone(),
                    None => String::new(),
                },
            )
            .unwrap_or_default();
        if !self.reads.places.loaded {
            return;
        }
        let positions = &mut self.reads.places.positions;
        for (room, cursor) in &self.reads.cursors {
            if !positions.contains_key(room) {
                positions.insert(room.clone(), ReadPosition::at(*cursor));
            }
        }
        if let Some(listed) = self.channels.ready() {
            let listed: std::collections::HashSet<&str> =
                listed.iter().map(|info| info.channel.id.as_str()).collect();
            positions.retain(|room, _| listed.contains(room.as_str()));
        }
        let on_screen = (self.room.as_ref())
            .filter(|_| self.reads.visible)
            .and_then(|room| self.info(&room.id))
            .map(|info| (info.channel.id.clone(), info.head_seq));
        if let Some((room, head)) = on_screen {
            let held = self.reads.places.seen.entry(room).or_default();
            *held = (*held).max(head);
        }
        let below = self.threads_below();
        let mut seen = Vec::new();
        if let Some(room) = self
            .room
            .as_ref()
            .filter(|room| self.reads.visible && self.reads.places.positions.contains_key(&room.id))
        {
            let position = self
                .reads
                .places
                .positions
                .get_mut(&room.id)
                .expect("tracked room");
            if timeline {
                let to = room
                    .messages
                    .ready()
                    .into_iter()
                    .flatten()
                    .filter(|row| row.thread.is_none())
                    .map(|row| row.seq)
                    .max();
                let at_tail = room.at_tail && !room.landed;
                if let Some(to) = to.filter(|_| at_tail) {
                    if position.advance(None, to) {
                        seen.push((room.id.clone(), None));
                    }
                    self.reads
                        .cursors
                        .insert(room.id.clone(), position.timeline);
                }
                if at_tail && chat::is_direct(&room.id) {
                    let replied = (room.messages.ready().into_iter().flatten())
                        .filter(|row| row.thread.is_none())
                        .filter_map(|row| Some((row.seq, row.last_reply_seq?)));
                    for (root, last) in replied {
                        if position.advance(Some(root), last) {
                            seen.push((room.id.clone(), Some(root)));
                        }
                    }
                }
            }
            let visible_threads: Vec<&crate::Thread> = match below {
                true => (room.threads.values())
                    .filter(|thread| timeline && !self.threads_open.shut(&room.id, thread.root))
                    .filter(|thread| on_screen_below(&self.timeline_drawn.borrow(), room, thread))
                    .collect(),
                false => room
                    .threads
                    .values()
                    .take(1)
                    .filter(|_| thread_visible)
                    .collect(),
            };
            for thread in visible_threads {
                let to = thread
                    .replies
                    .ready()
                    .into_iter()
                    .flatten()
                    .map(|row| row.seq)
                    .max();
                if let Some(to) = to {
                    let advanced = position.advance(Some(thread.root), to);
                    if advanced {
                        seen.push((room.id.clone(), Some(thread.root)));
                    }
                }
            }
            if !seen.is_empty() {
                let timeline_rows = room.messages.ready().into_iter().flatten();
                let replies = (room.threads.values())
                    .filter_map(|thread| thread.replies.ready())
                    .flatten();
                position.advance_through(timeline_rows.chain(replies));
                self.reads
                    .cursors
                    .insert(room.id.clone(), position.timeline);
            }
        }
        self.save_reads(cx);
        self.save_seen(cx);
    }

    pub(crate) fn unread(&self, room: &crate::ChannelInfo) -> bool {
        let places = &self.reads.places;
        let id = &room.channel.id;
        if self.notices(id) > 0 {
            return true;
        }
        if room.head_mine {
            return false;
        }
        match places.positions.get(id) {
            Some(position) => {
                let dot = dot_position(position, places.seen.get(id).copied());
                room.head_seq > dot.cursor(None)
            }
            None => (self.reads.cursors.get(id)).is_some_and(|cursor| room.head_seq > *cursor),
        }
    }

    fn notices(&self, room: &str) -> u32 {
        self.reads.places.notices.get(room).copied().unwrap_or(0)
    }

    pub(crate) fn meant_unread(&self, room: &crate::ChannelInfo) -> bool {
        self.notices(&room.channel.id) > 0
    }

    pub(crate) fn unread_count(&self, room: &crate::ChannelInfo) -> Option<String> {
        let notices = self.notices(&room.channel.id);
        (notices > 0).then(|| notices.to_string())
    }
}

fn on_screen_below(
    timeline: &crate::state::Drawn,
    room: &crate::Room,
    thread: &crate::Thread,
) -> bool {
    let keys = timeline.keys.as_slice();
    let shown = timeline.shown.start.min(keys.len())..timeline.shown.end.min(keys.len());
    let mut rows = room.messages.ready().into_iter().flatten();
    let root = rows.find(|row| row.seq == thread.root);
    let root_shown = root.is_some_and(|row| keys[shown].contains(&row.message_id));
    root_shown && thread.scroll == crate::state::ThreadScroll::AtEnd
}
