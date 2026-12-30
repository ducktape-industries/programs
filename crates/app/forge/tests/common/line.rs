//! A change's way through its target's merge line: asked, staged, reported on, landed or left.
use super::story::*;
use super::*;
use forge::{CheckState, MergeLeft, MergeWaiting, OpReply, StagedMerge, Watched};

pub const MERGE: &str = "merge";
pub const MAIN: &[u8] = b"refs/heads/main";

pub fn require_merge(rig: &mut Rig) -> Principal {
    asks_a_status(rig, true);
    rig.principal(b"talker")
}

pub fn asks_a_status(rig: &mut Rig, required: bool) {
    let reporter = rig.principal(b"talker");
    rig.execute(&Op::RequireStatus {
        repo: REPO.into(),
        context: MERGE.into(),
        reporter,
        required,
    })
    .unwrap();
}

pub fn asks_a_review(rig: &mut Rig, required: bool) {
    rig.execute(&Op::RequireReview {
        repo: REPO.into(),
        required,
    })
    .unwrap();
}

pub fn merge_ask(n: u64, head: &str) -> Op {
    Op::MergeAsk {
        repo: REPO.into(),
        n,
        expected_from: head.into(),
    }
}

pub fn line(rig: &Rig) -> (Option<StagedMerge>, Vec<MergeWaiting>) {
    let query = Query::MergeLine {
        repo: REPO.into(),
        into: MAIN.to_vec(),
        page: PageRequest::default(),
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::MergeLine { staged, page, .. } => (staged, page.items),
        other => panic!("{other:?}"),
    }
}

pub fn staged(rig: &Rig) -> StagedMerge {
    line(rig).0.expect("the front change is staged")
}

pub fn settle(rig: &mut Rig) {
    loop {
        rig.advance();
        let due = scheduler::Query::Due {
            height: rig.height,
            after: None,
            limit: None,
        };
        let booked = rig.sandbox.chain.query(scheduler::PROGRAM, &due);
        let scheduler::Reply::Due { entries, .. } = booked.unwrap() else {
            panic!("Due answers Due");
        };
        if entries.is_empty() {
            return;
        }
    }
}

pub fn run(rig: &mut Rig, op: &Op) -> Vec<u8> {
    let output = rig.execute(op).unwrap();
    settle(rig);
    output
}

pub fn asked(rig: &mut Rig, n: u64, head: &str) -> OpReply {
    abi::decode(&run(rig, &merge_ask(n, head))).unwrap()
}

pub fn last_left(rig: &Rig, n: u64) -> Option<MergeLeft> {
    let query = Query::MergeLeft {
        repo: REPO.into(),
        n,
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::MergeLeft { left, .. } => left,
        other => panic!("{other:?}"),
    }
}

pub fn merge_asked_at(rig: &Rig, n: u64) -> Option<u64> {
    let query = Query::MergeAskedAt {
        repo: REPO.into(),
        n,
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::MergeAskedAt(height) => height,
        other => panic!("{other:?}"),
    }
}

pub fn closed_at(rig: &Rig, n: u64) -> Option<u64> {
    let query = Query::ClosedAt {
        repo: REPO.into(),
        n,
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::ClosedAt(height) => height,
        other => panic!("{other:?}"),
    }
}

pub fn report(rig: &mut Rig, commit: &str, state: CheckState) {
    let status = Op::Status {
        repo: REPO.into(),
        commit: commit.into(),
        context: MERGE.into(),
        state,
        url: None,
    };
    rig.actor = b"talker".to_vec();
    run(rig, &status);
    rig.actor = TESTER.to_vec();
}

pub fn failed_head(head: &str) -> String {
    let head = &head[..12];
    format!("{MERGE} failed on its head {head}: push a fix, or run it again")
}

pub fn main_head(rig: &Rig) -> Option<String> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Moved { reference, new, .. } if reference == MAIN => new,
            _ => None,
        })
        .next_back()
}

pub fn left(rig: &Rig) -> Vec<(u64, String)> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Left { n, reason, .. } => Some((n, reason)),
            _ => None,
        })
        .collect()
}

pub fn staged_events(rig: &Rig) -> Vec<(u64, String)> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Staged { n, commit, .. } => Some((n, commit)),
            _ => None,
        })
        .collect()
}

pub fn merged(rig: &Rig) -> Vec<(u64, String)> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Merged { n, oid, .. } => Some((n, oid)),
            _ => None,
        })
        .collect()
}

pub fn open(rig: &mut Rig, branch: &str) {
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference(branch),
        into: MAIN.to_vec(),
        title: branch.into(),
        body: String::new(),
        reviewers: vec![Principal::Account(2)],
    })
    .unwrap();
}

pub fn let_checks_go(rig: &mut Rig) {
    let go = Op::LetChecksGo {
        after: None,
        limit: 100,
    };
    run(rig, &go);
}

pub fn told_staged(rig: &Rig) -> Vec<(u64, String)> {
    let told = rig.sandbox.told_to_checks().into_iter();
    told.filter_map(|event| match event {
        Watched::Staged { n, commit, .. } => Some((n, commit)),
        _ => None,
    })
    .collect()
}

pub fn require_of(rig: &mut Rig, account: u64) {
    rig.execute(&Op::RequireStatus {
        repo: REPO.into(),
        context: MERGE.into(),
        reporter: Principal::Account(account),
        required: true,
    })
    .unwrap();
}

pub fn reported_by(rig: &mut Rig, program: &str, commit: &str, state: CheckState) {
    let status = Op::Status {
        repo: REPO.into(),
        commit: commit.into(),
        context: MERGE.into(),
        state,
        url: None,
    };
    let origin = Origin::Program(program.into());
    rig.sandbox
        .chain
        .submit(origin, forge::PROGRAM, &status)
        .unwrap();
    settle(rig);
}

pub fn open_too_large_to_land(rig: &mut Rig) {
    let open_with_body = |body: &str| Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("feature"),
        into: MAIN.to_vec(),
        title: "Large".into(),
        body: body.into(),
        reviewers: vec![Principal::Account(2)],
    };
    let mut body = "ab".repeat(bounds().record_bytes as usize / 2);
    while rig.execute(&open_with_body(&body)).is_err() {
        body.truncate(body.len() - 8);
    }
}

pub fn main_takes(rig: &mut Rig, story: &Story, tip: &str) {
    let [from, to] = [story.root.as_str(), tip].map(|id| Oid::from_hex(Hash::Sha1, id).unwrap());
    rig.execute(&Op::Push {
        repo: REPO.into(),
        request: push_request(&[(from, to, "refs/heads/main")]),
        pack: None,
    })
    .unwrap();
}

pub fn step_out_of_fuel() -> Op {
    Op::MergeStageRefused {
        repo: REPO.into(),
        into: MAIN.to_vec(),
        refused: scheduler_role::RunRefused {
            entry: 1,
            refusal: abi::Refusal::new("exhausted", "the run ran out of fuel"),
        },
    }
}
