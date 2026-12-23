mod common;
use common::sandbox::{CHECKS, CHECKS_ACCOUNT};
use common::story::*;
use common::*;
use forge::{CheckState, MergeLeft, MergeWaiting, OpReply, Principal, StagedMerge, Watched};
use gitcore::{Hash, Oid};

const MERGE: &str = "merge";
const MAIN: &[u8] = b"refs/heads/main";

fn require_merge(rig: &mut Rig) -> Principal {
    let checker = rig.principal(b"talker");
    rig.execute(&Op::RequireStatus {
        repo: REPO.into(),
        context: MERGE.into(),
        reporter: checker.clone(),
        required: true,
    })
    .unwrap();
    checker
}

fn open_clean(rig: &mut Rig) {
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("clean"),
        into: MAIN.to_vec(),
        title: "Clean".into(),
        body: String::new(),
        reviewers: vec![Principal::Account(2)],
    })
    .unwrap();
}

fn ask(n: u64, head: &str) -> Op {
    Op::MergeAsk {
        repo: REPO.into(),
        n,
        expected_from: head.into(),
    }
}

fn squash(story: &Story) -> Op {
    Op::SquashMerge {
        repo: REPO.into(),
        into: MAIN.to_vec(),
        from: reference("feature"),
        expected_into: story.root.clone(),
        expected_from: story.feature.clone(),
        message: None,
        change: Some(1),
    }
}

fn line(rig: &Rig) -> (Option<StagedMerge>, Vec<MergeWaiting>) {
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

fn staged(rig: &Rig) -> StagedMerge {
    line(rig).0.expect("the front change is staged")
}

fn asked(rig: &mut Rig, n: u64, head: &str) -> OpReply {
    abi::decode(&rig.execute(&ask(n, head)).unwrap()).unwrap()
}

fn last_left(rig: &Rig, n: u64) -> Option<MergeLeft> {
    let query = Query::MergeLeft {
        repo: REPO.into(),
        n,
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::MergeLeft { left, .. } => left,
        other => panic!("{other:?}"),
    }
}

fn report(rig: &mut Rig, commit: &str, state: CheckState) {
    rig.actor = b"talker".to_vec();
    rig.execute(&Op::Status {
        repo: REPO.into(),
        commit: commit.into(),
        context: MERGE.into(),
        state,
        url: None,
    })
    .unwrap();
    rig.actor = TESTER.to_vec();
}

fn main_head(rig: &Rig) -> Option<String> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Moved { reference, new, .. } if reference == MAIN => new,
            _ => None,
        })
        .next_back()
}

fn left(rig: &Rig) -> Vec<(u64, String)> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Left { n, reason, .. } => Some((n, reason)),
            _ => None,
        })
        .collect()
}

fn staged_events(rig: &Rig) -> Vec<(u64, String)> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Staged { n, commit, .. } => Some((n, commit)),
            _ => None,
        })
        .collect()
}

fn merged(rig: &Rig) -> Vec<(u64, String)> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Merged { n, oid, .. } => Some((n, oid)),
            _ => None,
        })
        .collect()
}

fn oid(hex: &str) -> Oid {
    Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap()
}

#[test]
fn the_line_lands_the_staged_squash_once_the_required_status_passes() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    rig.execute(&ask(1, &story.feature)).unwrap();
    let (front, waiting) = line(&rig);
    let front = front.expect("the front change is staged");
    assert_eq!(
        (front.n, front.source.as_str(), front.base.as_str()),
        (1, story.feature.as_str(), story.root.as_str())
    );
    assert_eq!(waiting.iter().map(|w| w.n).collect::<Vec<_>>(), vec![1]);
    assert_eq!(staged_events(&rig), vec![(1, front.commit.clone())]);
    report(&mut rig, &front.commit, CheckState::Pending);
    assert_eq!(main_head(&rig), Some(story.root.clone()));
    report(&mut rig, &front.commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(front.commit.clone()));
    assert_eq!(merged(&rig), vec![(1, front.commit)]);
    assert_eq!(line(&rig), (None, Vec::new()));
}

