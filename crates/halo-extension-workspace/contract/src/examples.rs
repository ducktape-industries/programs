//! A working value of each workspace op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{
    Allowed, Answer, Call, Delivery, End, Event, Op, PageRequest, Query, Right, Tool, Want,
};

const NODE: [u8; 32] = [0xab; 32];
const CALL: u64 = 7;

fn read_readme() -> Call {
    let tool = Tool::Read {
        path: "README.md".into(),
        offset: None,
        limit: Some(40),
        pages: None,
    };
    Call { tool, every: None }
}

pub(crate) fn call() -> Op {
    Op::Call {
        node: NODE.to_vec(),
        call: read_readme(),
        delivery: Delivery::Whole,
        wait: None,
    }
}

pub(crate) fn route() -> Op {
    Op::Route {
        want: Want {
            labels: vec!["host=jess-air".into()],
        },
        call: read_readme(),
        delivery: Delivery::Whole,
        wait: None,
    }
}

pub(crate) fn claim() -> Op {
    Op::Claim { id: CALL }
}

pub(crate) fn allow() -> Op {
    Op::Allow {
        node: NODE.to_vec(),
        agents: vec![Allowed {
            agent: 21,
            rights: vec![Right::Shell, Right::Screen],
        }],
    }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate { limit: 100 }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw {
        node: NODE.to_vec(),
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn answer() -> Op {
    Op::Answer {
        id: CALL,
        answer: Answer::Output(Vec::new()),
    }
}

pub(crate) fn events() -> Op {
    Op::Events(vec![Event {
        id: CALL,
        seq: 0,
        data: b"event: alive\ndata: {}\n".to_vec(),
    }])
}

pub(crate) fn end() -> Op {
    Op::End {
        id: CALL,
        events: 1,
        end: End::Complete(Vec::new()),
    }
}

pub(crate) fn expire() -> Op {
    Op::Expire { id: CALL }
}

pub(crate) fn pending() -> Query {
    Query::Pending {
        node: NODE.to_vec(),
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn request() -> Query {
    Query::Request { id: CALL }
}

pub(crate) fn allowed() -> Query {
    Query::Allowed {
        node: NODE.to_vec(),
    }
}
