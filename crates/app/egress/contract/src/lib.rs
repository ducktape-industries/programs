//! The egress program's interface: requests to services outside the chain, their answers and
//! streams, who may answer them, and the queries it answers. HTTP's own wire is abi's.
pub mod state;
pub mod tools;

pub use ::program::{BlobId, ProgramId};
use abi::NetworkId;
use abi::kernel::scheduler::EntryId;
pub use abi::role::halo::{Capability, http};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use identity_contract::AccountNumber;
pub use store::{PageRequest, PageResponse};

pub const OWNED: [&str; 1] = [<state::Service as store::Kind>::KIND];

pub const CATALOG_BASE: &str = "catalog:";
pub const HTTP: &str = "http";
pub const WEB_OFF: &str = "the public web is off on this network, so service http reaches nothing: the validators' vote turns it on with egress Servers for service http, servers anyone; a node then answers it where halo grants its egress placement http";
pub const WEB_TAKES_NO_ENDPOINT: &str = "service http takes no endpoint, since its requests name their own url: egress Servers for service http turns the web on (anyone) or off (nobody)";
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

/// The shape the retired `RequestInjecting` and `Injects` keep: no request takes a secret.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Inject {
    pub header: String,
    pub secret: String,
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
    Events {
        deliver: Vec<u8>,
    },
    Batches {
        deliver: Vec<u8>,
    },
    /// Answered whole, under a name its requester withdraws it by.
    Named {
        name: Vec<u8>,
    },
}

impl Delivery {
    pub fn whole(&self) -> bool {
        matches!(self, Delivery::Whole | Delivery::Named { .. })
    }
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
pub struct Endpoint {
    pub code: BlobId,
    pub needs: Vec<Capability>,
    pub base: Option<String>,
}

pub const PROGRAM: &str = "ducktape-industries/egress";

// A registered service as Service and Services answer it, owned as ownership records its row.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RegisteredService {
    pub name: String,
    pub owner: ownership_contract::Party,
    pub nodes: Vec<Vec<u8>>,
    pub registered: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Register {
        service: String,
    },
    Assign {
        service: String,
        nodes: Vec<Vec<u8>>,
    },
    Request {
        request: Request,
        delivery: Delivery,
        wait: Option<u64>,
    } = 3,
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
    Rejoin {
        delivery: Delivery,
    },
    Withdraw {
        delivery: Delivery,
    },
    Lost {
        node: Vec<u8>,
        limit: u64,
    },
    Hear,
    CarryOn,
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
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Assigned(PageResponse<RequestRow>))]
    #[tool_query(description = "The open requests elected to a node, by its key, a page at a time in the order they were made.", example = crate::tools::assigned)]
    Assigned { key: Vec<u8>, page: PageRequest },
    #[ask(Reply::Request(Option<RequestRow>))]
    #[tool_query(description = "One open request, or null once it is over. expiry names the scheduled run that would end it, or the largest number when its caller named no wait.", example = crate::tools::request)]
    Request { id: u64 } = 2,
    #[ask(Reply::Service(Option<RegisteredService>))]
    #[tool_query(description = "One registered service: its owner (the party ownership records as its row's owner, which a Transfer moves; for a row ownership never recorded, the account that registered it), the nodes assigned to it and the block it was registered, or null.", example = crate::tools::service)]
    Service { name: String } = 4,
    #[ask(Reply::Services(PageResponse<RegisteredService>))]
    #[tool_query(description = "Every registered service, a page at a time.", example = crate::tools::services)]
    Services { page: PageRequest },
    #[ask(Reply::Sender(Option<AccountNumber>))]
    #[tool_query(description = "The account an open request was sent as, or null.", example = crate::tools::sender)]
    Sender { id: u64 },
    #[ask(Reply::Endpoint(Option<Endpoint>))]
    #[tool_query(description = "A service's endpoint: the code id it names, the grants a node's egress placement needs to answer it and the base its requests go under, or null for none, which no node answers. http has none: its requests name their own url.", example = crate::tools::endpoint)]
    Endpoint { service: String },
    #[ask(Reply::Coded(PageResponse<String>))]
    #[tool_query(description = "The services whose endpoint is the code a blob id names, a page at a time.", example = crate::tools::coded)]
    Coded { code: BlobId, page: PageRequest },
    #[ask(Reply::ServingPage(PageResponse<Vec<u8>>))]
    #[tool_query(description = "The nodes that may answer a service now, by key, a page at a time: each runs egress on halo with every grant the service's endpoint needs (for http, the http grant), and is admitted by its Servers or named by its Assign list (the vote's for http, relay and crosspond), and its halo terms take at least one account. A node whose terms name the accounts that may call it answers those alone (halo Terms). Read from halo as it is asked, so it is always where egress runs now. A page may hold fewer keys than its limit and still have next.", example = crate::tools::serving_page)]
    ServingPage { service: String, page: PageRequest },
    #[ask(Reply::Servers(Option<Servers>))]
    #[tool_query(description = "Who may serve a service: nobody, anyone, or the keys whose identity account an ownership policy admits; null for a service still on its Assign key list (Service's nodes), whose nodes may all have left egress: ServingPage names those that answer now. A service with neither answers anyone while it has an endpoint (any node that runs egress with the grants it needs) and nobody while it has none, as relay and crosspond do until the vote sets them. http takes no endpoint, so with neither it is nobody; a new network starts it at anyone. Refused for a name not registered, but for http, relay and crosspond.", example = crate::tools::servers)]
    Servers { service: String },
    #[ask(Reply::Injects(Vec<Inject>))]
    #[tool_query(description = "Retired: always empty, since no request takes a secret.", example = crate::tools::injects)]
    Injects { id: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Assigned(PageResponse<RequestRow>),
    Request(Option<RequestRow>) = 2,
    Service(Option<RegisteredService>) = 4,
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
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::EGRESS);
    const RETURNS: &'static [::program::schema::Return] =
        <tools::Ops as ::program::tools::Described>::RETURNS;
}

#[test]
fn op_variants_follow_the_roles_order() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Register",
            "Assign",
            "-",
            "Request",
            "Answer",
            "Events",
            "EndStream",
            "Expire",
            "Unregister",
            "Migrate",
            "Endpoint",
            "Servers",
            "RequestInjecting",
            "Rejoin",
            "Withdraw",
            "Lost",
            "Hear",
            "CarryOn"
        ]
    );
}

#[test]
fn a_retired_ops_or_querys_tag_is_refused() {
    let serve = (2u8, vec!["pods".to_owned()]);
    assert!(abi::decode::<Op>(&abi::encode(&serve)).is_err());
    let node = (1u8, vec![7u8; 32]);
    let nodes = (3u8, PageRequest::first(1));
    assert!(abi::decode::<Query>(&abi::encode(&node)).is_err());
    assert!(abi::decode::<Query>(&abi::encode(&nodes)).is_err());
}
