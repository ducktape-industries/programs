//! A working value of each forge-ci op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use ::program::{BlobId, Principal};
use forge_contract::Watched;

use crate::runner::{CheckOutput, Ended};
use crate::{Event, Op, PageRequest, Query};

const COMMIT: &str = "0000000000000000000000000000000000000000";

fn repo() -> String {
    "notes".into()
}

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

fn push() -> Watched {
    Watched::Moved {
        repo: repo(),
        reference: b"refs/heads/main".to_vec(),
        old: None,
        new: Some(COMMIT.into()),
        by: Some(Principal::Account(1)),
    }
}

pub fn enroll() -> Op {
    Op::Enroll {
        repo: repo(),
        change: Some(1),
    }
}

pub fn withdraw() -> Op {
    Op::Withdraw { repo: repo() }
}

pub fn trigger() -> Op {
    Op::Trigger {
        repo: repo(),
        commit: COMMIT.into(),
    }
}

pub fn rerun() -> Op {
    Op::Rerun { check: 1 }
}

pub fn stop() -> Op {
    Op::Stop { run: 1 }
}

pub fn claim() -> Op {
    Op::Claim { check: 1, at: None }
}

pub fn report() -> Op {
    Op::Report {
        check: 1,
        ended: Ended::Passed,
        summary: "it built and its tests passed".into(),
        log: Some("/home/alice/checks/1/log".into()),
        outputs: vec![CheckOutput {
            path: "app.tar".into(),
            blob: BlobId::Sha256([0; 32]),
            size: 1024,
        }],
    }
}

pub fn untaken() -> Op {
    Op::Untaken {
        check: 1,
        why: "no computer of this network offers to run checks".into(),
    }
}

pub fn heard() -> Op {
    Op::Heard(push())
}

pub fn act() -> Op {
    Op::Act { event: push() }
}

pub fn make() -> Op {
    Op::Make { event: push() }
}

pub fn happened() -> Op {
    Op::Happened {
        events: vec![push()],
    }
}

pub fn act_for() -> Op {
    Op::ActFor {
        ask: 1,
        event: push(),
    }
}

pub fn not_acted() -> Op {
    Op::NotActed {
        ask: 1,
        event: push(),
        refused: scheduler_contract::RunRefused {
            entry: 7,
            refusal: abi::Refusal::new("trap", "out of fuel"),
        },
    }
}

pub fn hand() -> Op {
    Op::Hand { check: 1 }
}

pub fn enrolled() -> Query {
    Query::Enrolled { repo: repo() }
}

pub fn repos() -> Query {
    Query::Repos { page: page() }
}

pub fn run() -> Query {
    Query::Run { id: 1 }
}

pub fn runs() -> Query {
    Query::Runs {
        repo: repo(),
        event: Event::Push {
            reference: b"refs/heads/main".to_vec(),
        },
        page: page(),
    }
}

pub fn latest() -> Query {
    Query::Latest {
        repo: repo(),
        event: Event::Dispatch {
            event_type: "nightly".into(),
        },
        page: page(),
    }
}

pub fn check() -> Query {
    Query::Check { id: 1 }
}

pub fn checks() -> Query {
    Query::Checks {
        repo: repo(),
        commit: COMMIT.into(),
        page: page(),
    }
}

pub fn offered() -> Query {
    Query::Offered {
        account: 1,
        page: page(),
    }
}

pub fn offer() -> Query {
    Query::Offer { check: 1 }
}

pub fn unstarted() -> Query {
    Query::Unstarted {
        repo: repo(),
        change: 1,
    }
}

pub fn start() -> Op {
    Op::Start {
        repo: repo(),
        change: 1,
    }
}

pub fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["check".into(), "1".into()]],
        page: page(),
    })
}
