//! What egress tells an agent of its ops and queries. Its `Op` meets the egress role's at each tag,
//! so a marker carries the ops' words and a working value of each; `Query` derives its own.
use ::program::tools::{Described, Tool, example};

use crate::{Answer, Delivery, Event, Op, PageRequest, Query, Request, Route, StreamEnd, http};

pub(crate) struct Ops;

fn key() -> Vec<u8> {
    vec![7; 32]
}

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

fn op(variant: &'static str, description: &'static str, value: Op) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: "",
        deprecated: None,
    }
}

impl Described for Ops {
    const ABOUT: &'static str = "Calls from programs to the world outside the chain: the public internet (service http) or a service registered here, each answered by a node elected among those serving it, whole or as streamed events, or expired once its wait runs out.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Route",
                "Route a registered service through a resources kind, or stop routing it with route null. A request to it naming no run (nothing at route.segment of its path) is placed by resources Pick in the same frame and goes to the picked offer's egress service; one naming `<label>-<tag>-<seq>` there goes to the offer of that tag. It picks as route.account, a program account whose script calls egress, only an offer whose labels meet every selector of route.labels. A picked request answered with no 2xx, or failed, ends its placement; one that expires is reported missed. The service's owner.",
                Op::Route {
                    service: "pods".into(),
                    route: Some(Route {
                        kind: "compute".into(),
                        class: "run".into(),
                        segment: 2,
                        account: 70,
                        labels: vec![resources::Selector::Has("builds".into())],
                    }),
                },
            ),
            op(
                "Register",
                "Register a service by name (lowercase letters, digits, -, _ and .), owned by your account. http and relay are egress's own and never registered, nor is box-<key> (64 lowercase hex), which the key it names serves; a name taken is refused. An unregistered name stays reserved to its last owner; that owner or the validators' vote may register it again, retaining that owner.",
                Op::Register {
                    service: "pods".into(),
                },
            ),
            op(
                "Assign",
                "Set the keys that may serve a registered service, replacing its list: a registered service is served only by the keys it names, member nodes or not. Its owner, or whom the service's policy admits.",
                Op::Assign {
                    service: "pods".into(),
                    nodes: vec![key()],
                },
            ),
            op(
                "Serve",
                "Signed by the serving key: the services it serves, replacing its list; an empty list stops it serving. http, relay and crosspond are served by member nodes only, a registered service by the keys its Assign names, and box-<key> by that key alone, with nothing registered or assigned.",
                Op::Serve {
                    services: vec!["pods".into()],
                },
            ),
            op(
                "Request",
                "From a program, as a call it awaits (network_call sends it so): an HTTP request to the public internet (service http, a full http:// or https:// target) or to a registered service (a target path), its body parts blobs put first. The elected node answers whole, or as events egress delivers to the caller after the bytes of deliver. wait is how many blocks it waits before it expires, 64 if null.",
                Op::Request {
                    request: Request::Http {
                        service: "pods".into(),
                        head: http::Head {
                            method: http::Method::Get,
                            target: "/v1/pods".into(),
                            headers: Vec::new(),
                        },
                        body: Vec::new(),
                    },
                    delivery: Delivery::Whole,
                    wait: None,
                },
            ),
            op(
                "Answer",
                "Signed by the node a request was elected to, in a block after the one that made it: the request's whole answer, its output or why it failed, or that it declined: it does not serve the request's service and sent nothing, so egress hands the request to the next node serving it.",
                Op::Answer {
                    id: 1,
                    answer: Answer::Output(b"{}".to_vec()),
                },
            ),
            op(
                "Events",
                "Signed by the node a streamed request was elected to: its events, each with its seq; egress delivers them to the caller in seq order, and each block that carries one moves the request's expiry on by its wait.",
                Op::Events(vec![Event {
                    id: 1,
                    seq: 0,
                    data: b"data: hello".to_vec(),
                }]),
            ),
            op(
                "EndStream",
                "Signed by the node a streamed request was elected to: the stream ends after events events, complete with its HTTP status and headers, or cut with a reason.",
                Op::EndStream {
                    id: 1,
                    events: 1,
                    end: StreamEnd::Complete {
                        status: 200,
                        headers: Vec::new(),
                    },
                },
            ),
            op(
                "Expire",
                "egress's own scheduled run alone: a request unanswered when its wait runs out ends, refused to its caller.",
                Op::Expire { id: 1 },
            ),
            op(
                "Unregister",
                "Take a registered service off egress by name: its owner, or whom the service's policy admits. Refused while nodes are assigned: assign it no nodes first. The name stays reserved to its last owner. Open requests do not block it and remain answerable by their elected node until they expire; new requests are refused.",
                Op::Unregister {
                    service: "pods".into(),
                },
            ),
            op(
                "Migrate",
                "Rewrite the program ids egress stores by the programs role's Renames at height: each open request's requester, so its events and stream reach the program under its new id, over the requests first..=last (by id; null: from the first, or to the last). Anyone: it reads the renames from the programs role, never from its sender, so running it again changes nothing.",
                Op::Migrate {
                    height: 300_000,
                    first: None,
                    last: None,
                },
            ),
        ]
    }
}

pub(crate) fn assigned() -> Query {
    Query::Assigned { key: key() }
}

pub(crate) fn node() -> Query {
    Query::Node { key: key() }
}

pub(crate) fn serving() -> Query {
    Query::Serving {
        service: "pods".into(),
    }
}

pub(crate) fn request() -> Query {
    Query::Request { id: 1 }
}

pub(crate) fn nodes() -> Query {
    Query::Nodes { page: page() }
}

pub(crate) fn service() -> Query {
    Query::Service {
        name: "pods".into(),
    }
}

pub(crate) fn services() -> Query {
    Query::Services { page: page() }
}

pub(crate) fn sender() -> Query {
    Query::Sender { id: 1 }
}

pub(crate) fn route() -> Query {
    Query::Route {
        service: "pods".into(),
    }
}

pub(crate) fn placed() -> Query {
    Query::Placed { id: 7 }
}
