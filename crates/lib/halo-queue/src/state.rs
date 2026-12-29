//! What the queue keeps of each open request: its ticket and wait, its node or that none claimed
//! it, its stream and early events, a moved expiry, its requester's delivery prefix, and what each
//! renamed requester became.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Ticket;
use program::schema::Table;
use scheduler_contract::EntryId;
use store::{Item, Map, Renamed, Set};

use crate::{Call, End, Queued, Row};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Stored {
    pub(crate) row: Row,
    pub(crate) ticket: Ticket,
    pub(crate) wait: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct HeldCall {
    pub(crate) call: Call,
    pub(crate) ticket: Ticket,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Waiting {
    pub(crate) queued: Queued,
    pub(crate) ticket: Ticket,
    pub(crate) wait: u64,
    pub(crate) expiry: Option<EntryId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Stream {
    pub(crate) next: u64,
    pub(crate) moved: u64,
    pub(crate) ending: Option<(u64, End)>,
}

pub(crate) const REQUESTS: Map<u64, Stored> = Map::new("queue/request/");
pub(crate) const QUEUED: Map<u64, Waiting> = Map::new("queue/queued/");
pub(crate) const ASSIGNED: Set<(Vec<u8>, u64)> = Set::new("queue/assigned/");
pub(crate) const COUNT: Item<u64> = Item::new("queue/count");
pub(crate) const WAIT: Item<u64> = Item::new("queue/wait");
pub(crate) const STREAMS: Map<u64, Stream> = Map::new("queue/stream/");
pub(crate) const EARLY: Map<(u64, u64), Vec<u8>> = Map::new("queue/early/");
pub(crate) const EXPIRIES: Map<u64, u64> = Map::new("queue/expiry/");
pub(crate) const DELIVERING: Set<(Vec<u8>, u64)> = Set::new("queue/delivering/");
pub(crate) const CALLS: Map<u64, HeldCall> = Map::new("queue/call/");
pub(crate) const NAMES: Renamed = Renamed::new("queue/program-name/");

// What a program whose requests this queue keeps names beside its own tables.
pub const TABLES: &[Table] = &[
    REQUESTS.table(),
    QUEUED.table(),
    ASSIGNED.table(),
    COUNT.table(),
    WAIT.table(),
    STREAMS.table(),
    EARLY.table(),
    EXPIRIES.table(),
    DELIVERING.table(),
    NAMES.table(),
    CALLS.table(),
];
