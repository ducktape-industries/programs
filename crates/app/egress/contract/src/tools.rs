//! What egress tells an agent of its ops and queries. Its `Op` meets the egress role's at each tag,
//! so a marker carries the ops' words and a working value of each; `Query` derives its own.
use ::program::schema::{HttpResponse, Return, returns};
use ::program::tools::{Described, Tool, example};

use crate::{
    Answer, BlobId, Capability, Delivery, Endpoint, Event, Inject, Op, PageRequest, Query, Request,
    Servers, StreamEnd, http,
};

pub const ENDS: &str = "\
    Register at_once\nAssign at_once\nServers at_once\nEndpoint at_once\n\
    Request at_once\nRequestInjecting at_once\nAnswer at_once\nEvents at_once\n\
    EndStream at_once\nExpire at_once\nRejoin at_once\nWithdraw at_once\nLost at_once\n\
    Hear at_once\nCarryOn at_once\nUnregister at_once\nMigrate at_once\n";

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
    const RETURNS: &'static [Return] =
        &[returns::<HttpResponse>("Request"), returns::<bool>("Lost")];
    const ABOUT: &'static str = "The network's one door to the world outside the chain. Nothing on chain reaches the internet by itself: through egress a program, or an agent through harness's network_call, sends an HTTP request to any public http(s) URL or to a registered service, and a node running egress brings the answer back on chain. An outside system gets a name every agent calls it by, in place of its address, with three ops: Register the name, Endpoint with its address, Servers with who answers it. A new network starts with the public web on; the validators' vote turns it off and on again (the op Servers for service http: nobody, or anyone), and a network from before that has it on only where its vote chose nodes that run egress. ServingPage { service: http } names the nodes that answer it now, none while it is off, and a request refused for that says which op turns it on. Reach for it whenever work needs something only the outside world has: a web page, a feed, a public API, a provider to call, a webhook to post; keep what comes back in files and book a later op to fetch it again. Each request is answered by a node elected among those that run egress with what the service needs, whole or as streamed events, for as long as that takes: it ends early only when its caller withdraws it, its node leaves egress, or a wait its caller named runs out.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Register",
                "Reserve a name for an outside system, owned by your account: the first of three ops, for by itself the name answers nothing. Endpoint gives it its address and Servers says who answers it, and only then does a request to it work. The name takes lowercase letters, digits, -, _ and . alone. http, relay and crosspond are egress's own and never registered; a name taken is refused. An unregistered name stays reserved to its last owner; that owner or the validators' vote may register it again, retaining that owner.",
                Op::Register {
                    service: "pods".into(),
                },
            ),
            op(
                "Assign",
                "Set the nodes, by key, that may answer a service, replacing its list and its Servers: a non-empty list admits only the nodes it names, each while it runs egress, and an empty one admits nobody. A slot its owner placed or reserved (halo Terms, label node=<key>) answers only a service whose list names its node, for the accounts its terms name. A registered service's owner, or whom its policy admits; the validators' vote for http, relay and crosspond.",
                Op::Assign {
                    service: "pods".into(),
                    nodes: vec![key()],
                },
            ),
            op(
                "Servers",
                "Choose who answers a service, replacing its Assign list: nobody (where Register starts it), any node that runs egress, or the nodes whose key's identity account the ownership policy admits, asked at each election, so an edit of the policy counts from the next request and a key it no longer admits is passed over. A retired or unknown policy is refused. For http it is the public web's switch: nobody turns it off, anyone turns it on through every node whose egress placement holds the http grant and whose halo terms take the account that asks, whoever owns the node, and the validators' vote alone writes it, so ask each validator through approvals with target vote, its role egress and its op this op's bytes. Turning it off stops http alone: a service an account registered still reaches the address it names, and anyone may register one (Services lists them; the guide's \"## The public web\" says what stops those). The same write as Assign.",
                Op::Servers {
                    service: "pods".into(),
                    servers: Servers::Policy(150),
                },
            ),
            op(
                "Endpoint",
                "Give a registered service its address: base is the url its requests go under, so a caller names the service and a path and never the address. No code of your own is needed: code is the code id programs Program answers for egress itself (Coded lists services by it; a node runs egress's live code whatever it names), and needs is the grants a node's egress placement must hold to answer it, http for a url. Endpoint null clears it; base catalog: reads only the serving node's release offers with a whole POST to / and JSON {after?, limit?}. The service's owner, or whom the service's policy admits; for relay and crosspond, the validators' vote. It is what a node answers a service by: one without an endpoint is answered by no node. http takes none and refuses this op: its requests name their own url, a node answers them with the http grant, and Servers is its switch. It chooses nobody to answer: a service Register made is answered by no node until Servers or Assign says who, so send Servers with it.",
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
                "Fetch or send anything on the web: a page, a feed, an API, a webhook. A program sends it as a call it awaits, and an agent sends it with network_call, which harness makes such a call; a person's own frame is refused. An HTTP request to the public internet (service http, a full http:// or https:// target; refused, saying how the validators' vote turns it on, while the network has the web off) or to a registered service (a target path), its body parts blobs put first. Refused unauthorized, saying what to change, where every node that could answer keeps to accounts or labels its halo terms name. The elected node answers whole, or as events egress delivers to the caller after the bytes of deliver. It stays open until its node answers, its caller withdraws it or its node loses egress's placement; wait names a number of blocks after which it ends instead (null: none).",
                Op::Request {
                    request: Request::Http {
                        service: "http".into(),
                        head: http::Head {
                            method: http::Method::Get,
                            target: "https://example.com/".into(),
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
                "Signed by the node a request was elected to, in a block after the one that made it: the request's whole answer, its output or why it failed.",
                Op::Answer {
                    id: 1,
                    answer: Answer::Output(b"{}".to_vec()),
                },
            ),
            op(
                "Events",
                "Signed by the node a streamed request was elected to: its events, each with its seq; egress delivers them to the caller in seq order, and each block that carries one moves the expiry of a request that named a wait on by it.",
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
                "egress's own scheduled run alone: a request whose caller named a wait and that is unanswered when it runs out ends, refused to its caller.",
                Op::Expire { id: 1 },
            ),
            op(
                "Rejoin",
                "The program that made a streamed or Named request waits on it again from this run, naming it by the delivery it asked for: the request answers this op as it would have answered Request, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open request, or more than one, is delivered so; one asked with Whole is named by nothing.",
                Op::Rejoin {
                    delivery: Delivery::Events { deliver: vec![7] },
                },
            ),
            op(
                "Withdraw",
                "The program that made a request ends it, whether or not its node still answers, naming it by the delivery it asked for: the run that waits on it is answered queue_withdrawn, and what its node sends later is refused. A program that may want to end a request it is answered whole asks it with Named. Refused when no open request, or more than one, is delivered so; one asked with Whole is named by nothing.",
                Op::Withdraw {
                    delivery: Delivery::Events { deliver: vec![7] },
                },
            ),
            op(
                "Lost",
                "halo has the scheduler run it on egress when a node stops running it or takes less of its work (egress named it with Hear), and anyone may send it, once a node holds egress's placement no more: its open requests end refused queue_node_lost, at most limit of them a call. Answers whether more are left, which a scheduled run books itself again for in the next block; a node that still holds the placement loses nothing.",
                Op::Lost {
                    node: key(),
                    limit: 100,
                },
            ),
            op(
                "Hear",
                "Anyone: egress names Lost to halo as the op it hears each node that stops running it by. egress's placed code sends it when it loads and halo names no such op for egress yet.",
                Op::Hear,
            ),
            op(
                "CarryOn",
                "The next page of what egress's rows from earlier builds need. An upgrade starts it and egress books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone.",
                Op::CarryOn,
            ),
            op(
                "Unregister",
                "Take a registered service off egress by name: its owner, or whom the service's policy admits. Its Assign list goes with it. The name stays reserved to its last owner. Open requests do not block it and remain answerable by their elected node; new requests are refused.",
                Op::Unregister {
                    service: "pods".into(),
                },
            ),
            op(
                "Migrate",
                "Refused: egress follows each program rename as the programs role lands it. An open request's requester is read as the id it runs under now, so its events and stream reach the program under its new id and there is nothing to migrate.",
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

pub(crate) fn serving_page() -> Query {
    Query::ServingPage {
        service: "pods".into(),
        page: page(),
    }
}

pub(crate) fn request() -> Query {
    Query::Request { id: 1 }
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
