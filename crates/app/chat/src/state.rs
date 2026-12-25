//! Everything chat keeps of its rooms, declared once: each table's key and value types. Keys are
//! typed (`store::KeyCodec`: integers big-endian, strings and principals NUL-terminated, so names
//! list by name), values borsh; a tuple key scans by its leading elements.
use ::program::schema::{Table, joined};
use ::program::{Error, QueryCtx, not_found};
pub(crate) use chat_contract::{CHANNELS, ChannelId};
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use store::{Item, Map, Set};

use crate::{ChannelRow, MemberRow, Peer, Principal};

pub const OPENED: Set<ChannelId> = Set::new("open/");
pub const OPENED_NOTED: Item<JoinWalk> = Item::new("open-noted");
pub const CHANNEL_META: Map<ChannelId, BTreeMap<String, String>> = Map::new("channel-meta/");
pub const MEMBERS: Map<(ChannelId, Principal), MemberRow> = Map::new("member/");
pub const SEAT_COUNTS: Map<ChannelId, u64> = Map::new("seat-count/");
pub const JOINED_EVERYONE: Item<JoinWalk> = Item::new("joined-everyone");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub enum JoinWalk {
    After(Vec<u8>),
    Done,
}

pub const UNJOINED: Item<Unjoin> = Item::new("unjoined-uninvolved");
pub const UNJOINED_REVOKED: Item<Unjoin> = Item::new("unjoined-revoked");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub struct Unjoin {
    pub since: u64,
    pub until: u64,
    pub after: Option<Vec<u8>>,
    pub done: bool,
}
type Sha256 = Vec<u8>;
pub const OFFERED: Map<(ChannelId, String), (crate::LinkId, Vec<Sha256>)> = Map::new("offered/");
pub const OFFERING: Set<(crate::LinkId, Sha256, ChannelId, String)> = Set::new("offering/");

pub const PEERS: Map<ChannelId, Peer> = Map::new("linked/");
pub const DELIVERIES: Map<(ChannelId, String), crate::PeerDelivery> = Map::new("delivery/");
pub const DELIVERED_OVER: Map<(ChannelId, String), crate::LinkId> = Map::new("delivered-over/");
pub const UNTAKEN: Map<(ChannelId, String, Vec<u8>), (crate::LinkId, abi::Refusal)> =
    Map::new("untaken/");

pub(crate) const TABLES: &[Table] = &joined::<
    { OWN.len() + mls_groups::TABLES.len() + moves::TABLES.len() },
>(&[OWN, mls_groups::TABLES, moves::TABLES]);

const OWN: &[Table] = &[
    CHANNELS.table(),
    OPENED.table(),
    OPENED_NOTED.table(),
    crate::finding::BY_NAME.table(),
    crate::finding::NOTED.table(),
    crate::shown::SHOWN.table(),
    crate::shown::NOTED.table(),
    CHANNEL_META.table(),
    MEMBERS.table(),
    SEAT_COUNTS.table(),
    JOINED_EVERYONE.table(),
    UNJOINED.table(),
    UNJOINED_REVOKED.table(),
    crate::newcomers::NEWCOMERS_ROOM.table(),
    PEERS.table(),
    DELIVERIES.table(),
    DELIVERED_OVER.table(),
    UNTAKEN.table(),
    OFFERED.table(),
    OFFERING.table(),
    crate::held::HEADS.table(),
    crate::held::MESSAGES.table(),
    crate::held::MESSAGE_IDS.table(),
    crate::held::CLIENTS.table(),
    crate::held::LISTENERS.table(),
    crate::held::NOTICES.table(),
    crate::held::WATCHERS.table(),
    crate::held::ROOM_EPOCHS.table(),
    crate::held::WRAPS.table(),
    crate::held::SEALED_BODIES.table(),
    crate::held::MLS_BODIES.table(),
    crate::held::EMOJIS.table(),
    crate::held::SAVED_AT.table(),
    crate::held::HANDED_THROUGH.table(),
    crate::arriving::LINES.table(),
    crate::arriving::ARRIVING.table(),
    crate::arriving::PLACED.table(),
    crate::arriving::WAITING.table(),
    crate::arriving::PUTTING.table(),
    crate::arriving::LANDED.table(),
    crate::arriving::ANSWERS.table(),
    crate::arriving::RELAYED.table(),
    crate::held::REACTIONS.table(),
    crate::held::ROOTS.table(),
    crate::held::LISTENING.table(),
    crate::held::WATCHING.table(),
    crate::held::ROOM_WORDS.table(),
    crate::held::WORDS.table(),
    crate::held::SEALED_READERS.table(),
    crate::held::SAVED.table(),
    crate::whose::HANDED_TO.table(),
];

pub(crate) fn room(ctx: &QueryCtx, id: &String) -> Result<Option<ChannelRow>, Error> {
    let row = CHANNELS.get(ctx, id)?;
    row.map(|row| crate::whose::as_owned(ctx, row)).transpose()
}

pub(crate) fn channel(ctx: &QueryCtx, id: &str) -> Result<ChannelRow, Error> {
    room(ctx, &id.to_owned())?.ok_or_else(|| not_found(format!("no channel {id}")))
}
