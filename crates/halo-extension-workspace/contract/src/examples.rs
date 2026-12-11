//! A working value of each workspace op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{
    Answer, Call, Delivery, End, Event, Op, Opened, PageRequest, Query, Reach, Tool, Want,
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

pub(crate) fn reach() -> Op {
    Op::Reach {
        node: NODE.to_vec(),
        agent: 66,
        reach: Some(Reach::Confined {
            opened: vec![Opened {
                path: "/home/orthory/.kube".into(),
                writable: false,
            }],
        }),
    }
}

pub(crate) fn reached() -> Query {
    Query::Reach {
        node: NODE.to_vec(),
        agent: 66,
    }
}

pub(crate) fn rejoin() -> Op {
    Op::Rejoin {
        delivery: Delivery::Events { deliver: vec![4] },
    }
}
