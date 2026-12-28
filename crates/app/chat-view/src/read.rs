//! The centre owns positions, and the notifier tells it where a room never read begins
//! (`notifier/origins.rs`). Entry freezes the divider from the centre's first answer about the open
//! room, independent of later advances.
use std::collections::BTreeMap;

use conversations_contract::ReadPosition;
use serde::{Deserialize, Serialize};
use view::methods::{
    Hosted, Method, NoticeCounts, PartRead, ReadPart, ReadPlaces, StartReadDisplay,
    WatchNoticeCounts, WatchReadParts, WatchReadPlaces,
};
use view::prelude::*;

use crate::Chat;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Places {
    #[serde(skip)]
    pub(crate) positions: BTreeMap<String, ReadPosition>,
    #[serde(skip)]
    open: Option<Open>,
    #[serde(skip)]
    following: Option<view::Task<()>>,
    #[serde(skip)]
    counting: Option<view::Task<()>>,
    notices: BTreeMap<String, u32>,
    #[serde(skip)]
    has_counted: bool,
    #[serde(skip)]
    loaded: bool,
}

struct Open {
    room: String,
    read: Option<PartRead>,
    _following: view::Task<()>,
}

impl Places {
    fn entry(&self, id: &str, scoped: bool) -> Option<u64> {
        if scoped {
            let open = self.open.as_ref().filter(|open| open.room == id)?;
            let read = open.read.as_ref()?;
            return read.read_to.max(read.display_after);
        }
        let read = self.positions.get(id);
        let read = read.map_or(0, |position| position.cursor(None));
        self.loaded.then_some(read)
    }
}

pub(crate) fn place_key(room: &str) -> String {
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
        cx.notify();
    }

    pub(crate) fn follow_open(&mut self, cx: &mut Context<Self>) {
        let places = &mut self.reads.places;
        let follows = self.reads.scoped == Some(true) && places.counting.is_some();
        if !follows {
            return;
        }
        let Some(room) = self.room.as_ref().map(|room| room.id.clone()) else {
            places.open = None;
            return;
        };
        if places.open.as_ref().is_some_and(|open| open.room == room) {
            return;
        }
        let part = ReadPart {
            conversation: place_key(&room),
            thread: None,
        };
        let following = cx.follow::<WatchReadParts>(vec![part], |chat, read, cx| match read {
            Ok(read) => {
                if let Some(open) = &mut chat.reads.places.open {
                    open.read = read.into_iter().next();
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("where the open room was read", &refusal),
        });
        self.reads.places.open = Some(Open {
            room,
            read: None,
            _following: following,
        });
    }

    fn counts_landed(&mut self, counts: NoticeCounts, cx: &mut Context<Self>) {
        let places = &mut self.reads.places;
        let is_every_count = !std::mem::replace(&mut places.has_counted, true);
        if is_every_count {
            places.notices.clear();
        }
        let notices = &mut places.notices;
        for count in counts.counts {
            let Some(room) = room_of(&count.conversation) else {
                continue;
            };
            match count.unread {
                0 => notices.remove(&room),
                unread => notices.insert(room, unread),
            };
        }
        self.rooms_moved(cx);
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
