//! A working value of each op and query, as its description shows it.
use crate::{Awaited, AwaitedCall, BringTo, Op, Query, WorkEnd};

pub fn resolve() -> Op {
    Op::Resolve {
        ticket: 7,
        answer: Ok(Vec::new()),
    }
}

pub fn stopped() -> Op {
    Op::Stopped {
        program: "ducktape-industries/egress".into(),
    }
}

pub fn hold() -> Op {
    Op::Hold {
        call: AwaitedCall {
            program: "ducktape-industries/forge".into(),
            ticket: 7,
        },
        to: BringTo::Work(b"publish 12".to_vec()),
    }
}

pub fn later() -> Op {
    Op::Later {
        ticket: 7,
        work: b"merge 2400".to_vec(),
        about: Some("@ducktape-industries/forge/programs/change/2400".into()),
    }
}

pub fn end() -> Op {
    Op::End {
        work: b"merge 2400".to_vec(),
        outcome: WorkEnd::done("change 2400 merged into main")
            .at("@ducktape-industries/forge/programs/change/2400".to_owned()),
    }
}

pub fn waiting() -> Query {
    Query::Waiting {
        on: Awaited::Call(7),
    }
}
