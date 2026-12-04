//! What the queue keeps: each open request with its ticket and wait, each queued request no node
//! has claimed yet, the requests assigned to each node, the last id, each events request's stream
//! with the events that came early, the expiry a moving stream rescheduled, apart from its row,
//! and each open request that streams, under its requester and delivery prefix.
use borsh::{BorshDeserialize, BorshSerialize};
use program::Ticket;
use scheduler_contract::EntryId;
use store::{Item, Map, Set};

use crate::{Call, End, Queued, Row};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Stored {
    pub(crate) row: Row,
    pub(crate) ticket: Ticket,
    pub(crate) wait: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Held {
    pub(crate) call: Call,
    pub(crate) ticket: Ticket,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Waiting {
    pub(crate) queued: Queued,
    pub(crate) ticket: Ticket,
    pub(crate) wait: u64,
    pub(crate) expiry: Option<EntryId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Stream {
    pub(crate) next: u64,
    pub(crate) moved: u64,
    pub(crate) ending: Option<(u64, End)>,
}

pub(crate) const REQUESTS: Map<u64, Stored> = Map::new("queue/request/");
pub(crate) const QUEUED: Map<u64, Waiting> = Map::new("queue/queued/");
pub(crate) const ASSIGNED: Set<(Vec<u8>, u64)> = Set::new("queue/assigned/");
pub(crate) const COUNT: Item<u64> = Item::new("queue/count");
pub(crate) const STREAMS: Map<u64, Stream> = Map::new("queue/stream/");
pub(crate) const EARLY: Map<(u64, u64), Vec<u8>> = Map::new("queue/early/");
pub(crate) const EXPIRIES: Map<u64, u64> = Map::new("queue/expiry/");
pub(crate) const DELIVERING: Set<(Vec<u8>, u64)> = Set::new("queue/delivering/");
pub(crate) const CALLS: Map<u64, Held> = Map::new("queue/call/");
