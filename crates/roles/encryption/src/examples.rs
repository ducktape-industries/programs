//! A working value of each op and query of the role, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use crate::{Op, PageRequest, Query, Resource};

pub fn mailbox() -> Resource {
    Resource::new("ducktape-industries/email", "mailbox", "4")
}

pub fn first_page() -> PageRequest {
    PageRequest::first(20)
}

pub fn create() -> Op {
    Op::Create {
        kind: "mailbox".into(),
        id: "4".into(),
        openers: vec![15, 18],
    }
}

pub fn openers_change() -> Op {
    Op::Openers {
        kind: "mailbox".into(),
        id: "4".into(),
        joined: vec![99],
        left: vec![18],
    }
}

pub fn key() -> Query {
    Query::Key { thing: mailbox() }
}

pub fn openers() -> Query {
    Query::Openers {
        thing: mailbox(),
        page: first_page(),
    }
}

pub fn brought() -> Query {
    Query::Brought {
        thing: mailbox(),
        page: first_page(),
    }
}
