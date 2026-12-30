//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an agent
//! edits rather than build one from the schema.
use crate::{
    COPY, KeyCopy, Op, PUBLIC, PageRequest, Public, Query, Resource, SCHEME, Sealed, UNDER_A_KEY,
};

fn mailbox() -> Resource {
    Resource::new("ducktape-industries/email", "mailbox", "4")
}

fn first_page() -> PageRequest {
    PageRequest::first(20)
}

fn sealed_to(account: u64) -> KeyCopy {
    KeyCopy {
        account,
        under: 2,
        sealed: vec![0x4d; COPY],
    }
}

pub(crate) fn create() -> Op {
    Op::Create {
        kind: "mailbox".into(),
        id: "4".into(),
        openers: vec![15, 18],
    }
}

pub(crate) fn openers_change() -> Op {
    Op::Openers {
        kind: "mailbox".into(),
        id: "4".into(),
        joined: vec![99],
        left: vec![18],
    }
}

pub(crate) fn new_key() -> Op {
    Op::NewKey {
        thing: mailbox(),
        over: Some(3),
        public: Public {
            scheme: SCHEME.into(),
            key: vec![0x3c; PUBLIC],
        },
        copies: vec![sealed_to(15)],
        back: Some(vec![0x2b; UNDER_A_KEY]),
    }
}

pub(crate) fn copies() -> Op {
    Op::Copies {
        thing: mailbox(),
        version: 4,
        copies: vec![sealed_to(18)],
        back: None,
    }
}

pub(crate) fn copy_failed() -> Op {
    Op::CopyFailed {
        thing: mailbox(),
        version: 4,
    }
}

pub(crate) fn bring() -> Op {
    Op::Bring {
        thing: mailbox(),
        name: "key/2".into(),
        sealed: Sealed {
            version: 1,
            bytes: vec![0x2b; UNDER_A_KEY],
        },
    }
}

pub(crate) fn key() -> Query {
    Query::Key { thing: mailbox() }
}

pub(crate) fn openers() -> Query {
    Query::Openers {
        thing: mailbox(),
        page: first_page(),
    }
}

pub(crate) fn versions() -> Query {
    Query::Versions {
        thing: mailbox(),
        page: first_page(),
    }
}

pub(crate) fn brought() -> Query {
    Query::Brought {
        thing: mailbox(),
        page: first_page(),
    }
}

pub(crate) fn owed() -> Query {
    Query::Owed { page: first_page() }
}

pub(crate) fn things() -> Query {
    Query::Things { page: first_page() }
}
