//! A working value of each files-search op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use crate::{Answer, Op, PageRequest, Query, Sealed};

const NODE: [u8; 32] = [0xab; 32];
const ASK: u64 = 7;

fn sealed() -> Sealed {
    Sealed {
        wrapped: Vec::new(),
        nonce: [0; 24],
        body: Vec::new(),
    }
}

pub(crate) fn search() -> Op {
    Op::Search {
        folder: "/shared/company/board".into(),
        node: NODE.to_vec(),
        to: [0xcd; 32],
        query: sealed(),
        wait: None,
    }
}

pub(crate) fn answer() -> Op {
    Op::Answer {
        id: ASK,
        answer: Answer::Hits(sealed()),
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

pub(crate) fn search_of() -> Query {
    Query::Search { id: ASK }
}
