//! A working value of each rank op and query, as `#[tool_op]` and `#[tool_query]` name them: what
//! an agent edits rather than build one from the schema.
use crate::{Answer, Ask, Item, Op, PageRequest, Query, State};

const NODE: [u8; 32] = [0xab; 32];
const ASK: u64 = 7;

fn first_page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

fn ask() -> Ask {
    let item = |id: u64, title: &str| Item {
        id,
        title: title.into(),
        status: "working".into(),
        note: String::new(),
    };
    Ask {
        question: "which job moves the rank service onto halo?".into(),
        limit: 5,
        ranker: None,
        skip_status: Some(vec!["parked".into()]),
        items: vec![item(928, "Halo final state"), item(938, "rank extension")],
    }
}

pub(crate) fn rank() -> Op {
    Op::Rank {
        ask: ask(),
        wait: None,
    }
}

pub(crate) fn rank_named() -> Op {
    Op::RankNamed {
        ask: ask(),
        name: b"related-tasks".to_vec(),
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
    Op::Add {
        node: NODE.to_vec(),
        name: "jev".into(),
        url: "https://jev.example/v1/systemone".into(),
        model: "jev-latest".into(),
        sealed: Vec::new(),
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

pub(crate) fn serving() -> Op {
    Op::Serving
}

pub(crate) fn migrate() -> Op {
    Op::Migrate { limit: 20 }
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

pub(crate) fn pool() -> Query {
    Query::Pool { page: first_page() }
}

pub(crate) fn node() -> Query {
    Query::Node {
        node: NODE.to_vec(),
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
