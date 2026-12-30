//! A working value of each op and query of the program's own, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use ::program::{Need, Ownership, Party};

use crate::{Op, PageRequest, Query};

const PATH: &str = "/home/ada/notes";

fn files() -> String {
    "ducktape-industries/files".into()
}

pub(crate) fn list() -> Query {
    Query::List {
        program: files(),
        key: PATH.into(),
    }
}

pub(crate) fn resource() -> Query {
    Query::Resource {
        program: files(),
        key: PATH.into(),
    }
}

pub(crate) fn lists() -> Query {
    Query::Lists {
        program: files(),
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn set_readers() -> Op {
    Op::SetReaders {
        program: "ducktape-industries/files".into(),
        policy: Some(152),
    }
}

pub(crate) fn readers() -> Query {
    Query::Readers {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn judge() -> Query {
    Query::Judge {
        program: "ducktape-industries/harness".into(),
        actor: vec![Party::Account(17)],
        needs: vec![Need::write("threads/4871".to_owned())],
    }
}

pub(crate) fn set() -> Op {
    Op::Set {
        program: files(),
        key: PATH.into(),
        list: Some(Ownership::Listed(vec![Party::Account(17)])),
    }
}

pub(crate) fn amend() -> Op {
    Op::Amend {
        program: files(),
        key: PATH.into(),
        add: vec![Party::Account(56)],
        remove: vec![Party::Account(17)],
    }
}
