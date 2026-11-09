//! A working value of each rank op and query, as `#[tool_op]` and `#[tool_query]` name them: what
//! an agent edits rather than build one from the schema.
use crate::{Answer, Ask, Item, Op, PageRequest, Query, Ranker};

const NODE: [u8; 32] = [0xab; 32];
const ASK: u64 = 7;

pub(crate) fn rank() -> Op {
    let item = |id: u64, title: &str| Item {
        id,
        title: title.into(),
        status: "working".into(),
        note: String::new(),
    };
    let ask = Ask {
        question: "which job moves the rank service onto halo?".into(),
        limit: 5,
        ranker: None,
        skip_status: Some(vec!["parked".into()]),
        items: vec![item(928, "Halo final state"), item(938, "rank extension")],
    };
    Op::Rank { ask, wait: None }
}

pub(crate) fn offer() -> Op {
    let ranker = Ranker {
        name: "jev".into(),
        url: "https://jev.example/v1/systemone".into(),
        model: "jev-latest".into(),
        sealed: Vec::new(),
    };
    Op::Offer {
        node: NODE.to_vec(),
        rankers: vec![ranker],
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
    Query::Request { id: ASK }
}

pub(crate) fn rankers() -> Query {
    Query::Rankers {
        node: NODE.to_vec(),
    }
}

pub(crate) fn offers() -> Query {
    Query::Offers {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}
