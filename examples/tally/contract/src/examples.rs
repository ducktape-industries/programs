//! A working value of each tally op and query, as `#[tool_op]` and `#[tool_query]` name them.
use crate::{Op, PageRequest, Query};

pub(crate) fn add() -> Op {
    Op::Add {
        name: "Cups of coffee".to_owned(),
        note: "One for each cup from the machine on the second floor.".to_owned(),
    }
}

pub(crate) fn count() -> Op {
    Op::Count { id: 1, by: 1 }
}

pub(crate) fn change() -> Op {
    Op::Change {
        id: 1,
        name: "Cups of coffee".to_owned(),
        note: "Both machines, since May.".to_owned(),
    }
}

pub(crate) fn remove() -> Op {
    Op::Remove { id: 1 }
}

pub(crate) fn things() -> Query {
    Query::Things {
        page: PageRequest::first(20),
    }
}

pub(crate) fn thing() -> Query {
    Query::Thing { id: 1 }
}
