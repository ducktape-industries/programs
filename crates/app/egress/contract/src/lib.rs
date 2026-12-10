//! The egress program's interface: requests to services outside the chain, their answers and
//! streams, the nodes serving them, and the queries it answers. HTTP's own wire is abi's.
pub mod state;
pub mod tools;
pub use abi::role::halo::http;
pub use store::{PageRequest, PageResponse};

use abi::kernel::scheduler::EntryId;
use abi::role::halo::Capability;
use abi::{AccountNumber, BlobId, NetworkId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use sha2::Digest as _;

pub const DEFAULT_WAIT: u64 = 64;

pub const HTTP: &str = "http";
pub const RELAY: &str = "relay";
pub const CROSSPOND: &str = "crosspond";
pub const RESERVED: [&str; 3] = [HTTP, RELAY, CROSSPOND];

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Request {
    Relay {
        note: Vec<u8>,
    },
    Http {
        service: String,
        head: http::Head,
        body: Vec<BlobId>,
    },
    Crosspond {
        link: NetworkId,
    },
}

impl Request {
    pub fn service(&self) -> &str {
        match self {
            Request::Relay { .. } => RELAY,
            Request::Http { service, .. } => service,
            Request::Crosspond { .. } => CROSSPOND,
        }
    }

    pub fn parts(&self) -> &[BlobId] {
        match self {
            Request::Relay { .. } | Request::Crosspond { .. } => &[],
            Request::Http { body, .. } => body,
        }
    }
}

/// One secret an injecting request's headers take: the header's name and the secret's chain path.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Inject {
    pub header: String,
    pub secret: String,
}

pub fn destination(
    service: &str,
    target: &str,
    endpoint: Option<&Endpoint>,
) -> Option<(String, Option<[u8; 32]>)> {
    if service == HTTP {
        return Some((origin(target)?, None));
    }
    let dest = ducklink::path(PROGRAM, &["service", service])?;
    let pinned = endpoint.map(|endpoint| (endpoint.code, endpoint.base.clone()));
    Some((
        dest,
        Some(sha2::Sha256::digest(abi::encode(&pinned)).into()),
    ))
}

