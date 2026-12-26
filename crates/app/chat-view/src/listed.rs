//! A room as chat answers it for the reader, and the rooms the screen names by id beside the list:
//! the open one, which keeps its name as it leaves the list, and the inbox's the list leaves out.
use std::collections::{BTreeMap, BTreeSet};

use chat_contract::{Principal, ask};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::Chat;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub channel: chat_contract::ChannelRow,
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
    #[serde(default)]
    pub seated: bool,
}

impl From<chat_contract::Room> for ChannelInfo {
    fn from(room: chat_contract::Room) -> Self {
        ChannelInfo {
            channel: room.info.channel,
            meta: room.info.meta,
            seated: room.seated,
        }
    }
}

pub(crate) fn rooms(answered: Vec<chat_contract::Room>) -> Vec<ChannelInfo> {
    answered.into_iter().map(ChannelInfo::from).collect()
}

/// Each room asked for as chat answered it, `None` where the network holds no such room.
pub(crate) fn answered(
    ids: &BTreeSet<String>,
    rooms: Vec<chat_contract::Room>,
) -> BTreeMap<String, Option<ChannelInfo>> {
    let mut answered: BTreeMap<_, _> = ids.iter().map(|id| (id.clone(), None)).collect();
    let held = rooms.into_iter().map(ChannelInfo::from);
    answered.extend(held.map(|info| (info.channel.id.clone(), Some(info))));
    answered
}

pub(crate) fn unlisted(
    list: &[ChannelInfo],
    wanted: impl IntoIterator<Item = String>,
) -> BTreeSet<String> {
    let listed: BTreeSet<&str> = list.iter().map(|info| info.channel.id.as_str()).collect();
    (wanted.into_iter())
        .filter(|id| crate::place::is_room(id) && !listed.contains(id.as_str()))
        .collect()
}

#[derive(Default)]
pub(crate) struct Named {
    reader: Option<Principal>,
    ids: BTreeSet<String>,
    /// each room as chat last answered it, `None` where the network holds no such room; one still
    /// being read is not here
    rooms: BTreeMap<String, Option<ChannelInfo>>,
    _following: Option<Task<()>>,
}

impl Named {
    pub(crate) fn get(&self, id: &str) -> Option<&ChannelInfo> {
        self.rooms.get(id)?.as_ref()
    }

    pub(crate) fn is_out(&self, id: &str) -> bool {
        self.ids.contains(id) & !self.rooms.contains_key(id)
    }
}

impl Chat {
    /// Whether chat answered that the network holds no such room: a direct room before its first
    /// message, or a link to nothing. One still being read is not told so.
    pub(crate) fn is_unheld(&self, id: &str) -> bool {
        matches!(self.named.rooms.get(id), Some(None)) & self.info(id).is_none()
    }

    /// Whether the open room is a link to nothing, and no direct room its first message would make.
    pub(crate) fn leads_nowhere(&self) -> bool {
        let id = self.room_id();
        !chat_contract::is_direct(&id) && self.is_unheld(&id)
    }

    pub(crate) fn settle_named(&mut self, cx: &mut Context<Self>) {
        let list = self.channels.ready().map(Vec::as_slice);
        let shown = self.inbox.as_ref().filter(|_| self.inbox_open);
        let saved = shown.map(|inbox| inbox.read(|inbox| inbox.saved_rooms()));
        let open = (self.room.iter()).map(|room| room.id.clone());
        let mut ids: BTreeSet<String> = open.filter(|id| crate::place::is_room(id)).collect();
        if let Some(list) = list {
            ids.extend(unlisted(list, saved.into_iter().flatten()));
        }
        let reader = self.me();
        let asked = self.named.ids == ids && self.named.reader == reader;
        if asked {
            return;
        }
        let mut rooms = std::mem::take(&mut self.named.rooms);
        rooms.retain(|id, _| ids.contains(id));
        self.named = Named {
            rooms,
            _following: (!ids.is_empty()).then(|| follow(&reader, &ids, cx)),
            reader,
            ids,
        };
        cx.notify();
    }
}

fn follow(reader: &Option<Principal>, ids: &BTreeSet<String>, cx: &mut Context<Chat>) -> Task<()> {
    let (reader, ids) = (reader.clone(), ids.clone());
    cx.keep(
        move |_, reading| {
            let answer = reading.host().query(ask::RoomsOf {
                reader: reader.clone(),
                ids: ids.iter().cloned().collect(),
            });
            let ids = ids.clone();
            async move { Ok(answered(&ids, answer.await?)) }
        },
        |chat, read, cx| match read {
            Ok(rooms) => {
                chat.named.rooms = rooms;
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the rooms the screen names", &refusal),
        },
    )
}
