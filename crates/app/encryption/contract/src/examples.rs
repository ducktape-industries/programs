//! A working value of each op and query that is this program's own, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use encryption_role::examples::{first_page, mailbox};

use crate::{COPY, KeyCopy, Op, PUBLIC, Public, Query, SCHEME, Sealed, UNDER_A_KEY};

fn sealed_to(account: u64) -> KeyCopy {
    KeyCopy {
        account,
        under: 2,
        sealed: vec![0x4d; COPY],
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

pub(crate) fn versions() -> Query {
    Query::Versions {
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
