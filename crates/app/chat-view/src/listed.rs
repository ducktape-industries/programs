//! The rooms chat holds: the reader's list as chat answers it, each room with its head and the
//! reader's seat, and beside it the rooms asked for by id that the list leaves out. What a block
//! moved of them is read again by id, and the list whole only where a block may have been missed.
//! A head is never kept: `None` until this run reads it.
use std::collections::{BTreeMap, BTreeSet};

use chat_contract::{PageRequest, Principal, ask};
use conversations_contract::view::Stored;
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::heard::Heard;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub channel: chat_contract::ChannelRow,
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
    #[serde(skip)]
    pub head_seq: Option<u64>,
    #[serde(default)]
    pub seated: bool,
}

impl From<chat_contract::Room> for ChannelInfo {
    fn from(room: chat_contract::Room) -> Self {
        ChannelInfo {
            channel: room.info.channel,
            meta: room.info.meta,
            head_seq: room.head,
            seated: room.seated,
        }
    }
}

impl ChannelInfo {
    fn listed(&self) -> bool {
        let others = chat_contract::is_direct(&self.channel.id) && !self.seated;
        !self.channel.archived && !others
    }
}

/// The rooms asked for by id that the list leaves out: archived, others' direct rooms, or `None`
/// where chat has no such room.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Beside(BTreeMap<String, Option<ChannelInfo>>);

impl Beside {
    pub(crate) fn get(&self, id: &str) -> Option<&ChannelInfo> {
        self.0.get(id)?.as_ref()
    }

    pub(crate) fn rooms(&self) -> impl Iterator<Item = &ChannelInfo> {
        self.0.values().flatten()
    }

    /// Keeps the rooms `wanted` names that `list` leaves out, and answers those not read yet.
    pub(crate) fn want(
        &mut self,
        list: &[ChannelInfo],
        wanted: impl IntoIterator<Item = String>,
    ) -> BTreeSet<String> {
        let listed: BTreeSet<&str> = list.iter().map(|info| info.channel.id.as_str()).collect();
        let wanted: BTreeSet<String> = (wanted.into_iter())
            .filter(|id| !listed.contains(id.as_str()))
            .collect();
        self.0.retain(|id, _| wanted.contains(id));
        (wanted.into_iter())
            .filter(|id| !self.0.contains_key(id))
            .collect()
    }
}

/// What moved since the rooms were last asked for.
#[derive(Default)]
pub(crate) struct Moved {
    every: bool,
    rooms: BTreeSet<String>,
    // moved where they are held alone: a post, or a direct room's row, lists no other room
    where_held: BTreeSet<String>,
}

#[derive(Clone)]
pub(crate) enum Asked {
    Every,
    Of(BTreeSet<String>),
}

pub(crate) enum Read {
    Every(Vec<ChannelInfo>),
    Of(BTreeSet<String>, Vec<ChannelInfo>),
}

impl Moved {
    pub(crate) fn heard(&mut self, heard: Heard<'_>, reader: Option<&Principal>, stored: &Stored) {
        self.every |= heard.chat_missed() || heard.talk_missed();
        let (direct, rooms): (BTreeSet<String>, BTreeSet<String>) =
            (chat_contract::view::channels_written(heard.chat_keys()).into_iter())
                .partition(|id| chat_contract::is_direct(id));
        self.rooms.extend(rooms);
        if let Some(reader) = reader {
            let seats = chat_contract::view::seats_written(heard.chat_keys(), reader);
            self.rooms.extend(seats);
        }
        let heads = conversations_contract::view::heads_written(heard.talk_keys(), stored);
        let heads = heads
            .iter()
            .filter_map(|room| chat_contract::room_of(&room.key()));
        self.where_held.extend(direct.into_iter().chain(heads));
    }

    pub(crate) fn every(&mut self) {
        self.every = true;
    }

    /// Asks for `rooms` by id; whether any was not asked for already.
    pub(crate) fn ask(&mut self, rooms: BTreeSet<String>) -> bool {
        let asked = self.rooms.len();
        self.rooms.extend(rooms);
        self.rooms.len() > asked
    }

