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
    rooms: Vec<ChannelInfo>,
    _following: Option<Task<()>>,
}

impl Named {
    pub(crate) fn get(&self, id: &str) -> Option<&ChannelInfo> {
        self.rooms.iter().find(|info| info.channel.id == id)
    }

    pub(crate) fn rooms(&self) -> impl Iterator<Item = &ChannelInfo> {
        self.rooms.iter()
    }
}

impl Chat {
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
        let held = std::mem::take(&mut self.named.rooms);
        let still = held
            .into_iter()
            .filter(|info| ids.contains(&info.channel.id));
        self.named = Named {
            rooms: still.collect(),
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
            async move { Ok(rooms(answer.await?)) }
        },
        |chat, read, cx| match read {
            Ok(rooms) => {
                chat.named.rooms = rooms;
                cx.notify();
                chat.settle(crate::settle::Moved::CHANNELS, cx);
            }
            Err(refusal) => cx.log_refused("the rooms the screen names", &refusal),
        },
    )
}
