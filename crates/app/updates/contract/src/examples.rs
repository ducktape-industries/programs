//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use crate::{BlobId, Named, Op, Query};

fn two_changes() -> Vec<Named> {
    ["identity", "valset"]
        .into_iter()
        .map(|program| Named {
            height: 5_600_000,
            program: program.into(),
            code: BlobId::Sha256([7; 32]),
        })
        .collect()
}

pub(crate) fn whole() -> Op {
    Op::Whole {
        changes: two_changes(),
    }
}

pub(crate) fn scheduled() -> Query {
    Query::Scheduled {
        changes: two_changes(),
    }
}
