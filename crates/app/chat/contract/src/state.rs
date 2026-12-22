use crate::{ChannelRow, MemberRow, Peer, Principal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use std::collections::BTreeMap;
use store::{Item, Kind, Map, Owned, Set};

type ChannelId = String;

pub const CHANNELS: Map<ChannelId, Owned<ChannelRow>> = Map::new("channel/");
pub const OPENED: Set<ChannelId> = Set::new("open/");
pub const OPENED_NOTED: Item<JoinWalk> = Item::new("open-noted");
pub const CHANNEL_META: Map<ChannelId, BTreeMap<String, String>> = Map::new("channel-meta/");
pub const MEMBERS: Map<(ChannelId, Principal), MemberRow> = Map::new("member/");
pub const SEAT_COUNTS: Map<ChannelId, u64> = Map::new("seat-count/");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub enum JoinWalk {
    After(Vec<u8>),
    Done,
}

pub const PEERS: Map<ChannelId, Peer> = Map::new("linked/");
pub const DELIVERIES: Map<(ChannelId, String), crate::PeerDelivery> = Map::new("delivery/");
pub const DELIVERED_OVER: Map<(ChannelId, String), crate::LinkId> = Map::new("delivered-over/");

pub const UNTAKEN: Map<(ChannelId, String, Vec<u8>), (crate::LinkId, abi::Refusal)> =
    Map::new("untaken/");

impl Kind for ChannelRow {
    const KIND: &'static str = "chat.channel";
}