#[test]
fn squash_and_merge_refuse_while_a_status_is_required() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    let refused = rig.refused(&squash(&story));
    assert!(refused.message.contains("MergeAsk"), "{}", refused.message);
}

#[test]
fn a_repository_requiring_no_status_lands_on_the_ask() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    rig.execute(&ask(1, &story.feature)).unwrap();
    let (_, commit) = staged_events(&rig).pop().expect("staged");
    assert_eq!(main_head(&rig), Some(commit.clone()));
    assert_eq!(merged(&rig), vec![(1, commit)]);
    assert_eq!(line(&rig), (None, Vec::new()));
}

#[test]
fn an_ask_whose_squash_conflicts_answers_left_and_the_reason_stands_until_the_source_moves() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut story = Story::pushed(&mut rig);
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("conflict"),
        into: MAIN.to_vec(),
        title: "Conflict".into(),
        body: String::new(),
        reviewers: Vec::new(),
    })
    .unwrap();
    rig.execute(&story.open("Line")).unwrap();
    let landed = asked(&mut rig, 1, &story.conflict);
    assert!(
        matches!(
            landed,
            OpReply::Merged {
                change: Some(1),
                ..
            }
        ),
        "{landed:?}"
    );
    let answer = asked(&mut rig, 2, &story.feature);
    let OpReply::Left {
        height,
        n: 2,
        reason,
    } = answer
    else {
        panic!("{answer:?}")
    };
    assert!(reason.contains("could not be built"), "{reason}");
    let stands = MergeLeft {
        into: MAIN.to_vec(),
        reason,
        height,
    };
    assert_eq!(last_left(&rig, 2), Some(stands));
    story.push_follow_up(&mut rig, "later.txt", b"later\n");
    assert_eq!(last_left(&rig, 2), None);
}

#[test]
fn an_ask_that_waits_answers_change_and_forgets_how_the_last_one_left() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    let first = asked(&mut rig, 1, &story.feature);
    assert!(matches!(first, OpReply::Change { n: 1, .. }), "{first:?}");
    let commit = staged(&rig).commit;
    report(&mut rig, &commit, CheckState::Failed);
    let left = last_left(&rig, 1).expect("it left its line");
    assert!(left.reason.starts_with("merge failed"), "{}", left.reason);
    report(&mut rig, &commit, CheckState::Pending);
    let again = asked(&mut rig, 1, &story.feature);
    assert!(matches!(again, OpReply::Change { n: 1, .. }), "{again:?}");
    assert_eq!(last_left(&rig, 1), None);
}

#[test]
fn a_failed_required_status_takes_the_change_out_and_stages_the_next() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    open_clean(&mut rig);
    require_merge(&mut rig);
    rig.execute(&ask(1, &story.feature)).unwrap();
    rig.execute(&ask(2, &story.clean)).unwrap();
    let first = staged(&rig);
    assert_eq!(first.n, 1);
    report(&mut rig, &first.commit, CheckState::Failed);
    assert_eq!(
        left(&rig),
        vec![(
            1,
            format!("merge failed on its merge commit {}", &first.commit[..12])
        )]
    );
    let next = staged(&rig);
    assert_eq!((next.n, next.base.as_str()), (2, story.root.as_str()));
    assert_eq!(main_head(&rig), Some(story.root.clone()));
    assert_eq!(
        line(&rig).1.iter().map(|w| w.n).collect::<Vec<_>>(),
        vec![2]
    );
}

#[test]
fn a_landing_stages_the_next_change_on_the_new_head() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    open_clean(&mut rig);
    require_merge(&mut rig);
    rig.execute(&ask(1, &story.feature)).unwrap();
    rig.execute(&ask(2, &story.clean)).unwrap();
    let first = staged(&rig);
    report(&mut rig, &first.commit, CheckState::Passed);
    let next = staged(&rig);
    assert_eq!((next.n, next.base.as_str()), (2, first.commit.as_str()));
    report(&mut rig, &next.commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(next.commit.clone()));
    assert_eq!(merged(&rig), vec![(1, first.commit), (2, next.commit)]);
}

