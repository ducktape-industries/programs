//! A working value of each activity op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{PageRequest, Query};

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn acted() -> Query {
    Query::Acted {
        account: 21,
        page: page(),
    }
}

pub(crate) fn sent() -> Query {
    Query::Sent {
        account: 21,
        page: page(),
    }
}

pub(crate) fn days() -> Query {
    Query::Days {
        account: 21,
        page: page(),
    }
}

pub(crate) fn used() -> Query {
    Query::Used { page: page() }
}

pub(crate) fn used_by() -> Query {
    Query::UsedBy { accounts: vec![21] }
}
