//! A working value of each connect op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use awaits_role::{AwaitedCall, CallBrought, CallCame, WorkEnd};

use crate::{Agent, Asking, Client, Issuing, Op, PageRequest, Query};

const REDIRECT: &str = "https://claude.ai/api/mcp/auth_callback";
const RESOURCE: &str = "https://pond.example.org/v1/lane/ducktape-industries/connect/mcp/http/mcp";
const CHALLENGE: &str = "DcCmVyM9vkjrwLt2pmcVWdlPtRh-zqDTyVJ8CIy_kBA";
const VERIFIER: &str = "dBjftJeZ4CVP-mJ0kVZ3E1HBSSCl6QRNz6PLzmIb8qE";
const CLIENT: &str =
    "dcr.BgAAAENsYXVkZQEAAAAnAAAAaHR0cHM6Ly9jbGF1ZGUuYWkvYXBpL21jcC9hdXRoX2NhbGxiYWNr";
const USER: u64 = 18;
const AGENT: u64 = 240;
const CALL: u64 = 81;

fn hash(byte: u8) -> Vec<u8> {
    vec![byte; 32]
}

pub fn request() -> Op {
    Op::Request(Asking {
        client: Client::Registered { id: CLIENT.into() },
        redirect_uri: REDIRECT.into(),
        user: USER,
        agent: Agent::New {
            name: "Duet".into(),
            bio: Some("Ada's assistant from Claude".into()),
        },
        challenge: CHALLENGE.into(),
        code: hash(1),
        confirm: "428913".into(),
        resource: RESOURCE.into(),
    })
}

pub fn approve() -> Op {
    Op::Approve { id: 1 }
}

pub fn decline() -> Op {
    Op::Decline { id: 1 }
}

pub fn issue() -> Op {
    Op::Issue(Issuing {
        request: 1,
        code: hash(1),
        client: CLIENT.into(),
        redirect_uri: REDIRECT.into(),
        verifier: VERIFIER.into(),
        access: hash(2),
        refresh: hash(3),
    })
}

pub fn refresh() -> Op {
    Op::Refresh {
        refresh: hash(3),
        client: CLIENT.into(),
        access: hash(4),
        new_refresh: hash(5),
    }
}

pub fn send() -> Op {
    Op::Send {
        token: hash(2),
        resource: RESOURCE.into(),
        target: "ducktape-industries/chat".into(),
        payload: Vec::new(),
        call: CALL,
    }
}

pub fn handed() -> Op {
    Op::Handed {
        token: hash(2),
        call: CALL,
    }
}

pub fn brought() -> Op {
    Op::Brought {
        brought: CallBrought {
            call: AwaitedCall {
                program: "ducktape-industries/forge".into(),
                ticket: CALL,
            },
            came: CallCame::End(WorkEnd::done("merged")),
        },
    }
}

pub fn beside() -> Op {
    Op::Beside
}

pub fn disconnect() -> Op {
    Op::Disconnect { account: AGENT }
}

pub fn revoke() -> Op {
    Op::Revoke { token: hash(2) }
}

pub fn reader() -> Op {
    Op::Reader {
        token: hash(2),
        resource: RESOURCE.into(),
        key: vec![5; 32],
    }
}

pub fn open_lanes() -> Op {
    Op::OpenLanes
}

pub fn client() -> Query {
    Query::Client { id: CLIENT.into() }
}

pub fn request_of() -> Query {
    Query::Request { id: 1 }
}

pub fn token() -> Query {
    Query::Token { hash: hash(2) }
}

pub fn connected() -> Query {
    Query::Connected {
        by: USER,
        page: PageRequest::first(20),
    }
}

pub fn called() -> Query {
    Query::Called {
        token: hash(2),
        call: CALL,
    }
}

pub fn calls() -> Query {
    Query::Calls {
        token: hash(2),
        page: PageRequest::first(20),
    }
}

pub fn waits() -> Query {
    Query::Waits { door: vec![7; 32] }
}

pub fn holds() -> Query {
    Query::Holds { token: hash(3) }
}
