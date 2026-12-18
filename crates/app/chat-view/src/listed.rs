//! A room as chat's list shows it: chat's own row and meta, and the head conversations keeps of
//! the whole place, read together (`notifier::listed`).
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub channel: chat::ChannelRow,
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
    #[serde(default)]
    pub head_seq: u64,
}

impl ChannelInfo {
    pub fn of(info: ::chat::ChannelInfo, head_seq: u64) -> ChannelInfo {
        ChannelInfo {
            channel: info.channel,
            meta: info.meta,
            head_seq,
        }
    }
}
