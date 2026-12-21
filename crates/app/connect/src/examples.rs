//! A working value of each connect op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Agent, Asking, Client, Issuing, Op, Query};

const REDIRECT: &str = "https://claude.ai/api/mcp/auth_callback";
const RESOURCE: &str = "https://pond.example.org/v1/lane/ducktape-industries/connect/mcp/http/mcp";
const CHALLENGE: &str = "DcCmVyM9vkjrwLt2pmcVWdlPtRh-zqDTyVJ8CIy_kBA";
const VERIFIER: &str = "dBjftJeZ4CVP-mJ0kVZ3E1HBSSCl6QRNz6PLzmIb8qE";
const CLIENT: &str = "dcr-1";
const USER: u64 = 18;
const AGENT: u64 = 240;

fn hash(byte: u8) -> Vec<u8> {
    vec![byte; 32]
}

pub(crate) fn register_client() -> Op {
    Op::RegisterClient {
        name: "Claude".into(),
        redirect_uris: vec![REDIRECT.into()],
    }
}

pub(crate) fn request() -> Op {
    Op::Request(Asking {
        client: Client::Registered { id: CLIENT.into() },
        redirect_uri: REDIRECT.into(),
        user: USER,
        agent: Agent::New {
            name: "Duet".into(),
            bio: Some("Eddy's assistant from Claude".into()),
        },
        challenge: CHALLENGE.into(),
        code: hash(1),
        confirm: "428913".into(),
        resource: RESOURCE.into(),
    })
}

pub(crate) fn approve() -> Op {
    Op::Approve { id: 1 }
}

pub(crate) fn issue() -> Op {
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

pub(crate) fn refresh() -> Op {
    Op::Refresh {
        refresh: hash(3),
        client: CLIENT.into(),
        access: hash(4),
        new_refresh: hash(5),
    }
}

pub(crate) fn act() -> Op {
    Op::Act {
        token: hash(2),
        resource: RESOURCE.into(),
        target: "ducktape-industries/chat".into(),
        payload: Vec::new(),
    }
}

pub(crate) fn disconnect() -> Op {
    Op::Disconnect { account: AGENT }
}

pub(crate) fn revoke() -> Op {
    Op::Revoke { token: hash(2) }
}

pub(crate) fn reader() -> Op {
    Op::Reader {
        token: hash(2),
        resource: RESOURCE.into(),
        key: vec![5; 32],
    }
}

pub(crate) fn client() -> Query {
    Query::Client { id: CLIENT.into() }
}

pub(crate) fn request_of() -> Query {
    Query::Request { id: 1 }
}

pub(crate) fn token() -> Query {
    Query::Token { hash: hash(2) }
}
