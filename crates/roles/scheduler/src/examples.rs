//! A working value of each op and query, as its description shows it.
use crate::{Op, Query, When};

pub fn cancel() -> Op {
    Op::Cancel { entry: 1 }
}

pub fn book() -> Op {
    Op::Book {
        when: When::Height(300_000),
        target: "ducktape-industries/chat".into(),
        payload: Vec::new(),
        told: Some(vec![12]),
    }
}

pub fn entry() -> Query {
    Query::Entry { id: 1 }
}
