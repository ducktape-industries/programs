//! A working value of each rank op and query, as `#[tool_op]` and `#[tool_query]` name them: what
//! an agent edits rather than build one from the schema.
use crate::{Answer, Candidate, Op, PageRequest, Query, Search, Service, State, Wire};

const NODE: [u8; 32] = [0xab; 32];
const ASK: u64 = 7;

fn first_page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn find() -> Op {
    let item = |task: u64, name: &str, text: &str| {
        let candidate = Candidate {
            key: format!("duck://example-0a1b2c3d/@ducktape-industries/task/{task}"),
            name: name.into(),
            text: text.into(),
        };
        candidate.into()
    };
    let ask = Search {
        question: "What was decided about the roof of the shed?".into(),
        limit: 5,
        ranker: None,
        items: vec![
            item(
                41,
                "Shed: which roof",
                "Took the steel sheets, Ben orders them",
            ),
            item(58, "Paint the fence", "waiting for dry weather"),
        ],
    };
    Op::Find {
        ask: ask.into(),
        name: Some(b"related-tasks".to_vec()),
        wait: None,
    }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw {
        name: b"related-tasks".to_vec(),
    }
}

pub(crate) fn answer() -> Op {
    Op::Answer {
        id: ASK,
        answer: Answer::Output(Vec::new()),
    }
}

pub(crate) fn expire() -> Op {
    Op::Expire { id: ASK }
}

pub(crate) fn add() -> Op {
    let service = Service {
        wire: Wire::Jev,
        url: "https://api.typesafe.ai/v1/systemone".into(),
        model: "jev-latest".into(),
        sealed: Vec::new(),
    };
    Op::AddRanker {
        node: NODE.to_vec(),
        name: "jev".into(),
        service: service.into(),
    }
}

pub(crate) fn remove() -> Op {
    Op::Remove { name: "jev".into() }
}

pub(crate) fn ranker() -> Op {
    Op::Ranker {
        name: "jev".into(),
        seal: [0xcd; 32],
        state: State::Ready,
    }
}

pub(crate) fn refused() -> Op {
    Op::Refused {
        id: ASK,
        why: "jev answered 401: invalid token".into(),
    }
}

pub(crate) fn pending() -> Query {
    Query::Pending {
        node: NODE.to_vec(),
        page: first_page(),
    }
}

pub(crate) fn request() -> Query {
    Query::Request { id: ASK }
}

pub(crate) fn rankers() -> Query {
    Query::Rankers {
        node: None,
        page: first_page(),
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: vec![7; 32],
        limit: 100,
    }
}
