//! Read only loaded visible places, keeping a thread independent from its timeline.
#[cfg(not(feature = "notifier"))]
use crate::{Chat, state::Page};
#[cfg(not(feature = "notifier"))]
use conversations::ReadCount;
use conversations::ReadPosition;
#[cfg(not(feature = "notifier"))]
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::prelude::*;

#[cfg(not(feature = "notifier"))]
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Places {
    pub(crate) positions: BTreeMap<String, ReadPosition>,
    #[serde(default)]
    pub(crate) seen: BTreeMap<String, u64>,
    #[serde(skip)]
    written: Option<BTreeMap<String, ReadPosition>>,
    #[serde(skip)]
    seen_written: Option<BTreeMap<String, u64>>,
    #[serde(skip)]
    loaded: bool,
    #[serde(skip)]
    loading: Option<std::rc::Rc<()>>,
    #[serde(skip)]
    pending: Option<std::rc::Rc<()>>,
    #[serde(skip)]
    attempted: BTreeMap<String, (ReadPosition, ReadPosition, u64)>,
    #[serde(skip)]
    dots: BTreeMap<String, (ReadPosition, ReadCount)>,
    #[serde(skip)]
    pub(crate) screen: String,
}

#[cfg(not(feature = "notifier"))]
impl Places {
    fn loaded(positions: BTreeMap<String, ReadPosition>, persisted: bool) -> Self {
        Self {
            written: persisted.then(|| positions.clone()),
            positions,
            loaded: true,
            ..Self::default()
        }
    }

    pub(crate) fn reset_counts(&mut self) {
        self.pending = None;
        self.attempted.clear();
        self.dots.clear();
    }
}

#[cfg(not(feature = "notifier"))]
fn dot_position(position: &ReadPosition, seen: Option<u64>) -> ReadPosition {
    let mut dot = position.clone();
    dot.join(&ReadPosition::at(seen.unwrap_or(0)));
    dot
}

pub(crate) fn seen_key(signer: &str) -> String {
    format!("read-seen/{signer}")
}

pub(crate) fn key(signer: &str) -> String {
    format!("read-places/{signer}")
}

pub(crate) async fn load_positions(
    host: Host,
    signer: String,
) -> Result<(BTreeMap<String, ReadPosition>, bool), Error> {
    if let Some(positions) = view::store::get(&host, &key(&signer)).await? {
        return Ok((positions, true));
    }
    let legacy =
        view::store::get::<BTreeMap<String, u64>>(&host, &crate::notifier::reads_key(&signer))
            .await?
            .unwrap_or_default();
    Ok((
        legacy
            .into_iter()
            .map(|(room, cursor)| (room, ReadPosition::at(cursor)))
            .collect(),
        false,
    ))
}

#[cfg(not(feature = "notifier"))]
impl Chat {
    pub(crate) fn load_reads(&mut self, cx: &mut Context<Self>) {
        let token = std::rc::Rc::new(());
        self.reads.places.loading = Some(token.clone());
        let asked = load_positions(cx.host(), self.session.signer.clone());
        cx.land(asked, move |chat, loaded, cx| {
            if !chat
                .reads
                .places
                .loading
                .as_ref()
                .is_some_and(|active| std::rc::Rc::ptr_eq(active, &token))
            {
                return;
            }
            let (positions, persisted) = match loaded {
                Ok(loaded) => loaded,
                Err(refusal) => return cx.log_refused("the kept read positions", &refusal),
            };
            chat.reads.cursors = positions
                .iter()
                .map(|(room, position)| (room.clone(), position.timeline))
                .collect();
            let seen = std::mem::take(&mut chat.reads.places.seen);
            chat.reads.places = Places::loaded(positions, persisted);
            chat.reads.places.seen = seen;
            chat.load_seen(cx);
            if let Some(list) = chat.channels.ready().cloned() {
                chat.channels_landed(list, cx);
            }
            chat.save_reads(cx);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn save_reads(&mut self, cx: &mut Context<Self>) {
        let places = &mut self.reads.places;
        let saved = places.written.as_ref() == Some(&places.positions);
        let changed = places.loaded && !saved;
        if !changed {
            return;
        }
        view::store::set(
            &cx.host(),
            &key(&self.session.signer),
            Some(&places.positions),
        );
        places.written = Some(places.positions.clone());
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
            for (room, head) in &kept {
                let held = places.seen.entry(room.clone()).or_default();
                *held = (*held).max(*head);
            }
            places.seen_written = Some(kept);
            chat.save_seen(cx);
            chat.count_reads(cx);
            cx.notify();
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

    pub(crate) fn merge_reads(&mut self, cx: &mut Context<Self>) {
        if !self.reads.places.loaded {
            return;
        }
        let asked = load_positions(cx.host(), self.session.signer.clone());
        cx.land(asked, |chat, loaded, cx| {
            let kept = match loaded {
                Ok((kept, _)) => kept,
                Err(refusal) => return cx.log_refused("the kept read positions", &refusal),
            };
            let reads = &mut chat.reads;
            for (room, other) in &kept {
                let position = reads.places.positions.entry(room.clone()).or_default();
                position.join(other);
                reads.cursors.insert(room.clone(), position.timeline);
            }
            reads.places.written = Some(kept);
            chat.save_reads(cx);
            chat.count_reads(cx);
            cx.notify();
        })
        .detach();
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
            (self.reads.places.seen).retain(|room, _| listed.contains(room.as_str()));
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
        for (room, root) in seen {
            self.read_place_notices(&room, root, cx);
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

#[cfg(not(feature = "notifier"))]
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
