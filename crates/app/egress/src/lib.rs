//! The `egress` program, bound to the egress role (`abi::role::egress`): a program's call to a
//! registered service or the public internet, answered whole or as `text/event-stream` events by
//! the elected node, or expired by its own scheduled run. Its first queries are the role's.
mod program;
mod routes;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod tools;

pub use ::program::{BlobId, ProgramId};
pub use abi::role::egress::{
    Answer, CROSSPOND, Capability, DEFAULT_WAIT, Delivery, Endpoint, Event, HTTP, NodeRow, RELAY,
    RESERVED, Request, RequestRow, ServiceRow, StreamEnd, http,
};
pub use abi::role::identity::AccountNumber;
pub use program::Egress;
pub use rules::service_key;
pub use store::{PageRequest, PageResponse};

// The table of the services egress claims, for what reads its owned kinds.
pub mod tables {
    pub use crate::state::SERVICES;
}

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

// A registered service as Service and Services answer it, owned as ownership records its row.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RegisteredService {
    pub name: String,
    pub owner: ownership::Party,
    pub nodes: Vec<Vec<u8>>,
    pub registered: u64,
}

pub const PROGRAM: &str = "egress";
pub const BOX: &str = "box-";

pub fn box_service(key: &[u8]) -> String {
    format!("{BOX}{}", abi::hex(key))
}

pub fn box_key(service: &str) -> Option<Vec<u8>> {
    let hex = service.strip_prefix(BOX)?.as_bytes();
    if hex.len() != 64 {
        return None;
    }
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    hex.chunks(2)
        .map(|pair| Some(nibble(pair[0])? << 4 | nibble(pair[1])?))
        .collect()
}

pub fn names_a_key(service: &str) -> bool {
    box_key(service).is_some()
}
pub const EXPIRED: &str = "egress_expired";
pub const STREAM_CUT: &str = "egress_stream_cut";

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
    Route {
        service: String,
        route: Option<Route>,
    },
    Offer {
        capabilities: Vec<Capability>,
    },
    Endpoint {
        service: String,
        endpoint: Option<Endpoint>,
    },
    Servers {
        service: String,
        servers: Servers,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Servers {
    Nobody,
    Anyone,
    Policy(ownership::PolicyId),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Route {
    pub kind: String,
    pub class: String,
    pub segment: u32,
    pub account: AccountNumber,
    pub labels: Vec<resources::Selector>,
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
#[ask(Egress)]
pub enum Query {
    #[ask(Reply::Requests(Vec<RequestRow>))]
    #[reads(state::ASSIGNED, state::REQUESTS)]
    #[tool_query(description = "The open requests elected to a node, by its key.", example = crate::tools::assigned)]
    Assigned { key: Vec<u8> },
    #[ask(Reply::Node(Option<NodeRow>))]
    #[reads(state::NODES)]
    #[tool_query(description = "A node's row, by its key: the services it serves and the block it began, or null.", example = crate::tools::node)]
    Node { key: Vec<u8> },
    #[ask(Reply::Serving(Vec<Vec<u8>>))]
    #[reads(
        state::SERVING,
        state::SERVICES,
        state::RESERVED_NODES,
        state::ENDPOINTS,
        state::CAPABILITIES
    )]
    #[tool_query(description = "The first page of ServingPage, without its cursor: the role's shape before ServingPage.", example = crate::tools::serving)]
    Serving { service: String },
    #[ask(Reply::Request(Option<RequestRow>))]
    #[reads(state::REQUESTS)]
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
    #[reads(state::SENDERS)]
    #[tool_query(description = "The account an open request was sent as, or null.", example = crate::tools::sender)]
    Sender { id: u64 },
    #[ask(Reply::Route(Option<Route>))]
    #[reads(state::ROUTES)]
    #[tool_query(description = "A registered service's route through a resources kind, or null where it isn't routed.", example = crate::tools::route)]
    Route { service: String },
    #[ask(Reply::Placed(Option<(u64, u32)>))]
    #[reads(state::PICKED)]
    #[tool_query(description = "The resources placement (request, attempt) an open request to a routed service was picked as, or null: what its provider reads while it handles the request, to report the run's end.", example = crate::tools::placed)]
    Placed { id: u64 },
    #[ask(Reply::Endpoint(Option<Endpoint>))]
    #[reads(state::ENDPOINTS)]
    #[tool_query(description = "A registered service's endpoint: the code id of the wasm a serving host runs for it and the capabilities it needs, or null where its host forwards to the base its operator gives it.", example = crate::tools::endpoint)]
    Endpoint { service: String },
    #[ask(Reply::Capabilities(Vec<Capability>))]
    #[reads(state::CAPABILITIES)]
    #[tool_query(description = "What a key's host offers, by its key: the capabilities its last Offer named, empty for none.", example = crate::tools::capabilities)]
    Capabilities { key: Vec<u8> },
    #[ask(Reply::ServingPage(PageResponse<Vec<u8>>))]
    #[reads(
        state::SERVING,
        state::SERVICES,
        state::RESERVED_NODES,
        state::ENDPOINTS,
        state::CAPABILITIES
    )]
    #[tool_query(description = "The keys that may serve a service now, a page at a time: serving it, admitted by its Servers or named by its Assign list (the vote's for http, relay and crosspond), and offering every capability its endpoint needs; box-<key> by that key alone. A page may hold fewer keys than its limit and still have next.", example = crate::tools::serving_page)]
    ServingPage { service: String, page: PageRequest },
    #[ask(Reply::Servers(Option<Servers>))]
    #[reads(state::SERVERS, state::SERVICES, state::RESERVED_NODES)]
    #[tool_query(description = "Who may serve a service: nobody, anyone, or the keys whose identity account an ownership policy admits; null for a service still on its Assign key list (Service's nodes). http, relay and crosspond serve anyone until the vote sets them. Refused for a name not registered.", example = crate::tools::servers)]
    Servers { service: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Requests(Vec<RequestRow>),
    Node(Option<NodeRow>),
    Serving(Vec<Vec<u8>>),
    Request(Option<RequestRow>),
    Nodes(PageResponse<NodeRow>),
    Service(Option<RegisteredService>),
    Services(PageResponse<RegisteredService>),
    Sender(Option<AccountNumber>),
    Route(Option<Route>),
    Placed(Option<(u64, u32)>),
    Endpoint(Option<Endpoint>),
    Capabilities(Vec<Capability>),
    ServingPage(PageResponse<Vec<u8>>),
    Servers(Option<Servers>),
}

