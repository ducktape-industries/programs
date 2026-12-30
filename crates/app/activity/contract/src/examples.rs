//! A working value of each activity op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::tool::ToolOp;
use crate::{Op, PageRequest, Query};

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn tool_op() -> Op {
    Op::Tool(ToolOp::Did {
        account: 7,
        limit: Some(20),
        cursor: None,
        height: None,
        position: None,
    })
}

pub(crate) fn acted() -> Query {
    Query::Acted {
        account: 7,
        page: page(),
    }
}

pub(crate) fn sent() -> Query {
    Query::Sent {
        account: 7,
        page: page(),
    }
}

pub(crate) fn sent_to() -> Query {
    Query::SentTo {
        account: 21,
        program: "ducktape-industries/task".into(),
        page: page(),
    }
}

pub(crate) fn sent_at() -> Query {
    Query::SentAt {
        account: 21,
        height: 6_144_770,
        position: 0,
    }
}

pub(crate) fn days() -> Query {
    Query::Days {
        account: 7,
        page: page(),
    }
}

pub(crate) fn used() -> Query {
    Query::Used { page: page() }
}

pub(crate) fn used_by() -> Query {
    Query::UsedBy { accounts: vec![7] }
}