#[test]
fn an_unprotected_target_a_push_moves_has_the_squash_built_again_and_the_old_one_never_lands() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    rig.execute(&ask(1, &story.feature)).unwrap();
    let old = staged(&rig);
    rig.execute(&Op::Configure {
        repo: REPO.into(),
        settings: forge::Settings {
            head: b"refs/heads/clean".to_vec(),
            ..forge::Settings::default()
        },
    })
    .unwrap();
    rig.execute(&Op::Push {
        repo: REPO.into(),
        request: push_request(&[(oid(&story.root), oid(&story.clean), "refs/heads/main")]),
        pack: None,
    })
    .unwrap();
    let again = staged(&rig);
    assert_eq!((again.n, again.base.as_str()), (1, story.clean.as_str()));
    assert_ne!(again.commit, old.commit);
    report(&mut rig, &old.commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(story.clean.clone()));
    report(&mut rig, &again.commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(again.commit.clone()));
    assert_eq!(merged(&rig), vec![(1, again.commit)]);
}

#[test]
fn a_moved_source_takes_the_change_out() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    let asked = story.feature.clone();
    rig.execute(&ask(1, &asked)).unwrap();
    let tip = story.push_follow_up(&mut rig, "later.txt", b"later\n");
    assert_eq!(
        left(&rig),
        vec![(
            1,
            format!(
                "its source moved to {}, past the head {} it was asked at",
                &tip[..12],
                &asked[..12]
            )
        )]
    );
    assert_eq!(line(&rig), (None, Vec::new()));
}

#[test]
fn a_closed_change_leaves_and_the_author_or_a_writer_takes_one_out() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    open_clean(&mut rig);
    require_merge(&mut rig);
    rig.execute(&ask(1, &story.feature)).unwrap();
    rig.execute(&ask(2, &story.clean)).unwrap();
    let leave = |n| Op::MergeLeave {
        repo: REPO.into(),
        n,
    };
    rig.actor = b"reviewer".to_vec();
    rig.refused(&leave(1));
    rig.actor = TESTER.to_vec();
    rig.execute(&leave(1)).unwrap();
    rig.refused(&leave(1));
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n: 2,
    })
    .unwrap();
    assert_eq!(
        left(&rig),
        vec![
            (1, "it was taken out of the merge line".to_owned()),
            (2, "it was closed".to_owned())
        ]
    );
    assert_eq!(line(&rig), (None, Vec::new()));
}

#[test]
fn a_change_that_closes_in_its_line_is_told_closed_before_it_is_told_left() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    rig.execute(&ask(1, &story.feature)).unwrap();
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n: 1,
    })
    .unwrap();
    let ended: Vec<&str> = rig
        .sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Closed { n: 1, .. } => Some("closed"),
            Watched::Left { n: 1, .. } => Some("left"),
            _ => None,
        })
        .collect();
    assert_eq!(ended, ["closed", "left"]);
}

#[test]
fn an_ask_names_the_source_head_and_waits_once() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    rig.refused(&ask(1, &story.root));
    rig.execute(&ask(1, &story.feature)).unwrap();
    rig.refused(&ask(1, &story.feature));
}

fn open_with_body(body: &str) -> Op {
    Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("feature"),
        into: MAIN.to_vec(),
        title: "Large".into(),
        body: body.into(),
        reviewers: vec![Principal::Account(2)],
    }
}

#[test]
fn a_refused_merge_step_takes_the_front_change_out_with_the_refusal() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let mut body = "ab".repeat(bounds().record_bytes as usize / 2);
    while rig.execute(&open_with_body(&body)).is_err() {
        body.truncate(body.len() - 8);
    }
    rig.execute(&ask(1, &story.feature)).unwrap();
    let (n, reason) = left(&rig).pop().expect("the change left its line");
    assert_eq!(n, 1);
    assert!(
        reason.starts_with("its merge step was refused: a record is at most"),
        "{reason}"
    );
    assert_eq!(main_head(&rig), Some(story.root.clone()));
    assert!(merged(&rig).is_empty());
    assert_eq!(line(&rig), (None, Vec::new()));
}

