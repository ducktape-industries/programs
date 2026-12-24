//! The centre owns positions. The room list supplies first display origins, never reads.
//! Entry freezes the divider from the centre's first answer, independent of later advances.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::ReadPosition;
use view::methods::{
    Hosted, Method, NoticeCounts, NotifySeenAll, PartRead, ReadPart, ReadPlace, ReadPlaces,
    ReadStart, StartReadDisplay, TellShown, WatchNoticeCounts, WatchReadParts, WatchReadPlaces,
};
use view::prelude::*;

use crate::Chat;

#[derive(Default)]
pub(crate) struct Places {
    pub(crate) positions: BTreeMap<String, ReadPosition>,
    listed: BTreeMap<String, u64>,
    // the rooms whose heads were asked for, and the read while it is out: refused, they are asked
    // for again as the list next lands
    heading: Option<(Vec<String>, Option<view::Task<()>>)>,
    parts: BTreeMap<String, PartRead>,
    following: Option<view::Task<()>>,
    carrying: Option<view::Task<()>>,
    counting: Option<view::Task<()>>,
    notices: BTreeMap<String, u32>,
    loaded: bool,
}

impl Places {
    fn entry(&self, id: &str, scoped: bool) -> Option<u64> {
        if scoped {
            let part = self.parts.get(id)?;
            return part.read_to.max(part.display_after);
        }
        if !self.loaded {
            return None;
        }
        self.positions
            .get(id)
            .map(|position| position.cursor(None))
            .or_else(|| self.listed.get(id).copied())
    }
}

fn kept_key(signer: &str) -> String {
    format!("read-places/{signer}")
}

fn place_key(room: &str) -> String {
    conversations_contract::link::path(&chat_contract::address_of_place(room), None).join("/")
}

fn room_of(conversation: &str) -> Option<String> {
    let path: Vec<&str> = conversation.split('/').collect();
    let (at, _) = conversations_contract::link::of(&path)?;
    chat_contract::room_of(&at.resource.key()).filter(|_| at.anchor.is_empty())
}

impl Chat {
    pub(crate) fn read_methods(&mut self, hosted: &Hosted, cx: &mut Context<Self>) {
        let scoped = hosted.has(WatchReadParts::KIND) && hosted.has(StartReadDisplay::KIND);
        self.reads.scoped = Some(scoped);
        self.follow_reads(cx);
    }

    pub(crate) fn follow_reads(&mut self, cx: &mut Context<Self>) {
        let Some(scoped) = self.reads.scoped else {
            return;
        };
        let reader = self.session.connected && !self.session.signer.is_empty();
        let start = reader && self.reads.places.counting.is_none();
        if !start {
            return;
        }
        let counts =
            cx.follow::<WatchNoticeCounts>(chat_contract::PROGRAM.into(), |chat, counts, cx| {
                match counts {
                    Ok(counts) => chat.counts_landed(counts, cx),
                    Err(refusal) => {
                        cx.log_refused("how many notices each room holds unread", &refusal)
                    }
                }
            });
        self.reads.places.counting = Some(counts);
        if !scoped {
            let follow =
                cx.follow::<WatchReadPlaces>(chat_contract::PROGRAM.into(), |chat, places, cx| {
                    match places {
                        Ok(places) => chat.places_landed(places, cx),
                        Err(refusal) => cx.log_refused("where each room was read", &refusal),
                    }
                });
            self.reads.places.following = Some(follow);
        }
        self.reads.places.carrying = Some(self.carry_reads(cx));
        cx.notify();
    }

    pub(crate) fn list_reads(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.channels.ready() else {
            return;
        };
        let places = &mut self.reads.places;
        if places.counting.is_none() {
            return;
        }
        let rooms: BTreeSet<&str> = list.iter().map(|room| room.channel.id.as_str()).collect();
        let held = places.listed.len();
        places.listed.retain(|id, _| rooms.contains(id.as_str()));
        let left = places.listed.len() != held;
        let unlisted: Vec<String> = (rooms.into_iter())
            .filter(|id| !places.listed.contains_key(*id))
            .map(str::to_owned)
            .collect();
        if left {
            self.follow_listed(Vec::new(), cx);
        }
        self.read_heads(unlisted, cx);
    }

    pub(crate) fn read_refused_heads(&mut self, cx: &mut Context<Self>) {
        let refused = (self.reads.places.heading).take_if(|(_, out)| out.is_none());
        if refused.is_some() {
            self.list_reads(cx);
        }
    }

    fn read_heads(&mut self, rooms: Vec<String>, cx: &mut Context<Self>) {
        let places = &mut self.reads.places;
        let out = places
            .heading
            .as_ref()
            .is_some_and(|(asked, _)| *asked == rooms);
        if out {
            return;
        }
        if rooms.is_empty() {
            places.heading = None;
            return;
        }
        let resources = rooms.iter().map(|id| crate::place::resource(id)).collect();
        let read = cx
            .host()
            .query(conversations_contract::ask::Heads { resources });
        let listing = rooms.clone();
        let task = cx.land(read, move |chat, read, cx| {
            let heads: BTreeMap<String, u64> = match read {
                Ok(heads) => (heads.into_iter())
                    .filter_map(|(room, head)| Some((chat_contract::room_of(&room.key())?, head)))
                    .collect(),
                Err(refusal) => {
                    if let Some((_, out)) = &mut chat.reads.places.heading {
                        *out = None;
                    }
                    return cx.log_refused("the listed rooms' newest messages", &refusal);
                }
            };
            chat.reads.places.heading = None;
            let mut starts = Vec::new();
            for id in listing {
                let head = heads.get(&id).copied().unwrap_or_default();
                starts.push(ReadStart {
                    conversation: place_key(&id),
                    display_after: head,
                });
                chat.reads.places.listed.insert(id, head);
            }
            chat.follow_listed(starts, cx);
            cx.notify();
        });
        self.reads.places.heading = Some((rooms, Some(task)));
    }

