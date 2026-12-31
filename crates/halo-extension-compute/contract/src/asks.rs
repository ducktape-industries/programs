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

pub(crate) fn handed() -> Query {
    Query::Handed {
        node: NODE.to_vec(),
        page: page(),
    }
}

pub(crate) fn run() -> Query {
    Query::Run { id: 7 }
}

pub(crate) fn longest_waits() -> Query {
    Query::LongestWaits
}

pub(crate) fn may_read() -> Query {
    Query::MayRead { page: page() }
}

pub(crate) fn run_reads() -> Query {
    Query::RunReads { id: 7 }
}

pub(crate) fn how_many_wait() -> Query {
    Query::HowManyWait
}

pub(crate) fn disks() -> Query {
    Query::Disks { page: page() }
}

pub(crate) fn uses() -> Query {
    Query::Uses {
        node: None,
        page: page(),
    }
}

pub(crate) fn ended_runs() -> Query {
    Query::EndedRuns {
        node: NODE.to_vec(),
    }
}

pub(crate) fn queued() -> Query {
    Query::Queued { page: page() }
}

pub(crate) fn glances() -> Query {
    Query::Glances {
        node: None,
        page: page(),
    }
}

pub(crate) fn at_once() -> Query {
    Query::AtOnce {
        node: NODE.to_vec(),
    }
}

pub(crate) fn kept_for_first() -> Query {
    Query::KeptForFirst {
        node: NODE.to_vec(),
    }
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["run".into(), "7".into()]],
        page: page(),
    })
}