#[test]
fn only_forge_stages_its_line() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    Story::pushed(&mut rig);
    rig.refused(&Op::MergeStage {
        repo: REPO.into(),
        into: MAIN.to_vec(),
    });
}

fn push_of(old: Oid, new: Oid, reference: &str) -> Op {
    Op::Push {
        repo: REPO.into(),
        request: push_request(&[(old, new, reference)]),
        pack: None,
    }
}

fn said(report: &[u8]) -> String {
    String::from_utf8_lossy(report).into_owned()
}

#[test]
fn a_protected_branch_of_a_repository_requiring_statuses_takes_no_push() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let (root, clean) = (oid(&story.root), oid(&story.clean));
    let zero = Oid::Sha1([0; 20]);
    let checker = require_merge(&mut rig);
    let forward = said(
        &rig.execute(&push_of(root, clean, "refs/heads/main"))
            .unwrap(),
    );
    assert!(
        forward.contains("ng refs/heads/main protected branch"),
        "{forward}"
    );
    assert_eq!(main_head(&rig), Some(story.root.clone()));
    let unprotected = said(
        &rig.execute(&push_of(zero, clean, "refs/heads/side"))
            .unwrap(),
    );
    assert!(unprotected.contains("ok refs/heads/side"), "{unprotected}");
    rig.execute(&Op::Protect {
        repo: REPO.into(),
        branch: b"refs/heads/side".to_vec(),
        protected: true,
    })
    .unwrap();
    let deleted = said(
        &rig.execute(&push_of(clean, zero, "refs/heads/side"))
            .unwrap(),
    );
    assert!(
        deleted.contains("ng refs/heads/side protected branch"),
        "{deleted}"
    );
    rig.execute(&Op::RequireStatus {
        repo: REPO.into(),
        context: MERGE.into(),
        reporter: checker,
        required: false,
    })
    .unwrap();
    let freed = said(
        &rig.execute(&push_of(root, clean, "refs/heads/main"))
            .unwrap(),
    );
    assert!(freed.contains("ok refs/heads/main"), "{freed}");
    assert_eq!(main_head(&rig), Some(story.clean.clone()));
}

#[test]
fn a_superseded_required_status_takes_the_change_out_and_never_lands() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    rig.execute(&ask(1, &story.feature)).unwrap();
    let front = staged(&rig);
    let superseded = CheckState::Superseded {
        by: Some(story.feature.clone()),
    };
    report(&mut rig, &front.commit, superseded);
    assert_eq!(
        left(&rig),
        vec![(
            1,
            format!(
                "merge superseded on its merge commit {}",
                &front.commit[..12]
            )
        )]
    );
    assert_eq!(main_head(&rig), Some(story.root.clone()));
    assert!(merged(&rig).is_empty());
}

