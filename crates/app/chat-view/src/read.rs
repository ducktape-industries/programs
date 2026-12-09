//! Read only loaded visible places, keeping a thread independent from its timeline. The host keeps
//! where each room was read (`host.read_places`); the pane tells it each place it moves (`host.shown`).
use crate::{Chat, state::Page};
use conversations::ReadCount;
use conversations::ReadPosition;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::methods::{NotifySeenAll, ReadPlace, ReadPlaces, TellShown, WatchReadPlaces};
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
    pending: Option<std::rc::Rc<()>>,
    #[serde(skip)]
    attempted: BTreeMap<String, (ReadPosition, ReadPosition, u64)>,
    #[serde(skip)]
    dots: BTreeMap<String, (ReadPosition, ReadCount)>,
    #[serde(skip)]
    pub(crate) screen: String,
}

impl Places {
    pub(crate) fn reset_counts(&mut self) {
        self.pending = None;
        self.attempted.clear();
        self.dots.clear();
    }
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

fn room_place(place: &ReadPlace) -> Option<(String, ReadPosition)> {
    let path: Vec<&str> = place.conversation.split('/').collect();
    let (at, _) = conversations::link::of(&path)?;
    let room = chat::room_of(&at.resource.key()).filter(|_| at.anchor.is_empty())?;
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
        self.count_reads(cx);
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
            chat.count_reads(cx);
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
                chat.count_reads(cx);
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
                if let Some(to) = to.filter(|_| room.at_tail && !room.landed) {
                    if position.advance(None, to) {
                        seen.push((room.id.clone(), None));
                    }
                    self.reads
                        .cursors
                        .insert(room.id.clone(), position.timeline);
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
        self.count_reads(cx);
    }

    pub(crate) fn count_reads(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.my_account() else {
            return;
        };
        if self.reads.places.pending.is_some() {
            return;
        }
        let places = &self.reads.places;
        let mut rooms = Vec::new();
        let mut tried = Vec::new();
        for info in self.channels.ready().into_iter().flatten() {
            let id = &info.channel.id;
            let Some(position) = places.positions.get(id) else {
                continue;
            };
            if info.head_seq <= position.since {
                continue;
            }
            let dot = dot_position(position, places.seen.get(id).copied());
            let at = (position.clone(), dot.clone(), info.head_seq);
            if places.attempted.get(id) == Some(&at) {
                continue;
            }
            rooms.push((id.clone(), dot));
            tried.push((id.clone(), at));
        }
        if tried.is_empty() {
            return;
        }
        for (room, at) in &tried {
            (self.reads.places.attempted).insert(room.clone(), at.clone());
        }
        let pending = std::rc::Rc::new(());
        self.reads.places.pending = Some(pending.clone());
        let asked = cx.host().query(conversations::ask::ReadCounts {
            account,
            places: resource_places(&rooms),
        });
        cx.land(asked, move |chat, counts, cx| {
            let current = chat
                .reads
                .places
                .pending
                .as_ref()
                .is_some_and(|current| std::rc::Rc::ptr_eq(current, &pending));
            if !current {
                return;
            }
            chat.reads.places.pending = None;
            match counts {
                Ok(counts) => {
                    let drawn = |chat: &Chat, room: &str| {
                        let info = chat.info(room)?;
                        let unread = chat.unread(info);
                        Some((unread, chat.meant_unread(info), chat.unread_count(info)))
                    };
                    let mut moved = false;
                    for count in counts {
                        let Some(room) = chat::room_of(&count.root_key) else {
                            continue;
                        };
                        let before = drawn(chat, &room);
                        let Some((_, (_, dot, _))) = tried.iter().find(|(id, _)| *id == room)
                        else {
                            continue;
                        };
                        (chat.reads.places.dots).insert(room.clone(), (dot.clone(), count));
                        moved |= before != drawn(chat, &room);
                    }
                    if moved {
                        cx.notify();
                    }
                }
                Err(refusal) => cx.log_refused("the unread timeline and thread counts", &refusal),
            }
            chat.count_reads(cx);
        })
        .detach();
    }

    pub(crate) fn counted_unread(&self, room: &crate::ChannelInfo) -> Option<bool> {
        let places = &self.reads.places;
        let id = &room.channel.id;
        let dot = dot_position(places.positions.get(id)?, places.seen.get(id).copied());
        let counted =
            (places.dots.get(id)).filter(|(was, count)| *was == dot && count.to == room.head_seq);
        Some(
            counted
                .map(|(_, count)| count.unread > 0)
                .unwrap_or(room.head_seq > dot.since),
        )
    }

    pub(crate) fn meant_unread(&self, room: &crate::ChannelInfo) -> bool {
        let places = &self.reads.places;
        let id = &room.channel.id;
        let Some(position) = places.positions.get(id) else {
            return false;
        };
        let dot = dot_position(position, places.seen.get(id).copied());
        (places.dots.get(id)).is_some_and(|(was, count)| *was == dot && count.meant > 0)
    }

    pub(crate) fn unread_count(&self, room: &crate::ChannelInfo) -> Option<String> {
        let places = &self.reads.places;
        let id = &room.channel.id;
        let dot = dot_position(places.positions.get(id)?, places.seen.get(id).copied());
        let (_, count) = (places.dots.get(id))
            .filter(|(was, count)| *was == dot && count.to == room.head_seq)?;
        (count.unread > 0).then(|| count.unread.to_string())
    }
}

pub(crate) fn resource_places(
    rooms: &[(String, ReadPosition)],
) -> Vec<(conversations::Resource, ReadPosition)> {
    (rooms.iter())
        .map(|(room, at)| (crate::place::resource(room), at.clone()))
        .collect()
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
