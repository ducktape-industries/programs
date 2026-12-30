//! A working value of each forge-ci op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use ::program::{BlobId, Principal};
use forge_contract::Watched;
use scheduler_contract::RunRefused;

use crate::runner::{CheckOutput, Ended};
use crate::{Event, Op, PageRequest, Query};

const COMMIT: &str = "26607f522099476177a45a8058a93108fba5a84d";

fn repo() -> String {
    "bakery-site".into()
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
        by: Some(Principal::Account(30)),
    }
}

fn address() -> String {
    "@ducktape-industries/feeds/bakery-news".into()
}

fn refused() -> RunRefused {
    RunRefused {
        entry: 7,
        refusal: abi::Refusal::new("trap", "out of fuel"),
    }
}

pub fn enroll() -> Op {
    Op::Enroll {
        repo: repo(),
        change: Some(12),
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
    Op::Rerun { check: 418 }
}

pub fn stop() -> Op {
    Op::Stop { run: 305 }
}

pub fn claim() -> Op {
    Op::Claim {
        check: 418,
        at: None,
    }
}

pub fn report() -> Op {
    Op::Report {
        check: 418,
        ended: Ended::Passed,
        summary: "41 tests passed".into(),
        log: Some("/home/ada/checks/418/log".into()),
        outputs: vec![CheckOutput {
            path: "site.tar".into(),
            blob: BlobId::Sha256([0; 32]),
            size: 1024,
        }],
    }
}

pub fn untaken() -> Op {
    Op::Untaken {
        check: 418,
        why: "no computer of this network offers to run checks".into(),
    }
}

pub fn told() -> Op {
    Op::Told {
        check: 1,
        event: crate::runner::RunEvent {
            id: 7,
            seq: 1,
            data: pending_trait::stream::event("note", r#"{"line":"run 7 is running"}"#),
        },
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
        refused: refused(),
    }
}

pub fn start_announced() -> Op {
    Op::StartAnnounced {
        repo: repo(),
        address: address(),
    }
}

pub fn not_started() -> Op {
    Op::NotStarted {
        repo: repo(),
        address: address(),
        refused: refused(),
    }
}

pub fn hand() -> Op {
    Op::Hand { check: 418 }
}

pub fn enrolled() -> Query {
    Query::Enrolled { repo: repo() }
}

pub fn repos() -> Query {
    Query::Repos { page: page() }
}

pub fn run() -> Query {
    Query::Run { id: 305 }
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
    Query::Check { id: 418 }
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
        account: 30,
        page: page(),
    }
}

pub fn offer() -> Query {
    Query::Offer { check: 418 }
}

pub fn unstarted() -> Query {
    Query::Unstarted {
        repo: repo(),
        change: 12,
    }
}

pub fn wait_for_head() -> Query {
    Query::WaitForHead {
        repo: repo(),
        commit: COMMIT.into(),
    }
}

pub fn start() -> Op {
    Op::Start {
        repo: repo(),
        change: 12,
    }
}

pub fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["check".into(), "418".into()]],
        page: page(),
    })
}

pub fn listeners() -> Query {
    Query::Listeners {
        amiss: false,
        page: page(),
    }
}
