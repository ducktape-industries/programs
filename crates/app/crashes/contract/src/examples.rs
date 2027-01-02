//! A working value of each crashes op and query, as `#[tool_op]` and `#[tool_query]` name them.
use abi::BlobId;
use abi::open::Open;

use crate::{Crash, Found, Frame, Op, Page, Query, Ran, Report};

pub fn report() -> Report {
    Report {
        app: "4f1d0c6b2a9e8d7c5b3a190f8e6d4c2b0a917f35".into(),
        on: "macos".into(),
        program: Some(Open::from(Ran {
            program: "ducktape-industries/pages".into(),
            commit: "9c2e7a1b4d6f8035e1c9a7b5d3f10e2c4a6b8d70".into(),
            code: BlobId::Sha256([0x5e; 32]),
        })),
        place: Some("crates/app/pages/view/src/table.rs:212".into()),
        trap: "panic".into(),
        stack: vec![
            Open::from(Frame {
                function: Some(812),
                offset: Some(184_220),
            }),
            Open::from(Frame {
                function: Some(340),
                offset: Some(90_114),
            }),
        ],
        binary: None,
        refusal: Default::default(),
    }
}

fn node() -> Vec<u8> {
    vec![7; 32]
}

pub(crate) fn arrived() -> Op {
    Op::Arrived { from: 31 }
}

pub(crate) fn read() -> Op {
    Op::Read {
        node: node(),
        from: 31,
    }
}

pub(crate) fn answer() -> Op {
    let crash = Crash {
        number: 31,
        count: 4,
        first: 1_798_600_000_000,
        last: 1_798_603_600_000,
        on: vec!["macos".into(), "ios".into()],
        report: report().into(),
    };
    let page = Page {
        crashes: vec![crash.into()],
        next: None,
        unread: None,
    };
    Op::Answer {
        id: 3,
        found: Found::Page(page.into()),
    }
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: node(),
        limit: 20,
    }
}

pub(crate) fn open_lanes() -> Op {
    Op::OpenLanes
}

pub(crate) fn unread() -> Query {
    Query::Unread
}

pub(crate) fn takes() -> Query {
    let Report { app, program, .. } = report();
    Query::Takes { app, program }
}
