//! A working value of each activity op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Op, PageRequest, Query};

pub(crate) fn migrate() -> Op {
    Op::Migrate {
        height: 300_000,
        first: Some((21, "ducktape-industries/chat".into())),
        last: None,
    }
}

pub(crate) fn index() -> Op {
    Op::Index { limit: 500 }
}

pub(crate) fn count_days() -> Op {
    Op::CountDays { limit: 5_000 }
}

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

pub(crate) fn frames() -> Query {
    Query::Frames { page: page() }
}
