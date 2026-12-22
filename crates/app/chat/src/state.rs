//! Everything chat keeps of its rooms, declared once: each table's key and value types. Keys are
//! typed (`store::KeyCodec`: integers big-endian, strings and principals NUL-terminated, so names
//! list by name), values borsh; a tuple key scans by its leading elements.
use ::program::{Error, QueryCtx, not_found};
pub(crate) use chat_contract::{
    CHANNEL_META, CHANNELS, DELIVERED_OVER, DELIVERIES, JoinWalk, MEMBERS, OPENED, OPENED_NOTED,
    PEERS, SEAT_COUNTS, UNTAKEN,
};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::ChannelRow;
use store::Item;

pub const JOINED_EVERYONE: Item<JoinWalk> = Item::new("joined-everyone");

pub const UNJOINED: Item<Unjoin> = Item::new("unjoined-uninvolved");
pub const UNJOINED_REVOKED: Item<Unjoin> = Item::new("unjoined-revoked");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub struct Unjoin {
    pub since: u64,
    pub until: u64,
    pub after: Option<Vec<u8>>,
    pub done: bool,
}

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CHANNELS.table(),
    OPENED.table(),
    OPENED_NOTED.table(),
    CHANNEL_META.table(),
    MEMBERS.table(),
    SEAT_COUNTS.table(),
    JOINED_EVERYONE.table(),
    UNJOINED.table(),
    UNJOINED_REVOKED.table(),
    PEERS.table(),
    DELIVERIES.table(),
    DELIVERED_OVER.table(),
    UNTAKEN.table(),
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
];

pub(crate) fn channel(ctx: &QueryCtx, id: &str) -> Result<ChannelRow, Error> {
    CHANNELS
        .get(ctx, &id.to_owned())?
        .ok_or_else(|| not_found(format!("no channel {id}")))
}