    fn follow_listed(&mut self, starts: Vec<ReadStart>, cx: &mut Context<Self>) {
        let ready = self.reads.scoped == Some(true) && self.reads.places.carrying.is_none();
        if ready {
            self.follow_list(starts, cx);
        }
    }

    fn follow_list(&mut self, starts: Vec<ReadStart>, cx: &mut Context<Self>) {
        let places = &mut self.reads.places;
        if !starts.is_empty() {
            cx.host().notify::<StartReadDisplay>(starts);
        }
        places.following = None;
        places.parts.retain(|id, _| places.listed.contains_key(id));
        if places.listed.is_empty() {
            return;
        }
        let rooms: Vec<_> = places.listed.keys().cloned().collect();
        let query = rooms
            .iter()
            .map(|id| ReadPart {
                conversation: place_key(id),
                thread: None,
            })
            .collect();
        places.following =
            Some(
                cx.follow::<WatchReadParts>(query, move |chat, result, cx| match result {
                    Ok(parts) if parts.len() == rooms.len() => {
                        chat.reads.places.parts = rooms.iter().cloned().zip(parts).collect();
                        cx.notify();
                    }
                    Ok(_) => cx.host().log("host.read_parts: missing room positions"),
                    Err(refusal) => cx.log_refused("the listed rooms' positions", &refusal),
                }),
            );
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
        cx.notify();
    }

    fn places_landed(&mut self, places: ReadPlaces, cx: &mut Context<Self>) {
        let held = &mut self.reads.places;
        for place in places.places {
            let Some(room) = room_of(&place.conversation) else {
                continue;
            };
            held.positions.entry(room).or_default().join(&ReadPosition {
                since: place.since,
                timeline: place.read_to,
                threads: place.threads.into_iter().collect(),
            });
        }
        held.loaded = true;
        cx.notify();
    }

    pub(crate) fn take_entry(&mut self, cx: &mut Context<Self>) {
        let entering = self.reads.entering && self.reads.visible;
        if !entering {
            return;
        }
        let Some(room) = self.room.as_ref().filter(|room| room.landing.is_none()) else {
            return;
        };
        let Some(cursor) = self.entry_for(&room.id) else {
            return;
        };
        self.reads.entering = false;
        self.reads.boundary = cursor;
        cx.notify();
    }

    fn entry_for(&self, id: &str) -> Option<u64> {
        self.reads.places.entry(id, self.reads.scoped?)
    }

    fn carry_reads(&self, cx: &mut Context<Self>) -> view::Task<()> {
        let host = cx.host();
        let signer = self.session.signer.clone();
        let kept = view::store::get::<BTreeMap<String, ReadPosition>>(&host, &kept_key(&signer));
        let key = crate::notifier::reads_key(&signer);
        let legacy = view::store::get::<BTreeMap<String, u64>>(&host, &key);
        let asked = async move { Ok::<_, Error>((kept.await?, legacy.await?)) };
        cx.land(asked, move |chat, carried, cx| {
            let places = &mut chat.reads.places;
            places.carrying = None;
            let mut starts = Vec::new();
            match carried {
                Ok((kept, legacy)) => {
                    let migrating = kept.is_some() || legacy.is_some();
                    if migrating {
                        let mut moved = kept.unwrap_or_default();
                        for (room, cursor) in legacy.unwrap_or_default() {
                            let position = moved.entry(room).or_default();
                            position.join(&ReadPosition::at(cursor));
                        }
                        host.notify::<NotifySeenAll>(());
                        for (room, position) in moved {
                            host.notify::<TellShown>(ReadPlace {
                                conversation: place_key(&room),
                                read_to: position.timeline,
                                threads: position.threads.into_iter().collect(),
                                since: position.since,
                            });
                        }
                        view::store::remove(&host, &kept_key(&signer));
                        view::store::remove(&host, &key);
                    }
                    starts.extend(places.listed.iter().map(|(id, &display_after)| ReadStart {
                        conversation: place_key(id),
                        display_after,
                    }));
                }
                Err(refusal) => cx.log_refused("the read positions kept before", &refusal),
            }
            if chat.reads.scoped == Some(true) {
                chat.follow_list(starts, cx);
            }
        })
    }

    fn notices(&self, room: &str) -> u32 {
        self.reads.places.notices.get(room).copied().unwrap_or(0)
    }

    pub(crate) fn unread(&self, room: &crate::ChannelInfo) -> bool {
        self.notices(&room.channel.id) > 0
    }

    pub(crate) fn unread_count(&self, room: &crate::ChannelInfo) -> Option<String> {
        let notices = self.notices(&room.channel.id);
        (notices > 0).then(|| notices.to_string())
    }
}
