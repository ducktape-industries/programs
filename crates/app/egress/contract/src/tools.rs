//! What egress tells an agent of its ops and queries. Its `Op` meets the egress role's at each tag,
//! so a marker carries the ops' words and a working value of each; `Query` derives its own.
use ::program::tools::{Described, Tool, example};

use crate::{
    Answer, BlobId, Capability, Delivery, Endpoint, Event, Inject, Op, PageRequest, Query, Request,
    Servers, StreamEnd, http,
};

pub struct Ops;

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
    const ABOUT: &'static str = "The network's one door to the world outside the chain. Nothing on chain reaches the internet by itself: through egress a program, or an agent through harness's network_call, sends an HTTP request to any public http(s) URL or to a service a node registered, and a node serving it brings the answer back on chain. Reach for it whenever work needs something only the outside world has: a web page, a feed, a public API, a provider to call, a webhook to post; keep what comes back in files and book a later op to fetch it again. Each request is answered by a node elected among those serving it, whole or as streamed events, or expires once its wait runs out.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Register",
                "Register a service by name (lowercase letters, digits, -, _ and .), owned by your account. http, relay and crosspond are egress's own and never registered, nor is box-<key> (64 lowercase hex), which the key it names serves; a name taken is refused. An unregistered name stays reserved to its last owner; that owner or the validators' vote may register it again, retaining that owner.",
                Op::Register {
                    service: "pods".into(),
                },
            ),
            op(
                "Assign",
                "Set the keys admitted to serve a service, replacing its list and its Servers: a non-empty list admits only the keys it names, and an empty one admits nobody. A registered service's owner, or whom its policy admits; the validators' vote for http, relay and crosspond.",
                Op::Assign {
                    service: "pods".into(),
                    nodes: vec![key()],
                },
            ),
            op(
                "Servers",
                "Choose who serves a service, replacing its Assign list: nobody (where Register starts it), anyone, or the keys whose identity account the ownership policy admits, asked at each election, so an edit of the policy counts from the next request and a key it no longer admits is passed over. A retired or unknown policy is refused. The same write as Assign.",
                Op::Servers {
                    service: "pods".into(),
                    servers: Servers::Policy(150),
                },
            ),
            op(
                "Serve",
                "Signed by the serving key, as its egress placement's code signs it on load: the services it serves, replacing its list; an empty list stops it serving. A service with an endpoint is served only by a key whose egress placement on halo runs that endpoint's code with every grant it needs; a registered service is elected only to the keys its Servers or Assign admits, and box-<key> only to that key, with nothing registered or assigned.",
                Op::Serve {
                    services: vec!["pods".into()],
                },
            ),
            op(
                "Endpoint",
                "Name a service's endpoint: a code id (a blob already put, which Coded lists services by; a node runs egress's live code, so it chooses no server) and the grants a serving key's egress placement needs, with the base url a forwarding endpoint sends the service's requests under (none for http; catalog: on a registered service reads only the serving node's release offers with a whole POST to / and JSON {after?, limit?}), or endpoint null to clear it. The service's owner, or whom the service's policy admits; for http, relay and crosspond, the validators' vote. A service no one chose Servers or an Assign list for is served only by keys whose egress placement holds those grants, and by nobody while it has none.",
                Op::Endpoint {
                    service: "pods".into(),
                    endpoint: Some(Endpoint {
                        code: BlobId::Sha256([7; 32]),
                        needs: vec![Capability::Http],
                        base: Some("https://pods.example".into()),
                    }),
                },
            ),
            op(
                "Request",
                "Fetch or send anything on the web: a page, a feed, an API, a webhook. A program sends it as a call it awaits, and an agent sends it with network_call, which harness makes such a call; a person's own frame is refused. An HTTP request to the public internet (service http, a full http:// or https:// target) or to a registered service (a target path), its body parts blobs put first. The elected node answers whole, or as events egress delivers to the caller after the bytes of deliver. wait is how many blocks it waits before it expires, 64 if null.",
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
                "RequestInjecting",
                "Retired, always refused: no request takes a secret. Send Request.",
                Op::RequestInjecting {
                    request: Request::Http {
                        service: "github-api".into(),
                        head: http::Head {
                            method: http::Method::Get,
                            target: "/user".into(),
                            headers: Vec::new(),
                        },
                        body: Vec::new(),
                    },
                    delivery: Delivery::Whole,
                    wait: None,
                    inject: vec![Inject {
                        header: "authorization".into(),
                        secret: "@ducktape-industries/secrets/secret/15/github".into(),
                    }],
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
                "Take a registered service off egress by name: its owner, or whom the service's policy admits. Its Assign list goes with it. The name stays reserved to its last owner. Open requests do not block it and remain answerable by their elected node until they expire; new requests are refused.",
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
    Query::Assigned {
        key: key(),
        page: PageRequest::first(20),
    }
}

pub(crate) fn node() -> Query {
    Query::Node { key: key() }
}

pub(crate) fn serving_page() -> Query {
    Query::ServingPage {
        service: "pods".into(),
        page: page(),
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

pub(crate) fn endpoint() -> Query {
    Query::Endpoint {
        service: "pods".into(),
    }
}

pub(crate) fn coded() -> Query {
    Query::Coded {
        code: BlobId::Sha256([7; 32]),
        page: page(),
    }
}

pub(crate) fn servers() -> Query {
    Query::Servers {
        service: "pods".into(),
    }
}

pub(crate) fn injects() -> Query {
    Query::Injects { id: 1 }
}
