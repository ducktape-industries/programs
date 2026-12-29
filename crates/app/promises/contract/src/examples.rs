//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use scheduler_contract::RunRefused;
use store::PageRequest;
use store::ends::LinkEnds;
use store::labels::LinkPreviews;
use store::standings::LinkStandings;

use crate::{BreakOf, Measure, Op, PROMISE, PromiseId, Query, Share, Terms, Which};

const LANDS: PromiseId = 1;
const BACKUP: PromiseId = 2;
const MINUTE: u64 = 60;

fn page() -> PageRequest {
    PageRequest::first(20)
}

fn paths() -> Vec<Vec<String>> {
    vec![
        vec!["1".into()],
        vec!["1".into(), "break".into(), "2".into()],
    ]
}

pub fn lands_in_time() -> Terms {
    Terms {
        words: "A change to notes lands within 20 minutes once somebody asks to merge it".into(),
        why: "It took two hours until May, and people stopped waiting for what they had asked for."
            .into(),
        measure: Measure::InTime {
            at: "@ducktape-industries/forge/notes/change/*".into(),
            begins: vec!["merge_asked".into()],
            kept: vec!["merged".into()],
            broken: Vec::new(),
            off: vec!["left".into(), "unapproved".into()],
            seconds: 20 * MINUTE,
        },
        share: Share { kept: 10, of: 20 },
        takers: vec![7, 12],
    }
}

pub(crate) fn propose() -> Op {
    Op::Propose {
        terms: lands_in_time(),
        over: None,
    }
}

pub(crate) fn agree() -> Op {
    Op::Agree { promise: LANDS }
}

pub(crate) fn end() -> Op {
    Op::End { promise: LANDS }
}

pub(crate) fn report() -> Op {
    Op::Report {
        promise: BACKUP,
        kept: true,
        said: "Restored last night's copy: 41,203 rows.".into(),
    }
}

pub(crate) fn due() -> Op {
    Op::Due {
        promise: LANDS,
        address: "@ducktape-industries/forge/notes/change/12".into(),
    }
}

pub(crate) fn count() -> Op {
    Op::Count {
        which: Which::Agreed,
    }
}

pub(crate) fn tend() -> Op {
    Op::Tend {
        promise: LANDS,
        case: None,
    }
}

pub(crate) fn sweep() -> Op {
    Op::Sweep {
        promise: LANDS,
        after: None,
    }
}

pub(crate) fn count_refused() -> Op {
    Op::CountRefused {
        which: Which::Agreed,
        refused: RunRefused {
            entry: 4120,
            refusal: abi::Refusal::new("invalid_input", "no program runs as notes"),
        },
    }
}

pub(crate) fn promises() -> Query {
    Query::Promises { page: page() }
}

pub(crate) fn ended() -> Query {
    Query::Ended { page: page() }
}

pub(crate) fn promise() -> Query {
    Query::Promise { promise: LANDS }
}

pub(crate) fn counted() -> Query {
    Query::Counted {
        promise: LANDS,
        page: page(),
    }
}

pub(crate) fn waiting() -> Query {
    Query::Waiting {
        promise: LANDS,
        page: page(),
    }
}

pub(crate) fn breaks() -> Query {
    Query::Breaks {
        promise: LANDS,
        page: page(),
    }
}

pub(crate) fn tasks() -> Query {
    Query::Tasks {
        breaks: vec![BreakOf {
            promise: LANDS,
            n: 2,
        }],
        page: page(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(LinkPreviews {
        paths: paths(),
        page: page(),
    })
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(LinkStandings {
        paths: paths(),
        page: page(),
    })
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(LinkEnds {
        paths: paths(),
        page: page(),
    })
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: PROMISE.into(),
        id: LANDS.to_string(),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: PROMISE.into(),
        id: LANDS.to_string(),
    }
}

pub(crate) fn hearing() -> Query {
    Query::Hearing {
        kind: PROMISE.into(),
        id: LANDS.to_string(),
    }
}
