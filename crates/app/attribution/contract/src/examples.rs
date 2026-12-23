//! A working value of each attribution op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use crate::{
    Actor, Noted, Object, Op, PageRequest, PanelsAsk, PanelsFor, Query, Reason, Report, Rows,
    SealedRead, Source, Strength, WordsAsk,
};

fn object() -> Object {
    Object::new("message", "general-176").expect("an object an example names")
}

fn source() -> Source {
    Source {
        program: "ducktape-industries/chat".into(),
        object: object(),
    }
}

fn reported() -> Report {
    Report {
        object: object(),
        revision: 1,
        actor: Actor::Account(21),
        relations: vec![Noted {
            recipient: 17,
            reason: Reason::Mention,
            detail: Vec::new(),
            strength: Some(Strength::Alert),
        }],
        transfers: Vec::new(),
    }
}

pub(crate) fn register() -> Op {
    Op::Register { deliver: vec![0] }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate {
        height: 300_000,
        rows: Rows::Objects {
            first: Some((
                "ducktape-industries/chat".into(),
                "message".into(),
                "general-176".into(),
            )),
            last: None,
        },
    }
}

pub(crate) fn index() -> Op {
    Op::Index { limit: 500 }
}

pub(crate) fn report() -> Op {
    Op::Report(reported())
}

pub(crate) fn report_batch() -> Op {
    Op::ReportBatch {
        reports: vec![reported()],
    }
}

pub(crate) fn index_notices() -> Op {
    Op::IndexNotices { limit: 500 }
}

pub(crate) fn relations() -> Query {
    Query::Relations { source: source() }
}

pub(crate) fn changes() -> Query {
    Query::Changes {
        page: PageRequest::default(),
    }
}

pub(crate) fn changes_to() -> Query {
    Query::ChangesTo {
        recipient: 17,
        page: PageRequest::default(),
    }
}

pub(crate) fn changes_of() -> Query {
    Query::ChangesOf {
        source: source(),
        page: PageRequest::default(),
    }
}

pub(crate) fn registered() -> Query {
    Query::Registered
}

pub(crate) fn change() -> Query {
    Query::Change { seq: 1 }
}

pub(crate) fn live_to() -> Query {
    Query::LiveTo {
        recipient: 17,
        page: PageRequest::default(),
    }
}

pub(crate) fn changes_to_after() -> Query {
    Query::ChangesToAfter {
        recipient: 17,
        after: 1,
        page: PageRequest::default(),
    }
}

pub(crate) fn notices() -> Query {
    Query::Notices {
        recipient: 17,
        after: 1,
        page: PageRequest::default(),
    }
}

pub(crate) fn live_notices() -> Query {
    Query::LiveNotices {
        recipient: 17,
        page: PageRequest::default(),
    }
}

pub(crate) fn notice() -> Query {
    Query::Notice { seq: 1 }
}

pub(crate) fn head() -> Query {
    Query::Head
}

pub(crate) fn received_through() -> Op {
    Op::Received { through: 42 }
}

pub(crate) fn read() -> Op {
    Op::Read {
        after: 41,
        reads: vec![SealedRead {
            place: [7; 32],
            sealed: vec![0; 64],
        }],
    }
}

pub(crate) fn reads() -> Query {
    Query::Reads {
        account: 17,
        after: 41,
        page: PageRequest::default(),
    }
}

pub(crate) fn received() -> Query {
    Query::Received { account: 17 }
}

pub(crate) fn standing() -> Query {
    Query::Standing {
        recipient: 17,
        seqs: vec![41, 42],
    }
}

pub(crate) fn report_worded() -> Op {
    let Op::Report(report) = report() else {
        unreachable!("the example of Report is a report")
    };
    Op::ReportWorded {
        report,
        ask: WordsAsk { query: 7, reply: 5 },
    }
}

pub(crate) fn report_drawn() -> Op {
    let Op::Report(report) = report() else {
        unreachable!("the example of Report is a report")
    };
    Op::ReportDrawn {
        report,
        ask: WordsAsk { query: 9, reply: 7 },
    }
}

pub(crate) fn register_panels() -> Op {
    Op::RegisterPanels {
        ask: PanelsAsk { query: 8, reply: 6 },
    }
}

pub(crate) fn panels() -> Query {
    Query::Panels {
        of: PanelsFor {
            account: 17,
            rows: 3,
        },
    }
}

pub(crate) fn worded() -> Query {
    Query::Worded { seq: 1 }
}

pub(crate) fn told() -> Query {
    Query::Told { seq: 1 }
}
