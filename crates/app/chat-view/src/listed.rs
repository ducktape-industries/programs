//! A room as chat's list shows it: chat's own row and meta, and the head conversations keeps of
//! the whole place, read together (`notifier::listed`). The head is never kept: `None` until this
//! run reads it.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub channel: chat::ChannelRow,
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
    #[serde(skip)]
    pub head_seq: Option<u64>,
}

impl ChannelInfo {
    pub fn of(info: ::chat::ChannelInfo, head_seq: u64) -> ChannelInfo {
        ChannelInfo {
            channel: info.channel,
            meta: info.meta,
            head_seq: Some(head_seq),
        }
    }
}

pub(crate) fn same_room(held: &ChannelInfo, read: &ChannelInfo) -> bool {
    let heard = held.head_seq.is_some() == read.head_seq.is_some();
    heard && held.channel == read.channel && held.meta == read.meta
}

pub(crate) fn same_rooms(held: &[ChannelInfo], read: &[ChannelInfo]) -> bool {
    held.len() == read.len()
        && held
            .iter()
            .zip(read)
            .all(|(held, read)| same_room(held, read))
}
