//! A working value of each actions-pods op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use crate::{Event, Op, PageRequest, Query};

const CHECK: u64 = 42;

pub(crate) fn offer() -> Op {
    Op::Offer(actions_contract::Offer { check: CHECK })
}

pub(crate) fn run() -> Op {
    Op::Run { check: CHECK }
}

pub(crate) fn heard() -> Op {
    let event = Event {
        id: 7,
        seq: 0,
        data: b"event: alive\ndata: {\"run\": 7}\n".to_vec(),
    };
    Op::Heard {
        check: CHECK,
        event,
    }
}

pub(crate) fn sweep() -> Op {
    Op::Sweep
}

pub(crate) fn register() -> Op {
    Op::Register
}

pub(crate) fn migrate() -> Op {
    Op::Migrate { limit: 100 }
}

pub(crate) fn run_of() -> Query {
    Query::Run { check: CHECK }
}

pub(crate) fn pods() -> Query {
    Query::Pods {
        page: PageRequest::default(),
    }
}

pub(crate) fn progress() -> Query {
    Query::Progress { check: CHECK }
}
