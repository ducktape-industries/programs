//! A working value of each profile op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{BlobId, Op, PageRequest, Query, Value};

pub(crate) fn set_owners() -> Op {
    Op::SetOwners { group: 1 }
}

pub(crate) fn set() -> Op {
    Op::Set {
        name: "logo".into(),
        value: Value::Blob {
            id: BlobId::Sha256([7; 32]),
            media: "image/png".into(),
        },
    }
}

pub(crate) fn clear() -> Op {
    Op::Clear {
        name: "logo".into(),
    }
}

pub(crate) fn entries() -> Query {
    Query::Entries {
        names: vec!["logo".into(), "bio".into()],
    }
}

pub(crate) fn names() -> Query {
    Query::Names {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn owners() -> Query {
    Query::Owners
}

pub(crate) fn kinds() -> Query {
    Query::Kinds
}
