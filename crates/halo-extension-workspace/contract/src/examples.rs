//! A working value of each workspace op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{
    Answer, CarriedRequest, Delivery, End, Event, Op, Opened, PageRequest, Query, Reach, Told,
    Tool, ToolCall, Want, stream,
};

const NODE: [u8; 32] = [0xab; 32];
const CALL: u64 = 7;

pub(crate) fn stopped() -> Op {
    Op::Stopped {
        call: CALL,
        assigned: 5_612_000,
    }
}

fn read_readme() -> ToolCall {
    let tool = Tool::Read {
        path: "README.md".into(),
        offset: None,
        limit: Some(40),
        pages: None,
    };
    ToolCall { tool, every: None }
}

pub(crate) fn route() -> Op {
    Op::Route {
        want: Want {
            labels: vec!["host=build-1".into()],
        },
        call: read_readme(),
        delivery: Delivery::Whole,
        wait: None,
    }
}

pub(crate) fn route_carrying() -> Op {
    Op::RouteCarrying {
        want: Want {
            labels: vec!["host=build-1".into()],
        },
        call: ToolCall {
            tool: Tool::Bash {
                command: "ducktape blob put dist/app.wasm program".into(),
                background: false,
            },
            every: None,
        },
        delivery: Delivery::Whole,
        wait: None,
        carry: vec![60],
    }
}

pub(crate) fn act() -> Op {
    Op::Act {
        id: CALL,
        program: "ducktape-industries/files".into(),
        request: CarriedRequest::Query(r#""head""#.into()),
        ask: "5f3a9c0d1e2b4a6f8c7d9e0f1a2b3c4d".into(),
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
        data: Told::Ended("hi".into()).event(),
    }])
}

pub(crate) fn end() -> Op {
    Op::End {
        id: CALL,
        events: 1,
        end: End::Complete(stream::end()),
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
                path: "/home/ada/projects".into(),
                writable: false,
            }],
        }),
    }
}

pub(crate) fn change_reach() -> Op {
    Op::ChangeReach {
        node: vec![0x1d; 32],
        agent: 21,
        open: vec![Opened {
            path: "/data/reports".into(),
            writable: false,
        }],
        close: vec!["/data/drafts".into()],
        connect: Vec::new(),
        disconnect: Vec::new(),
    }
}

pub(crate) fn reached() -> Query {
    Query::Reach {
        node: NODE.to_vec(),
        agent: 66,
    }
}

pub(crate) fn route_to() -> Op {
    Op::RouteTo {
        node: Some(NODE.to_vec()),
        want: Want::default(),
        call: ToolCall {
            tool: Tool::Bash {
                command: "df -h /".into(),
                background: false,
            },
            every: None,
        },
        delivery: Delivery::Whole,
        wait: None,
        carry: None,
    }
}

pub(crate) fn route_asking() -> Op {
    Op::RouteAsking {
        node: Some(NODE.to_vec()),
        want: Want::default(),
        call: ToolCall {
            tool: Tool::Bash {
                command: "ducktape query ducktape-industries/files '\"head\"'".into(),
                background: false,
            },
            every: None,
        },
        delivery: Delivery::Whole,
        wait: None,
        carry: Some(vec![60]),
        reads: Some(vec![61]),
    }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate { limit: 100 }
}

pub(crate) fn reaches() -> Query {
    Query::Reaches {
        node: NODE.to_vec(),
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn rejoin() -> Op {
    Op::Rejoin {
        delivery: Delivery::Events { deliver: vec![4] },
    }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw {
        delivery: Delivery::Events { deliver: vec![4] },
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: NODE.to_vec(),
        limit: 100,
    }
}

pub(crate) fn unroutable() -> Op {
    Op::Unroutable {
        after: None,
        limit: 100,
    }
}
