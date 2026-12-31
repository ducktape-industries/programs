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

/// The id chat came under first, once it was asked for.
pub(crate) const FIRST_ID: Item<::program::ProgramId> = Item::new("first-id");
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

type Sha256 = Vec<u8>;
pub const OFFERED: Map<(ChannelId, String), (crate::LinkId, Vec<Sha256>)> = Map::new("offered/");
pub const OFFERING: Set<(crate::LinkId, Sha256, ChannelId, String)> = Set::new("offering/");

pub const PEERS: Map<ChannelId, Peer> = Map::new("linked/");
pub const DELIVERIES: Map<(ChannelId, String), crate::PeerDelivery> = Map::new("delivery/");
pub const DELIVERED_OVER: Map<(ChannelId, String), crate::LinkId> = Map::new("delivered-over/");
pub const UNTAKEN: Map<(ChannelId, String, Vec<u8>), (crate::LinkId, abi::Refusal)> =
    Map::new("untaken/");

pub(crate) const TABLES: &[Table] =
    &joined::<{ OWN.len() + moves::TABLES.len() }>(&[OWN, moves::TABLES]);

const OWN: &[Table] = &[
    CHANNELS.table(),
    FIRST_ID.table(),
    OPENED.table(),
    OPENED_NOTED.table(),
    crate::finding::BY_NAME.table(),
    crate::finding::NOTED.table(),
    crate::finding::ARCHIVED_BY_NAME.table(),
    crate::finding::ARCHIVED_NOTED.table(),
    crate::shown::SHOWN.table(),
    crate::shown::NOTED.table(),
    CHANNEL_META.table(),
    MEMBERS.table(),
    SEAT_COUNTS.table(),
    crate::people::SEATED.table(),
    crate::people::NOTED.table(),
    crate::newcomers::NEWCOMERS_ROOM.table(),
    crate::networks::WRITE_DIRECTLY.table(),
    crate::networks::LEFT.table(),
    crate::hearing::HEARS.table(),
    crate::hearing::HEARD_IN.table(),
    crate::hearing::NAMES.table(),
    PEERS.table(),
    DELIVERIES.table(),
    DELIVERED_OVER.table(),
    UNTAKEN.table(),
    OFFERED.table(),
    OFFERING.table(),
    crate::arriving::LINES.table(),
    crate::arriving::ARRIVING.table(),
    crate::arriving::PLACED.table(),
    crate::arriving::WAITING.table(),
    crate::arriving::PUTTING.table(),
    crate::arriving::LANDING.table(),
    crate::arriving::COPIES.table(),
    crate::arriving::COPIES_ALL_SHARED.table(),
    crate::arriving::ANSWERS.table(),
    crate::arriving::LAST.table(),
    crate::whose::HANDED_TO.table(),
];

pub(crate) fn room(ctx: &QueryCtx, id: &String) -> Result<Option<ChannelRow>, Error> {
    let row = CHANNELS.get(ctx, id)?;
    row.map(|row| crate::whose::as_it_stands(ctx, row))
        .transpose()
}

pub(crate) fn every_room(ctx: &QueryCtx) -> Result<Vec<(ChannelId, ChannelRow)>, Error> {
    let every = CHANNELS.all(ctx)?.into_iter();
    every
        .map(|(id, row)| Ok((id, crate::whose::as_it_stands(ctx, row)?)))
        .collect()
}

pub(crate) fn channel(ctx: &QueryCtx, id: &str) -> Result<ChannelRow, Error> {
    room(ctx, &id.to_owned())?.ok_or_else(|| {
        not_found(format!(
            "no channel {id}: RoomsNamed finds a room by its name and answers its id"
        ))
    })
}
