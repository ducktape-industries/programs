//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use crate::{BlobId, Brought, Named, Op, Query};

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

pub(crate) fn whole_now() -> Op {
    let brought = |named: Named| Brought {
        program: named.program,
        code: named.code,
    };
    Op::WholeNow {
        changes: two_changes().into_iter().map(brought).collect(),
        passes: true,
    }
}

pub(crate) fn scheduled() -> Query {
    Query::Scheduled {
        changes: two_changes(),
    }
}

pub(crate) fn links_found() -> Query {
    Query::LinksFound(::store::found::LinksFound {
        text: "mail".into(),
        page: ::store::PageRequest::first(6),
    })
}

pub(crate) fn offered() -> Query {
    Query::Offered {
        page: ::store::PageRequest::first(20),
    }
}