fn with_checks() -> (Rig, Story) {
    let mut rig = Rig::start_on(MemorySandbox::with_checks(), bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Teach")).unwrap();
    (rig, story)
}

fn require_of(rig: &mut Rig, account: u64) {
    rig.execute(&Op::RequireStatus {
        repo: REPO.into(),
        context: MERGE.into(),
        reporter: Principal::Account(account),
        required: true,
    })
    .unwrap();
}

fn let_checks_go(rig: &mut Rig) {
    rig.execute(&Op::LetChecksGo {
        after: None,
        limit: 100,
    })
    .unwrap();
}

fn told_staged(rig: &Rig) -> Vec<(u64, String)> {
    let told = rig.sandbox.told_to_checks().into_iter();
    told.filter_map(|event| match event {
        Watched::Staged { n, commit, .. } => Some((n, commit)),
        _ => None,
    })
    .collect()
}

#[test]
fn a_squash_ci_refuses_takes_its_change_out_in_cis_words() {
    let (mut rig, story) = with_checks();
    require_of(&mut rig, CHECKS_ACCOUNT);
    rig.sandbox.checks_refuse_change(1);

    asked(&mut rig, 1, &story.feature);

    let left = last_left(&rig, 1).expect("nothing would ever have reported on its squash");
    let said = format!("ci, whose statuses {REPO} requires, refused its merge commit ");
    assert!(left.reason.starts_with(&said), "{}", left.reason);
    assert!(
        left.reason.ends_with(": it runs no checks here"),
        "{}",
        left.reason
    );
    assert_eq!(line(&rig), (None, Vec::new()));
}

#[test]
fn a_squash_ci_refuses_that_waits_for_another_reporter_stays_and_lands() {
    let (mut rig, story) = with_checks();
    require_merge(&mut rig);
    rig.sandbox.checks_refuse_change(1);

    asked(&mut rig, 1, &story.feature);

    let commit = staged(&rig).commit;
    report(&mut rig, &commit, CheckState::Passed);
    assert_eq!(last_left(&rig, 1), None);
    assert_eq!(main_head(&rig), Some(commit));
}

const FORGE_ACCOUNT: u64 = 900;

fn reported_by(rig: &Rig, program: &str, commit: &str, state: CheckState) {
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
}

#[test]
fn a_status_required_of_forge_itself_is_the_word_of_the_program_in_the_ci_role() {
    let (mut rig, story) = with_checks();
    require_of(&mut rig, FORGE_ACCOUNT);
    let query = Query::StatusRequired {
        repo: REPO.into(),
        page: PageRequest::default(),
    };
    match rig.sandbox.chain.query(forge::PROGRAM, &query).unwrap() {
        Reply::StatusRequired { page, .. } => {
            let of_ci = (MERGE.into(), Principal::Account(CHECKS_ACCOUNT));
            assert_eq!(page.items, [of_ci]);
        }
        other => panic!("{other:?}"),
    }

    asked(&mut rig, 1, &story.feature);
    let commit = staged(&rig).commit;
    reported_by(&rig, forge::PROGRAM, &commit, CheckState::Passed);
    assert_eq!(staged(&rig).commit, commit);
    reported_by(&rig, CHECKS, &commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(commit));
}

#[test]
fn a_status_required_of_forge_itself_where_nothing_runs_checks_takes_the_change_out() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Teach")).unwrap();
    require_of(&mut rig, FORGE_ACCOUNT);

    asked(&mut rig, 1, &story.feature);
    let left = last_left(&rig, 1).expect("nobody would ever report on its squash");
    let said = format!("{MERGE} is required of the program that runs this network's checks");
    assert!(left.reason.starts_with(&said), "{}", left.reason);
    assert_eq!(line(&rig), (None, Vec::new()));
}

#[test]
fn a_program_that_takes_the_role_is_told_the_squash_that_waits_for_its_first_word() {
    let (mut rig, story) = with_checks();
    require_of(&mut rig, FORGE_ACCOUNT);
    asked(&mut rig, 1, &story.feature);
    let commit = staged(&rig).commit;
    reported_by(&rig, forge::PROGRAM, &commit, CheckState::Pending);

    let_checks_go(&mut rig);

    let told_twice = vec![(1, commit.clone()), (1, commit.clone())];
    assert_eq!(told_staged(&rig), told_twice);
    assert_eq!(staged(&rig).commit, commit);
    assert_eq!(staged_events(&rig), [(1, commit.clone())]);

    reported_by(&rig, CHECKS, &commit, CheckState::Pending);
    let_checks_go(&mut rig);
    assert_eq!(told_staged(&rig), told_twice);
}

#[test]
fn a_program_that_takes_the_role_and_refuses_what_waits_frees_the_line_for_the_one_behind() {
    let (mut rig, story) = with_checks();
    open_clean(&mut rig);
    require_of(&mut rig, FORGE_ACCOUNT);
    asked(&mut rig, 1, &story.feature);
    asked(&mut rig, 2, &story.clean);
    assert_eq!(staged(&rig).n, 1);
    rig.sandbox.checks_refuse_change(1);

    let_checks_go(&mut rig);

    let left = last_left(&rig, 1).expect("the program it waited for checks nothing");
    assert!(
        left.reason.ends_with(": it runs no checks here"),
        "{}",
        left.reason
    );
    let next = staged(&rig);
    assert_eq!(next.n, 2);
    assert_eq!(told_staged(&rig).last(), Some(&(2, next.commit.clone())));
    reported_by(&rig, CHECKS, &next.commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(next.commit));
}
