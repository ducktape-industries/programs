//! A working value of each canvas op and query, as `#[tool_op]` and `#[tool_query]` name them.
use crate::{Op, Query};

pub(crate) fn push() -> Op {
    Op::Push {
        room: "main".into(),
        diff: r#"{"nodes":{}}"#.into(),
    }
}

pub(crate) fn since() -> Query {
    Query::Since {
        room: "main".into(),
        after: 0,
    }
}

pub(crate) fn clock() -> Query {
    Query::Clock {
        room: "main".into(),
    }
}
