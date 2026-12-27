//! A working value of each mash op and query, as `#[tool_op]` and `#[tool_query]` name them.
use crate::{Op, Printing, Query};

fn printing() -> Printing {
    Printing {
        picture: "/shared/images/2026-12-27/cfe75d90b4c98f76.png".into(),
        words: vec!["hello".into(), "from next door".into()],
        exposure: None,
    }
}

pub(crate) fn print() -> Op {
    Op::Print(printing())
}

pub(crate) fn sheet() -> Query {
    Query::Sheet(printing())
}
