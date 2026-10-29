//! Read only loaded visible places, keeping a thread independent from its timeline.
#[cfg(not(feature = "notifier"))]
use crate::{Chat, state::Page};
#[cfg(not(feature = "notifier"))]
use chat::ReadCount;
use chat::ReadPosition;
#[cfg(not(feature = "notifier"))]
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::prelude::*;

#[cfg(not(feature = "notifier"))]
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Places {
    pub(crate) positions: BTreeMap<String, ReadPosition>,
    #[serde(skip)]
    written: Option<BTreeMap<String, ReadPosition>>,
    #[serde(skip)]
    loaded: bool,
    #[serde(skip)]
    loading: Option<std::rc::Rc<()>>,
    #[serde(skip)]
    pending: Option<std::rc::Rc<()>>,
    #[serde(skip)]
    attempted: BTreeMap<String, (ReadPosition, u64)>,
    #[serde(skip)]
    counts: BTreeMap<String, (ReadPosition, ReadCount)>,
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
        self.counts.clear();
    }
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
            chat.reads.places = Places::loaded(positions, persisted);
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
                |room| match room.thread.as_ref().filter(|_| thread_visible) {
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
            if let Some(thread) = room.thread.as_ref().filter(|_| thread_visible) {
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
                let replies = room
                    .thread
                    .as_ref()
                    .and_then(|thread| thread.replies.ready())
                    .into_iter()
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
        self.count_reads(cx);
    }

    pub(crate) fn count_reads(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.my_account() else {
            return;
        };
        if self.reads.places.pending.is_some() {
            return;
        }
        let rooms: Vec<_> = self
            .channels
            .ready()
            .into_iter()
            .flatten()
            .filter_map(|info| {
                let position = self.reads.places.positions.get(&info.channel.id)?;
                if info.head_seq <= position.since {
                    return None;
                }
                let fresh = self.reads.places.attempted.get(&info.channel.id)
                    == Some(&(position.clone(), info.head_seq));
                (!fresh).then_some((info.channel.id.clone(), position.clone()))
            })
            .collect();
        if rooms.is_empty() {
            return;
        }
        for (room, position) in &rooms {
            if let Some(info) = self.info(room) {
                let head = info.head_seq;
                self.reads
                    .places
                    .attempted
                    .insert(room.clone(), (position.clone(), head));
            }
        }
        let pending = std::rc::Rc::new(());
        self.reads.places.pending = Some(pending.clone());
        let asked = cx.host().query(chat::ask::ReadCounts {
            account,
            rooms: rooms.clone(),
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
                    let mut moved = false;
                    for count in counts {
                        let before = chat.info(&count.channel_id).map(|info| chat.unread(info));
                        let room = count.channel_id.clone();
                        if let Some((_, position)) =
                            rooms.iter().find(|(room, _)| room == &count.channel_id)
                        {
                            chat.reads
                                .places
                                .counts
                                .insert(count.channel_id.clone(), (position.clone(), count));
                        }
                        moved |= before != chat.info(&room).map(|info| chat.unread(info));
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

    pub(crate) fn unread_positions(&self) -> Option<Vec<(String, ReadPosition, u64)>> {
        if !self.reads.places.loaded {
            return None;
        }
        let listed = self.channels.ready()?.iter();
        let behind = listed.filter_map(|info| {
            let position = self.reads.places.positions.get(&info.channel.id)?;
            let unread = info.head_seq > position.since;
            unread.then(|| (info.channel.id.clone(), position.clone(), info.head_seq))
        });
        Some(behind.collect())
    }

    pub(crate) fn unread_totals(&self) -> (u64, u64) {
        let listed = self.channels.ready().into_iter().flatten();
        let counted = listed.filter_map(|info| {
            let position = self.reads.places.positions.get(&info.channel.id)?;
            let (was, count) = self.reads.places.counts.get(&info.channel.id)?;
            let current = was == position && count.to == info.head_seq;
            current.then_some((count.unread, count.meant))
        });
        counted.fold((0, 0), |(unread, meant), (more, meant_more)| {
            (unread + more, meant + meant_more)
        })
    }

    pub(crate) fn any_unread(&self) -> bool {
        let mut listed = self.channels.ready().into_iter().flatten();
        listed.any(|info| self.unread(info))
    }

    pub(crate) fn counted_unread(&self, room: &chat::ChannelInfo) -> Option<bool> {
        let position = self.reads.places.positions.get(&room.channel.id)?;
        let counted = self
            .reads
            .places
            .counts
            .get(&room.channel.id)
            .filter(|(was, count)| was == position && count.to == room.head_seq);
        Some(
            counted
                .map(|(_, count)| count.unread > 0)
                .unwrap_or(room.head_seq > position.since),
        )
    }
}
