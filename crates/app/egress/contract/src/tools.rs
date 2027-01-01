//! What egress tells an agent of its ops and queries. Its `Op` meets the egress role's at each tag,
//! so a marker carries the ops' words and a working value of each; `Query` derives its own.
use ::program::schema::{HttpResponse, Return, returns};
use ::program::tools::{Described, Tool, example};

use crate::{
    Answer, BlobId, Capability, Delivery, Endpoint, Event, Op, PageRequest, Query, Request,
    Servers, StreamEnd, http,
};

pub const ENDS: &str = "\
    Register at_once\nAssign at_once\nServers at_once\nEndpoint at_once\n\
    Request at_once\nAnswer at_once\nEvents at_once\n\
    EndStream at_once\nExpire at_once\nRejoin at_once\nWithdraw at_once\nLost at_once\n\
    Hear at_once\nCarryOn at_once\nUnregister at_once\n";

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
    const ABOUT: &'static str = "Fetch a page, ask an API, send a webhook or connect something from outside, such as a shop's till, a camera or a service somebody signs in to. For a connection, open ## Connect something from outside before answering: what to ask, what works today and who can see what comes in. Request, sent with network_call, asks any public address (service http) or a named one (Services lists them). Everyone on the network can read the request, headers and answer for good. Never send a key or password here. Reach a device inside a building or a service that needs a login by a command on a computer there (workspace). For changes on a public page use feeds where the network has it. The guide also has ## Fetch something from the web, ## Look again every morning and ## Give an outside system a name.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Register",
                "Reserve a name for an outside system, owned by your account: the first of three ops. Endpoint then gives it its address and Servers says who answers it, and until both stand a request to it is refused. The name takes lowercase letters, digits, -, _ and . alone. Refused for one that is taken, for http, relay and crosspond, which are egress's own, and for one somebody unregistered: that stays its last owner's, who alone, or the validators' vote, registers it again for them.",
                Op::Register {
                    service: "stock".into(),
                },
            ),
            op(
                "Assign",
                "Keep a service to the computers you name, by key, whole: each answers while it runs egress, and an empty list means nobody. For an outside system that lets in only those computers' addresses, and the only way to one whose owner placed egress there for some accounts, since its slot takes a request only where a list names it. The service's owner, or whom its policy admits; the validators' vote for http, relay and crosspond. It takes the place of what Servers said.",
                Op::Assign {
                    service: "stock".into(),
                    nodes: vec![key()],
                },
            ),
            op(
                "Servers",
                "Say who answers a service: anyone, any computer that runs egress; nobody, as Register leaves it; or policy, the computers whose key's account an ownership policy admits, asked at each request, so an edit of the policy counts from the next. The service's owner, or whom its policy admits. For http it is the public web's switch, which the validators' vote alone turns, nobody off and anyone on: ask each validator through approvals with target vote and role egress. Turning it off stops http alone; the guide's ## Turn the web off and on says what else reaches outside. A retired or unknown policy is refused. It takes the place of an Assign list.",
                Op::Servers {
                    service: "stock".into(),
                    servers: Servers::Anyone,
                },
            ),
            op(
                "Endpoint",
                "Give a registered service its address: base is the url its requests go under, on the public internet and with no query, so a caller names the service and a path and never the address. code is the code programs Program answers for egress itself, and needs the grants a computer must lend to answer it, http for a url. It says nothing about who answers: send Servers with it. The service's owner, or whom its policy admits; for relay and crosspond, the validators' vote; refused for http, whose requests name their own url. null clears it, and no computer answers the service until it has one again. Two bases are no url: catalog: reads the serving computer's shelf of releases with a whole POST to / and JSON {after?, limit?}; health: reads what the serving node says of the chain, its /v1/health, with a whole GET to / or /?since=<block>, also where the network answers its own accounts and computers alone.",
                Op::Endpoint {
                    service: "stock".into(),
                    endpoint: Some(Endpoint {
                        code: BlobId::Sha256([7; 32]),
                        needs: vec![Capability::Http],
                        base: Some("https://stock.example.org/api".into()),
                    }),
                },
            ),
            op(
                "Request",
                "Fetch or send something outside: send it with network_call, and the answer comes back to you as status, headers and body. service http takes a full http:// or https:// target on the public internet; a registered service takes a path, added to its base. method is get, post, put, patch or delete, headers are [name, value] pairs with the name in lowercase, and body names blobs in order, empty for none: what you write, put first with kind part, or the blobs a file of files stands in already, as files' spans answers them. Everybody on the network can read all of it, so no secret goes in. A redirect is not followed: it comes back as the answer, its location among the headers. delivery whole waits for the whole answer, which may be as large as one block carries; named, events and batches are for a program that hears a stream or ends its own request. wait is a number of blocks after which it ends unanswered, null for never. Refused, saying who changes what, while the web is off, where no computer that runs egress takes your account, and for an address on the computer's own network. For a program it is a call it awaits; a person's own frame is refused.",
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
                "Answer",
                "The node a request was given to alone, by its key, in a block after the one that made it: the request's whole answer, its output or why it failed.",
                Op::Answer {
                    id: 1,
                    answer: Answer::Output(b"{}".to_vec()),
                },
            ),
            op(
                "Events",
                "The node a streamed request was given to alone, by its key: its events, each with its seq; egress delivers them to the caller in seq order, and each block that carries one moves the expiry of a request that named a wait on by it.",
                Op::Events(vec![Event {
                    id: 1,
                    seq: 0,
                    data: b"data: hello".to_vec(),
                }]),
            ),
            op(
                "EndStream",
                "The node a streamed request was given to alone, by its key: the stream ends after events events, complete with its HTTP status and headers, or cut with a reason.",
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
                "Sent by itself: egress's own scheduled run alone. A request whose caller named a wait and that is unanswered when it runs out ends, refused to its caller.",
                Op::Expire { id: 1 },
            ),
            op(
                "Rejoin",
                "For the program that made a streamed or Named request alone: wait on it again from this run, naming it by the delivery it asked for. The request answers this op as it would have answered Request, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open request, or more than one, is delivered so; one asked with Whole is named by nothing.",
                Op::Rejoin {
                    delivery: Delivery::Events { deliver: vec![7] },
                },
            ),
            op(
                "Withdraw",
                "For the program that made a request alone, which names it by the delivery it asked for: end it, whether or not its computer still answers. The run that waits on it is answered queue_withdrawn, and what its node sends later is refused. An agent ends one of its own with harness's LetGo. A program that may want to end a request it is answered whole asks it with Named. Refused when no open request, or more than one, is delivered so; one asked with Whole is named by nothing.",
                Op::Withdraw {
                    delivery: Delivery::Events { deliver: vec![7] },
                },
            ),
            op(
                "Lost",
                "Sent by itself: once a node stopped running egress or took less of its work, egress goes through what it had been handed, a page a block. Any account, or a node an account claimed, may send it once a node holds egress's placement no more: its open requests end refused queue_node_lost, at most limit of them a call. Answers whether more are left, which a scheduled run books itself again for in the next block; a node that still holds the placement loses nothing.",
                Op::Lost {
                    node: key(),
                    limit: 100,
                },
            ),
            Tool {
                deprecated: Some(
                    "send nothing: halo tells egress by itself of a computer that runs it no more or takes less of its work",
                ),
                example: None,
                ..op(
                    "Hear",
                    "Does nothing. Code of egress on a computer from before halo told it of its computers sent this as it loaded.",
                    Op::Hear,
                )
            },
            op(
                "CarryOn",
                "The next page of what egress's rows from earlier builds need. An upgrade starts it and egress books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account, or a node an account claimed.",
                Op::CarryOn,
            ),
            op(
                "Unregister",
                "Take a registered service away by name: its owner, or whom its policy admits. New requests to it are refused, open ones are still answered, and the name stays its last owner's to register again. Refused while a group or the vote owns it: Transfer it to an account in ownership first.",
                Op::Unregister {
                    service: "stock".into(),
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
        service: "stock".into(),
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
        service: "stock".into(),
    }
}

pub(crate) fn servers() -> Query {
    Query::Servers {
        service: "stock".into(),
    }
}
