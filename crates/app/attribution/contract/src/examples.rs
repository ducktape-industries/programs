//! A working value of each attribution op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use crate::{
    Actor, Noted, Object, Op, PageRequest, PanelsAsk, PanelsFor, Query, Reason, Report, SealedRead,
    Source, Strength, WordsAsk,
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

pub(crate) fn report() -> Op {
    Op::Report(reported())
}

pub(crate) fn report_batch() -> Op {
    Op::ReportBatch {
        reports: vec![reported()],
    }
}

pub(crate) fn relations() -> Query {
    Query::Relations { source: source() }
}

pub(crate) fn changes() -> Query {
    Query::Changes {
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

pub(crate) fn register_asks() -> Op {
    Op::RegisterAsks {
        ask: PanelsAsk { query: 9, reply: 7 },
    }
}

pub(crate) fn asks() -> Query {
    Query::Asks {
        of: PanelsFor {
            account: 17,
            rows: 20,
        },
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

pub(crate) fn told_since() -> Query {
    Query::ToldSince {
        recipient: 17,
        after: 41,
        limit: None,
    }
}

pub(crate) fn alert_me_of() -> Op {
    Op::AlertMeOf {
        program: "ducktape-industries/conversations".into(),
        reasons: vec![Reason::Defined("thread".into())],
    }
}

pub(crate) fn keep_quiet() -> Op {
    Op::KeepQuiet {
        program: "ducktape-industries/email".into(),
        quiet: true,
    }
}

pub(crate) fn tellers() -> Query {
    Query::Tellers {
        account: 17,
        page: PageRequest::default(),
    }
}

pub(crate) fn alerts() -> Query {
    Query::Alerts {
        account: 17,
        page: PageRequest::default(),
    }
}