fn served_by(servers: &Servers) -> String {
    match servers {
        Servers::Nobody => "nobody".to_owned(),
        Servers::Anyone => "anyone".to_owned(),
        Servers::Policy(policy) => format!("policy {policy}"),
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let names = |names: &[String]| Value::List(names.iter().map(Value::text).collect());
    let (title, fields) = match op {
        Op::Register { service } => (format!("Register service {service}"), Vec::new()),
        Op::Route { service, route } => (
            format!("Route service {service}"),
            vec![field(
                "kind",
                Value::text(route.as_ref().map_or("none", |route| route.kind.as_str())),
            )],
        ),
        Op::Assign { service, nodes } => (
            format!("Assign service {service}"),
            vec![field("nodes", Value::count(nodes.len() as u64))],
        ),
        Op::Servers { service, servers } => (
            format!("Choose who serves service {service}"),
            vec![field("servers", Value::text(served_by(servers)))],
        ),
        Op::Serve { services } if services.is_empty() => ("Stop serving".to_owned(), Vec::new()),
        Op::Serve { services } => ("Serve".to_owned(), vec![field("services", names(services))]),
        Op::Offer { capabilities } => (
            "Offer".to_owned(),
            vec![field(
                "capabilities",
                Value::List(
                    capabilities
                        .iter()
                        .map(|capability| Value::text(capability.as_str()))
                        .collect(),
                ),
            )],
        ),
        Op::Endpoint {
            service,
            endpoint: None,
        } => (format!("Forward service {service}"), Vec::new()),
        Op::Endpoint {
            service,
            endpoint: Some(endpoint),
        } => (
            format!("Run service {service} as wasm"),
            vec![
                field("code", Value::Hash(endpoint.code.digest().to_vec())),
                field("needs", Value::count(endpoint.needs.len() as u64)),
            ],
        ),
        Op::Request {
            request: Request::Relay { note },
            delivery,
            wait,
        } => (
            "Request a relay".to_owned(),
            vec![
                field("note", Value::count(note.len() as u64)),
                field("delivery", Value::text(delivered(delivery))),
                field("wait", Value::count(wait.unwrap_or(DEFAULT_WAIT))),
            ],
        ),
        Op::Request {
            request: Request::Crosspond { link },
            delivery,
            wait,
        } => (
            "Request a crosspond relay".to_owned(),
            vec![
                field("network", Value::Hash(link.to_vec())),
                field("delivery", Value::text(delivered(delivery))),
                field("wait", Value::count(wait.unwrap_or(DEFAULT_WAIT))),
            ],
        ),
        Op::Request {
            request:
                Request::Http {
                    service,
                    head,
                    body,
                },
            delivery,
            wait,
        } => (
            format!("Request {service}"),
            vec![
                field("method", Value::text(head.method.as_str())),
                field("target", Value::text(&head.target)),
                field("body", Value::count(body.len() as u64)),
                field("delivery", Value::text(delivered(delivery))),
                field("wait", Value::count(wait.unwrap_or(DEFAULT_WAIT))),
            ],
        ),
        Op::Answer { id, answer } => {
            let field = match answer {
                Answer::Output(output) => field("output", Value::count(output.len() as u64)),
                Answer::Failed(reason) => field("failed", Value::text(reason)),
                Answer::Declined(reason) => field("declined", Value::text(reason)),
            };
            (format!("Answer request {id}"), vec![field])
        }
        Op::Events(events) => {
            let requests: std::collections::BTreeSet<u64> =
                events.iter().map(|event| event.id).collect();
            let named: Vec<String> = requests.iter().map(u64::to_string).collect();
            let data: usize = events.iter().map(|event| event.data.len()).sum();
            (
                format!("{} streamed events", events.len()),
                vec![
                    field("requests", Value::text(named.join(", "))),
                    field("data", Value::count(data as u64)),
                ],
            )
        }
        Op::EndStream { id, events, end } => {
            let end = match end {
                StreamEnd::Complete { status, .. } => {
                    field("status", Value::count(u64::from(*status)))
                }
                StreamEnd::Cut { reason } => field("cut", Value::text(reason)),
            };
            (
                format!("End request {id}'s stream"),
                vec![field("events", Value::count(*events)), end],
            )
        }
        Op::Expire { id } => (format!("Expire request {id}"), Vec::new()),
        Op::Unregister { service } => (format!("Unregister service {service}"), Vec::new()),
        Op::Migrate {
            height,
            first,
            last,
        } => {
            let bound = |bound: &Option<u64>, open: &str| {
                bound.map_or_else(|| Value::text(open), Value::count)
            };
            (
                "Migrate".to_owned(),
                vec![
                    field("height", Value::count(*height)),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
    };
    describe::Description { title, fields }
}

fn delivered(delivery: &Delivery) -> &'static str {
    match delivery {
        Delivery::Whole => "whole",
        Delivery::Events { .. } => "events",
        Delivery::Batches { .. } => "event batches",
    }
}

describe::export!(Op, describe);

#[test]
fn the_roles_queries_lead_and_encode_as_the_role_asks() {
    use abi::role::egress as role;
    let key = vec![7];
    let pairs = [
        (
            abi::encode(&Query::Assigned { key: key.clone() }),
            abi::encode(&role::Query::Assigned { key: key.clone() }),
        ),
        (
            abi::encode(&Query::Node { key: key.clone() }),
            abi::encode(&role::Query::Node { key: key.clone() }),
        ),
        (
            abi::encode(&Query::Serving {
                service: "s".into(),
            }),
            abi::encode(&role::Query::Serving {
                service: "s".into(),
            }),
        ),
        (
            abi::encode(&Reply::Serving(Vec::new())),
            abi::encode(&role::Reply::Serving(Vec::new())),
        ),
        (
            abi::encode(&Query::ServingPage {
                service: "s".into(),
                page: PageRequest::first(2),
            }),
            abi::encode(&role::Query::ServingPage {
                service: "s".into(),
                after: None,
                limit: Some(2),
            }),
        ),
        (
            abi::encode(&Reply::ServingPage(PageResponse {
                height: 3,
                items: vec![key.clone()],
                next: Some(vec![4]),
            })),
            abi::encode(&role::Reply::ServingPage {
                height: 3,
                keys: vec![key.clone()],
                next: Some(vec![4]),
            }),
        ),
        (
            abi::encode(&Reply::Requests(Vec::new())),
            abi::encode(&role::Reply::Requests(Vec::new())),
        ),
        (
            abi::encode(&Reply::Node(None)),
            abi::encode(&role::Reply::Node(None)),
        ),
        (
            abi::encode(&Query::Endpoint {
                service: "s".into(),
            }),
            abi::encode(&role::Query::Endpoint {
                service: "s".into(),
            }),
        ),
        (
            abi::encode(&Query::Capabilities { key: vec![7] }),
            abi::encode(&role::Query::Capabilities { key: vec![7] }),
        ),
        (
            abi::encode(&Reply::Endpoint(None)),
            abi::encode(&role::Reply::Endpoint(None)),
        ),
        (
            abi::encode(&Reply::Capabilities(vec![Capability::Files])),
            abi::encode(&role::Reply::Capabilities(vec![Capability::Files])),
        ),
    ];
    for (ours, roles) in pairs {
        assert_eq!(ours, roles);
    }
}

#[test]
fn op_variants_follow_the_roles_order() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Register",
            "Assign",
            "Serve",
            "Request",
            "Answer",
            "Events",
            "EndStream",
            "Expire",
            "Unregister",
            "Migrate",
            "Route",
            "Offer",
            "Endpoint",
            "Servers"
        ]
    );
}