fn origin(target: &str) -> Option<String> {
    let (scheme, rest) = target.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    match host.is_empty() {
        true => None,
        false => Some(format!(
            "{}://{}",
            scheme.to_ascii_lowercase(),
            host.to_ascii_lowercase()
        )),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Answer {
    Output(Vec<u8>),
    Failed(String),
    Declined(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Delivery {
    Whole,
    Events { deliver: Vec<u8> },
    Batches { deliver: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Event {
    pub id: u64,
    pub seq: u64,
    pub data: Vec<u8>,
}

impl Event {
    pub fn payload(&self, deliver: &[u8]) -> Vec<u8> {
        let mut payload = deliver.to_vec();
        payload.extend(abi::encode(self));
        payload
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum StreamEnd {
    Complete {
        status: u16,
        headers: Vec<(String, String)>,
    },
    Cut {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ServiceRow {
    pub name: String,
    pub owner: AccountNumber,
    pub nodes: Vec<Vec<u8>>,
    pub registered: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RequestRow {
    pub id: u64,
    pub requester: ProgramId,
    pub request: Request,
    pub delivery: Delivery,
    pub node: Vec<u8>,
    pub made: u64,
    pub expiry: EntryId,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NodeRow {
    pub key: Vec<u8>,
    pub services: Vec<String>,
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Endpoint {
    pub code: BlobId,
    pub needs: Vec<Capability>,
    pub base: Option<String>,
}

pub const PROGRAM: &str = "egress";

// A registered service as Service and Services answer it, owned as ownership records its row.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RegisteredService {
    pub name: String,
    pub owner: ownership_contract::Party,
    pub nodes: Vec<Vec<u8>>,
    pub registered: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Op {
    Register {
        service: String,
    },
    Assign {
        service: String,
        nodes: Vec<Vec<u8>>,
    },
    Serve {
        services: Vec<String>,
    },
    Request {
        request: Request,
        delivery: Delivery,
        wait: Option<u64>,
    },
    Answer {
        id: u64,
        answer: Answer,
    },
    Events(Vec<Event>),
    EndStream {
        id: u64,
        events: u64,
        end: StreamEnd,
    },
    Expire {
        id: u64,
    },
    Unregister {
        service: String,
    },
    Migrate {
        height: u64,
        first: Option<u64>,
        last: Option<u64>,
    },
    Endpoint {
        service: String,
        endpoint: Option<Endpoint>,
    },
    Servers {
        service: String,
        servers: Servers,
    },
    RequestInjecting {
        request: Request,
        delivery: Delivery,
        wait: Option<u64>,
        inject: Vec<Inject>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Servers {
    Nobody,
    Anyone,
    Policy(ownership_contract::PolicyId),
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Assigned(PageResponse<RequestRow>))]
    #[tool_query(description = "The open requests elected to a node, by its key, a page at a time in the order they were made.", example = crate::tools::assigned)]
    Assigned { key: Vec<u8>, page: PageRequest },
    #[ask(Reply::Node(Option<NodeRow>))]
    #[reads(state::NODES)]
    #[tool_query(description = "A node's row, by its key: the services it serves and the block it began, or null.", example = crate::tools::node)]
    Node { key: Vec<u8> },
    #[ask(Reply::Request(Option<RequestRow>))]
    #[tool_query(description = "One open request, or null once it is answered or expired.", example = crate::tools::request)]
    Request { id: u64 },
    #[ask(Reply::Nodes(PageResponse<NodeRow>))]
    #[reads(state::NODES)]
    #[tool_query(description = "Every serving node, a page at a time.", example = crate::tools::nodes)]
    Nodes { page: PageRequest },
    #[ask(Reply::Service(Option<RegisteredService>))]
    #[reads(state::SERVICES)]
    #[tool_query(description = "One registered service: its owner (the party ownership records as its row's owner, which a Transfer moves; for a row ownership never recorded, the account that registered it), the nodes assigned to it and the block it was registered, or null.", example = crate::tools::service)]
    Service { name: String },
    #[ask(Reply::Services(PageResponse<RegisteredService>))]
    #[reads(state::SERVICES)]
    #[tool_query(description = "Every registered service, a page at a time.", example = crate::tools::services)]
    Services { page: PageRequest },
    #[ask(Reply::Sender(Option<AccountNumber>))]
    #[tool_query(description = "The account an open request was sent as, or null.", example = crate::tools::sender)]
    Sender { id: u64 },
    #[ask(Reply::Endpoint(Option<Endpoint>))]
    #[reads(state::ENDPOINTS)]
    #[tool_query(description = "A service's endpoint: the code id it names and the grants a serving key's egress placement needs, or null where its host forwards to the base its operator gives it.", example = crate::tools::endpoint)]
    Endpoint { service: String },
    #[ask(Reply::Coded(PageResponse<String>))]
    #[reads(state::CODED)]
    #[tool_query(description = "The services whose endpoint is the code a blob id names, a page at a time: what a node's egress placement of that code serves (it signs Serve with them).", example = crate::tools::coded)]
    Coded { code: BlobId, page: PageRequest },
    #[ask(Reply::ServingPage(PageResponse<Vec<u8>>))]
    #[reads(
        state::SERVING,
        state::SERVICES,
        state::RESERVED_NODES,
        state::ENDPOINTS
    )]
    #[tool_query(description = "The keys that may serve a service now, a page at a time: serving it, admitted by its Servers or named by its Assign list (the vote's for http, relay and crosspond), and with an egress placement on halo holding every grant its endpoint needs; box-<key> by that key alone. A page may hold fewer keys than its limit and still have next.", example = crate::tools::serving_page)]
    ServingPage { service: String, page: PageRequest },
    #[ask(Reply::Servers(Option<Servers>))]
    #[reads(
        state::SERVERS,
        state::SERVICES,
        state::RESERVED_NODES,
        state::ENDPOINTS
    )]
    #[tool_query(description = "Who may serve a service: nobody, anyone, or the keys whose identity account an ownership policy admits; null for a service still on its Assign key list (Service's nodes). A service with neither answers anyone while it has an endpoint (any key placed with it) and nobody while it has none, as http, relay and crosspond do until the vote sets them. Refused for a name not registered, but for http, relay and crosspond.", example = crate::tools::servers)]
    Servers { service: String },
    #[ask(Reply::Injects(Vec<Inject>))]
    #[reads(state::INJECTS)]
    #[tool_query(description = "The secrets an open injecting request puts in its headers, each a header and a secret's chain path; empty for a request that injects none or has closed.", example = crate::tools::injects)]
    Injects { id: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Assigned(PageResponse<RequestRow>),
    Node(Option<NodeRow>),
    Request(Option<RequestRow>),
    Nodes(PageResponse<NodeRow>),
    Service(Option<RegisteredService>),
    Services(PageResponse<RegisteredService>),
    Sender(Option<AccountNumber>),
    Endpoint(Option<Endpoint>),
    Coded(PageResponse<String>),
    ServingPage(PageResponse<Vec<u8>>),
    Servers(Option<Servers>),
    Injects(Vec<Inject>),
}

/// The egress program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Query = Query;
    type Reply = Reply;
}
