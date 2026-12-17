//! A working value of each compute query, as `#[tool_query]` names them: what an agent edits rather
//! than build one from the schema.
use crate::{PageRequest, Query};

const NODE: [u8; 32] = [0xab; 32];

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn offer() -> Query {
    Query::Offer {
        node: NODE.to_vec(),
    }
}

pub(crate) fn terms() -> Query {
    Query::Terms {
        node: NODE.to_vec(),
    }
}

pub(crate) fn offers() -> Query {
    Query::Offers { page: page() }
}

pub(crate) fn pending() -> Query {
    Query::Pending {
        node: NODE.to_vec(),
        page: page(),
    }
}

pub(crate) fn handed() -> Query {
    Query::Handed {
        node: NODE.to_vec(),
        page: page(),
    }
}

pub(crate) fn run() -> Query {
    Query::Run { id: 7 }
}

pub(crate) fn queued() -> Query {
    Query::Queued { page: page() }
}

pub(crate) fn claimable() -> Query {
    Query::Claimable {
        node: NODE.to_vec(),
        page: page(),
    }
}