#[test]
fn every_op_of_the_egress_role_meets_egresss_own_at_one_tag() {
    use abi::role::egress as role;
    let in_the_role = |op: &role::Op| match op {
        role::Op::Register { .. }
        | role::Op::Assign { .. }
        | role::Op::Serve { .. }
        | role::Op::Request { .. }
        | role::Op::Answer { .. }
        | role::Op::Events(_)
        | role::Op::EndStream { .. }
        | role::Op::Expire { .. }
        | role::Op::Unregister { .. }
        | role::Op::Offer { .. } => {}
    };
    let request = Request::Relay {
        note: b"ping".to_vec(),
    };
    let end = StreamEnd::Cut {
        reason: "gone".into(),
    };
    let event = Event {
        id: 1,
        seq: 0,
        data: b"data".to_vec(),
    };
    let ops = [
        (
            role::Op::Register {
                service: "s".into(),
            },
            Op::Register {
                service: "s".into(),
            },
        ),
        (
            role::Op::Assign {
                service: "s".into(),
                nodes: vec![vec![7]],
            },
            Op::Assign {
                service: "s".into(),
                nodes: vec![vec![7]],
            },
        ),
        (
            role::Op::Serve {
                services: vec!["s".into()],
            },
            Op::Serve {
                services: vec!["s".into()],
            },
        ),
        (
            role::Op::Request {
                request: request.clone(),
                delivery: Delivery::Whole,
                wait: Some(3),
            },
            Op::Request {
                request,
                delivery: Delivery::Whole,
                wait: Some(3),
            },
        ),
        (
            role::Op::Answer {
                id: 1,
                answer: Answer::Output(b"pong".to_vec()),
            },
            Op::Answer {
                id: 1,
                answer: Answer::Output(b"pong".to_vec()),
            },
        ),
        (
            role::Op::Events(vec![event.clone()]),
            Op::Events(vec![event]),
        ),
        (
            role::Op::EndStream {
                id: 1,
                events: 2,
                end: end.clone(),
            },
            Op::EndStream {
                id: 1,
                events: 2,
                end,
            },
        ),
        (role::Op::Expire { id: 1 }, Op::Expire { id: 1 }),
        (
            role::Op::Unregister {
                service: "s".into(),
            },
            Op::Unregister {
                service: "s".into(),
            },
        ),
        (
            role::Op::Offer {
                capabilities: vec![Capability::Http],
            },
            Op::Offer {
                capabilities: vec![Capability::Http],
            },
        ),
    ];
    for (sent, own) in ops {
        in_the_role(&sent);
        assert_eq!(abi::decode::<Op>(&abi::encode(&sent)).unwrap(), own);
        assert_eq!(abi::decode::<role::Op>(&abi::encode(&own)).unwrap(), sent);
    }
}
