//! Everything egress keeps: each registered service with its owner, who serves it and its endpoint, each unregistered name's last owner, which key serves which service, what its host offers and when it last signed `Serve`, each service's next turn in the election, every open request with
//! its ticket, wait, expiry, node, the account it was sent as and the height a hand-off gave it
//! its node, and an events request's stream.
use borsh::{BorshDeserialize, BorshSerialize};
use store::{Item, Kind, Map, Owned, Set};

use ::program::Ticket;

use crate::{
    AccountNumber, Capability, Endpoint, NodeRow, RequestRow, Route, Servers, ServiceRow, StreamEnd,
};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Stored {
    pub row: RequestRow,
    pub ticket: Ticket,
    /// The blocks the request waits for its answer, and an events request for each next
    /// event: the expiry moves this far past every event.
    pub wait: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Unlabelled {
    pub kind: String,
    pub class: String,
    pub segment: u32,
    pub account: AccountNumber,
}

impl Unlabelled {
    pub fn labelled(self) -> Route {
        Route {
            kind: self.kind,
            class: self.class,
            segment: self.segment,
            account: self.account,
            labels: Vec::new(),
        }
    }
}

pub struct Service;

impl Kind for Service {
    const KIND: &'static str = "egress.service";
}

pub const SERVICES: Map<String, Owned<ServiceRow, Service>> = Map::new("service/");
pub const RETIRED: Map<String, AccountNumber> = Map::new("retired/");
pub const NODES: Map<Vec<u8>, NodeRow> = Map::new("node/");
pub const SERVING: Set<(String, Vec<u8>)> = Set::new("serving/");
pub const ELECTED: Map<String, Vec<u8>> = Map::new("elected/");
pub const REQUESTS: Map<u64, Stored> = Map::new("request/");
pub const ASSIGNED: Set<(Vec<u8>, u64)> = Set::new("assigned/");
pub const SENDERS: Map<u64, AccountNumber> = Map::new("sender/");
pub const COUNT: Item<u64> = Item::new("count");
pub const ROUTES: Map<String, Route> = Map::new("routes/");
pub const UNLABELLED: Map<String, Unlabelled> = Map::new("route/");
pub const PICKED: Map<u64, (u64, u32)> = Map::new("picked/");
pub const HANDED: Map<u64, u64> = Map::new("handed/");
pub const SERVED: Map<Vec<u8>, u64> = Map::new("served/");
pub const ENDPOINTS: Map<String, Endpoint> = Map::new("endpoint/");
pub const CAPABILITIES: Map<Vec<u8>, Vec<Capability>> = Map::new("capabilities/");
pub const RESERVED_NODES: Map<String, Vec<Vec<u8>>> = Map::new("reserved-nodes/");
pub const SERVERS: Map<String, Servers> = Map::new("servers/");
pub const ELIGIBLE: Set<(String, u32, Vec<u8>)> = Set::new("eligible/");

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Stream {
    pub next: u64,
    pub moved: u64,
    pub ending: Option<Ending>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Ending {
    pub events: u64,
    pub end: StreamEnd,
}

pub const STREAMS: Map<u64, Stream> = Map::new("stream/");
pub const EARLY: Map<(u64, u64), Vec<u8>> = Map::new("early/");
// The scheduled expiry of a request whose stream moved it, apart from its row, so a moving
// stream rewrites eight bytes a block and not the whole request.
pub const EXPIRIES: Map<u64, u64> = Map::new("expiry/");
