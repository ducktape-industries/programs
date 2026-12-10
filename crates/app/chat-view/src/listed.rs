//! A room as chat's list shows it: chat's own row and meta, and the head conversations keeps of
//! its timeline with whether the reader wrote it, read together (`notifier::listed`).
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub channel: chat::ChannelRow,
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
    #[serde(default)]
    pub head_seq: u64,
    #[serde(default)]
    pub head_mine: bool,
}

impl ChannelInfo {
    pub fn of(info: ::chat::ChannelInfo, head_seq: u64, head_mine: bool) -> ChannelInfo {
        ChannelInfo {
            channel: info.channel,
            meta: info.meta,
            head_seq,
            head_mine,
        }
    }
}
