//! One-time, with `src/let_checks_go.rs`: what forge kept while it ran checks itself goes, and
//! whoever waited on one of its checks is told it ended.
use crate::common;
use common::*;

use forge::{CheckState, Watched};
use store::Set;

const REPO: &str = "project";
const COMMIT: [u8; 20] = [7; 20];
const CHECKED: Set<(String, String, u64)> = Set::new("ci-by-commit/");
const COUNTERS: [&str; 2] = ["ci-last-check", "ci-last-run"];

fn own_status(sandbox: &MemorySandbox, context: &str, state: CheckState) {
    let report = Op::Status {
        repo: REPO.into(),
        commit: Oid::Sha1(COMMIT).to_hex(),
        context: context.into(),
        state,
        url: None,
    };
    let forge = Origin::Program(forge::PROGRAM.into());
    sandbox.frame(forge, 1, TIME, &report).unwrap();
}

fn states(sandbox: &MemorySandbox) -> Vec<(String, CheckState)> {
    let query = Query::Statuses {
        repo: REPO.into(),
        commit: Oid::Sha1(COMMIT).to_hex(),
        page: PageRequest::default(),
    };
    match abi::decode(&ask(sandbox, &query).unwrap()).unwrap() {
        Reply::Statuses { page, .. } => page
            .items
            .into_iter()
            .map(|status| (status.context, status.state))
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn rows(sandbox: &MemorySandbox) -> Vec<Vec<u8>> {
    let forge = sandbox.forge.borrow();
    let left = forge.state.keys().filter(|key| key.starts_with(b"ci-"));
    left.cloned().collect()
}

fn with_old_rows() -> (MemorySandbox, BlobId) {
    let sandbox = founded();
    create(&sandbox, REPO, HashKind::Sha1);
    own_status(&sandbox, "ci.toml#done", CheckState::Passed);
    own_status(&sandbox, "ci.toml#going", CheckState::Pending);
    let kept = held_blob(&sandbox, "part", b"what a run kept");
    {
        let mut forge = sandbox.forge.borrow_mut();
        let commit = Oid::Sha1(COMMIT).to_hex();
        for check in 1..=2u64 {
            let row = CHECKED.key(&(REPO.to_owned(), commit.clone(), check));
            forge.state.insert(row, Vec::new());
        }
        let run = [b"ci-runs/".as_slice(), &9u64.to_be_bytes()].concat();
        forge.state.insert(run, vec![0]);
        for counter in COUNTERS {
            forge.state.insert(counter.into(), abi::encode(&2u64));
        }
        let line = [b"ci-run/".as_slice(), &9u64.to_be_bytes(), b"/build/app"].concat();
        forge.lines.insert((forge::PROGRAM.into(), line), kept);
    }
    (sandbox, kept)
}

fn let_go(sandbox: &MemorySandbox, after: Option<Vec<u8>>, limit: u64) {
    act(sandbox, STRANGER, &Op::LetChecksGo { after, limit }).unwrap();
}

#[test]
fn a_pending_status_of_forges_own_ends_and_the_rows_and_holds_of_its_runs_go() {
    let (sandbox, kept) = with_old_rows();
    sandbox.watch();
    let_go(&sandbox, None, 100);

    let ended = CheckState::Superseded { by: None };
    assert_eq!(
        states(&sandbox),
        [
            ("ci.toml#done".into(), CheckState::Passed),
            ("ci.toml#going".into(), ended.clone()),
        ]
    );
    let told: Vec<(String, CheckState)> = sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Status { status, .. } => Some((status.context, status.state)),
            _ => None,
        })
        .collect();
    assert_eq!(told, [("ci.toml#going".into(), ended)]);
    assert_eq!(rows(&sandbox), COUNTERS.map(|counter| counter.as_bytes()));
    let lines = &sandbox.forge.borrow().lines;
    assert!(!lines.values().any(|blob| *blob == kept));
}

#[test]
fn a_page_books_the_next_until_none_is_left() {
    let (sandbox, _) = with_old_rows();
    let_go(&sandbox, None, 1);
    assert_eq!(rows(&sandbox).len(), 4);
    for height in 2..=6 {
        sandbox.chain.at(height, TIME);
    }
    assert_eq!(rows(&sandbox), COUNTERS.map(|counter| counter.as_bytes()));
}

#[test]
fn a_cursor_outside_those_rows_is_refused() {
    let (sandbox, _) = with_old_rows();
    let elsewhere = Op::LetChecksGo {
        after: Some(b"c".to_vec()),
        limit: 100,
    };
    let refusal = refused(&sandbox, STRANGER, &elsewhere);
    assert_eq!(refusal.code, code::INVALID_INPUT);
}