    /// What to ask next of what moved, `list` being the rooms held; the rooms beside the list
    /// follow a list read whole.
    pub(crate) fn take(&mut self, list: Option<&[ChannelInfo]>, beside: &Beside) -> Option<Asked> {
        let moved = std::mem::take(self);
        let Some(list) = list.filter(|_| !moved.every) else {
            self.rooms = beside.0.keys().cloned().collect();
            return Some(Asked::Every);
        };
        let mut rooms = moved.rooms;
        let held = (list.iter().map(|info| &info.channel.id)).chain(beside.0.keys());
        rooms.extend(held.filter(|id| moved.where_held.contains(*id)).cloned());
        (!rooms.is_empty()).then_some(Asked::Of(rooms))
    }

    pub(crate) fn put_back(&mut self, asked: Asked) {
        match asked {
            Asked::Every => self.every = true,
            Asked::Of(rooms) => self.rooms.extend(rooms),
        }
    }
}

pub(crate) async fn read(
    host: Host,
    reader: Option<Principal>,
    asked: Asked,
) -> Result<Read, Error> {
    let ids = match asked {
        Asked::Every => {
            let every = host.query_all(|after| ask::Rooms {
                reader: reader.clone(),
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
                heads: true,
            });
            let rooms = every.await?.into_iter().map(ChannelInfo::from);
            return Ok(Read::Every(rooms.collect()));
        }
        Asked::Of(ids) => ids,
    };
    let named = ask::RoomsOf {
        reader,
        ids: ids.iter().cloned().collect(),
    };
    let rooms = host.query(named).await?.into_iter().map(ChannelInfo::from);
    Ok(Read::Of(ids, rooms.collect()))
}

fn same_room(held: &ChannelInfo, read: &ChannelInfo) -> bool {
    let heard = held.head_seq.is_some() == read.head_seq.is_some();
    let seat = held.seated == read.seated;
    heard && seat && held.channel == read.channel && held.meta == read.meta
}

fn same_rooms(held: &[ChannelInfo], read: &[ChannelInfo]) -> bool {
    let mut rooms = held.iter().zip(read);
    held.len() == read.len() && rooms.all(|(held, read)| same_room(held, read))
}

/// Lands `read` in the `list`, what it answered of a room not listed going `beside` it; whether a
/// room moved in more than its newest message.
pub(crate) fn landed(list: &mut Vec<ChannelInfo>, beside: &mut Beside, read: Read) -> bool {
    let (asked, rooms) = match read {
        Read::Every(rooms) => {
            let moved = !same_rooms(list, &rooms);
            *list = rooms;
            return moved;
        }
        Read::Of(asked, rooms) => (asked, rooms),
    };
    let mut moved = false;
    let mut rooms: BTreeMap<String, ChannelInfo> = (rooms.into_iter())
        .map(|info| (info.channel.id.clone(), info))
        .collect();
    for id in asked {
        let at = list.iter().position(|held| held.channel.id == id);
        let room = rooms.remove(&id);
        let listed = room.as_ref().is_some_and(ChannelInfo::listed);
        let held = match at {
            Some(at) => Some(Some(&list[at])),
            None => beside.0.get(&id).map(Option::as_ref),
        };
        let same = match (held, &room) {
            (Some(Some(held)), Some(room)) => same_room(held, room),
            (Some(None), None) => true,
            _ => false,
        };
        moved |= !same || at.is_some() != listed;
        match listed {
            true => beside.0.remove(&id),
            false => beside.0.insert(id.clone(), room.clone()),
        };
        match (at, room.filter(|_| listed)) {
            (Some(at), Some(room)) => list[at] = room,
            (None, Some(room)) => {
                let after = list.iter().position(|held| held.channel.id > id);
                list.insert(after.unwrap_or(list.len()), room);
            }
            (Some(at), None) => {
                list.remove(at);
            }
            (None, None) => {}
        }
    }
    moved
}
