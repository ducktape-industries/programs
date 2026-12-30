use crate::common;
use common::line::*;
use common::sandbox::{CHECKS, CHECKS_ACCOUNT};
use common::story::*;
use common::*;
use forge::tool::{ChangesArgs, ToolQuery};
use forge::{CheckState, MergeLeft, MergeWay, OpReply, Principal, Watched};
use gitcore::{Hash, Oid};
use subscriptions_trait::Announced;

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

fn oid(hex: &str) -> Oid {
    Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap()
}

#[test]
fn the_line_lands_the_staged_squash_once_the_required_status_passes() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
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
fn a_change_keeps_the_height_its_merge_was_asked_at_however_long_the_line_takes() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    assert_eq!(merge_asked_at(&rig, 1), None);
    require_merge(&mut rig);
    let answer = asked(&mut rig, 1, &story.feature);
    let OpReply::Change { height, n: 1 } = answer else {
        panic!("{answer:?}")
    };
    rig.height += 40;
    let commit = staged(&rig).commit;
    report(&mut rig, &commit, CheckState::Passed);
    assert_eq!(merged(&rig), vec![(1, commit)]);
    assert_eq!(merge_asked_at(&rig, 1), Some(height));
}

#[test]
fn a_change_keeps_the_height_it_was_closed_at() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    assert_eq!(closed_at(&rig, 1), None);
    let close = Op::ChangeClose {
        repo: REPO.into(),
        n: 1,
    };
    let answer = abi::decode(&run(&mut rig, &close)).unwrap();
    let OpReply::Change { height, n: 1 } = answer else {
        panic!("{answer:?}")
    };
    rig.height += 40;
    assert_eq!(closed_at(&rig, 1), Some(height));
}

#[test]
fn a_merge_that_waits_in_no_line_was_asked_at_the_height_it_landed_at() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    let answer = abi::decode(&run(&mut rig, &squash(&story))).unwrap();
    let OpReply::Merged { height, .. } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(merge_asked_at(&rig, 1), Some(height));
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
fn a_change_that_needs_a_status_stands_to_merge_by_the_ask_until_it_waits_in_the_line() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    let by_the_ask = MergeWay::MergeAsk {
        expected_from: story.feature.clone(),
    };
    assert_eq!(merge_standing(&rig, 1).way, by_the_ask);
    rig.execute(&merge_ask(1, &story.feature)).unwrap();
    assert_eq!(merge_standing(&rig, 1).way, MergeWay::Waiting);
    let commit = staged(&rig).commit;
    report(&mut rig, &commit, CheckState::Failed);
    let standing = merge_standing(&rig, 1);
    assert_eq!(standing.way, by_the_ask);
    assert!(standing.left.is_some(), "it says why it left");
    assert_eq!(standing.left, last_left(&rig, 1));
}

#[test]
fn a_repository_requiring_no_status_lands_on_the_ask() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    asked(&mut rig, 1, &story.feature);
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
    let said = rig.sandbox.announced();
    let said = said.iter().rfind(|said| said.kind == "left").unwrap();
    let flags = (said.settles, said.asks, said.closed);
    assert_eq!(flags, (false, true, false), "the change is still open");
    report(&mut rig, &commit, CheckState::Pending);
    let again = asked(&mut rig, 1, &story.feature);
    assert!(matches!(again, OpReply::Change { n: 1, .. }), "{again:?}");
    assert_eq!(last_left(&rig, 1), None);
}

#[test]
fn each_ask_that_enters_the_line_is_announced_and_one_that_waits_already_is_not() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    let asks = |rig: &Rig| -> Vec<Announced> {
        let said = rig.sandbox.announced().into_iter();
        said.filter(|said| said.kind == "merge_asked").collect()
    };
    asked(&mut rig, 1, &story.feature);
    asked(&mut rig, 1, &story.feature);
    let said = asks(&rig);
    let [once] = said.as_slice() else {
        panic!("{said:?}");
    };
    let change = ducklink::path(forge::PROGRAM, &[REPO, "change", "1"]).unwrap();
    assert_eq!(once.addresses, [change]);
    assert_eq!(once.by, rig.principal(TESTER).account());
    let calls_nobody = !once.settles && !once.asks && !once.closed;
    assert!(calls_nobody, "it only begins to wait");
    let commit = staged(&rig).commit;
    report(&mut rig, &commit, CheckState::Failed);
    report(&mut rig, &story.feature, CheckState::Failed);
    rig.refused(&merge_ask(1, &story.feature));
    assert_eq!(asks(&rig).len(), 1, "a refused ask enters no line");
    report(&mut rig, &story.feature, CheckState::Pending);
    report(&mut rig, &commit, CheckState::Pending);
    asked(&mut rig, 1, &story.feature);
    assert_eq!(asks(&rig).len(), 2, "it had left, and waits anew");
}

#[test]
fn a_failed_required_status_takes_the_change_out_and_stages_the_next() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    open(&mut rig, "clean");
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
    asked(&mut rig, 2, &story.clean);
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
    open(&mut rig, "clean");
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
    asked(&mut rig, 2, &story.clean);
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
    asked(&mut rig, 1, &story.feature);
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
    settle(&mut rig);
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
    let head = story.feature.clone();
    asked(&mut rig, 1, &head);
    let tip = story.push_follow_up(&mut rig, "later.txt", b"later\n");
    settle(&mut rig);
    assert_eq!(
        left(&rig),
        vec![(
            1,
            format!(
                "its source moved to {}, past the head {} it was asked at: once that is approved, ask again and it has its turn back",
                &tip[..12],
                &head[..12]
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
    open(&mut rig, "clean");
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
    asked(&mut rig, 2, &story.clean);
    let leave = |n| Op::MergeLeave {
        repo: REPO.into(),
        n,
    };
    rig.actor = b"reviewer".to_vec();
    rig.refused(&leave(1));
    rig.actor = TESTER.to_vec();
    rig.execute(&leave(1)).unwrap();
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n: 2,
    })
    .unwrap();
    assert_eq!(
        left(&rig),
        vec![
            (1, "account 1 took it out of the merge line".to_owned()),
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
    asked(&mut rig, 1, &story.feature);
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
    rig.refused(&merge_ask(1, &story.root));
    asked(&mut rig, 1, &story.feature);
    let place = line(&rig);
    asked(&mut rig, 1, &story.feature);
    assert_eq!(line(&rig), place);
}

#[test]
fn a_change_whose_head_failed_a_required_check_enters_no_line_until_that_check_passes() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    report(&mut rig, &story.feature, CheckState::Failed);

    let why = failed_head(&story.feature);
    assert_eq!(merge_blocked(&rig, 1), why);
    let refused = rig.refused(&merge_ask(1, &story.feature));
    assert!(refused.message.ends_with(&why), "{}", refused.message);
    assert_eq!(line(&rig), (None, Vec::new()));

    report(&mut rig, &story.feature, CheckState::Passed);
    asked(&mut rig, 1, &story.feature);
    assert_eq!(staged(&rig).source, story.feature);
}

#[test]
fn a_head_no_required_reporter_failed_holds_its_change_back_from_no_line() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    let by_the_ask = MergeWay::MergeAsk {
        expected_from: story.feature.clone(),
    };
    let from_anyone_else = Op::Status {
        repo: REPO.into(),
        commit: story.feature.clone(),
        context: MERGE.into(),
        state: CheckState::Failed,
        url: None,
    };
    rig.execute(&from_anyone_else).unwrap();
    assert_eq!(merge_standing(&rig, 1).way, by_the_ask);
    for state in [
        CheckState::Pending,
        CheckState::Errored,
        CheckState::Superseded { by: None },
    ] {
        report(&mut rig, &story.feature, state);
        assert_eq!(merge_standing(&rig, 1).way, by_the_ask);
    }
    asked(&mut rig, 1, &story.feature);
    assert_eq!(staged(&rig).source, story.feature);
}

#[test]
fn a_refused_merge_step_takes_the_front_change_out_with_the_refusal() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    open_too_large_to_land(&mut rig);
    asked(&mut rig, 1, &story.feature);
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
    let step = Op::MergeStage {
        repo: REPO.into(),
        into: MAIN.to_vec(),
    };
    assert_eq!(rig.refused(&step).code, code::UNAUTHORIZED);
}

#[test]
fn only_the_scheduler_says_that_a_step_was_refused() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
    let refused = rig.refused(&step_out_of_fuel());
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(staged(&rig).n, 1);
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

const ASKED_OF_A_MERGE: [fn(&mut Rig, bool); 2] = [asks_a_status, asks_a_review];

#[track_caller]
fn pushed(rig: &mut Rig, old: Oid, new: Oid, reference: &str) -> String {
    said(&rig.execute(&push_of(old, new, reference)).unwrap())
}

#[test]
fn a_protected_branch_takes_no_push_where_a_merge_needs_a_status_or_a_review() {
    for asks in ASKED_OF_A_MERGE {
        let mut rig = Rig::start(bounds(), HashKind::Sha1);
        let story = Story::pushed(&mut rig);
        let (root, clean) = (oid(&story.root), oid(&story.clean));
        let zero = Oid::Sha1([0; 20]);
        asks(&mut rig, true);
        let forward = pushed(&mut rig, root, clean, "refs/heads/main");
        assert!(
            forward.contains("ng refs/heads/main protected branch"),
            "{forward}"
        );
        assert_eq!(main_head(&rig), Some(story.root.clone()));
        let unprotected = pushed(&mut rig, zero, clean, "refs/heads/side");
        assert!(unprotected.contains("ok refs/heads/side"), "{unprotected}");
        rig.execute(&Op::Protect {
            repo: REPO.into(),
            branch: b"refs/heads/side".to_vec(),
            protected: true,
        })
        .unwrap();
        let deleted = pushed(&mut rig, clean, zero, "refs/heads/side");
        assert!(
            deleted.contains("ng refs/heads/side protected branch"),
            "{deleted}"
        );
        asks(&mut rig, false);
        let freed = pushed(&mut rig, root, clean, "refs/heads/main");
        assert!(freed.contains("ok refs/heads/main"), "{freed}");
        assert_eq!(main_head(&rig), Some(story.clean.clone()));
    }
}

#[test]
fn a_protected_branch_that_is_not_there_yet_takes_its_first_push() {
    for asks in ASKED_OF_A_MERGE {
        let mut rig = Rig::start(bounds(), HashKind::Sha1);
        asks(&mut rig, true);
        let story = Story::pushed(&mut rig);
        assert_eq!(main_head(&rig), Some(story.root.clone()));
        let (root, clean) = (oid(&story.root), oid(&story.clean));
        let second = pushed(&mut rig, root, clean, "refs/heads/main");
        assert!(
            second.contains("ng refs/heads/main protected branch"),
            "{second}"
        );
    }
}

#[test]
fn a_superseded_required_status_takes_the_change_out_and_never_lands() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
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
    reported_by(&mut rig, forge::PROGRAM, &commit, CheckState::Passed);
    assert_eq!(staged(&rig).commit, commit);
    reported_by(&mut rig, CHECKS, &commit, CheckState::Passed);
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
    reported_by(&mut rig, forge::PROGRAM, &commit, CheckState::Pending);

    let_checks_go(&mut rig);

    let told_twice = vec![(1, commit.clone()), (1, commit.clone())];
    assert_eq!(told_staged(&rig), told_twice);
    assert_eq!(staged(&rig).commit, commit);
    assert_eq!(staged_events(&rig), [(1, commit.clone())]);

    reported_by(&mut rig, CHECKS, &commit, CheckState::Pending);
    let_checks_go(&mut rig);
    assert_eq!(told_staged(&rig), told_twice);
}

#[test]
fn a_program_that_takes_the_role_and_refuses_what_waits_frees_the_line_for_the_one_behind() {
    let (mut rig, story) = with_checks();
    open(&mut rig, "clean");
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
    reported_by(&mut rig, CHECKS, &next.commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(next.commit));
}

#[test]
fn the_changes_tool_says_which_wait_their_turn_to_merge() {
    let (mut rig, story) = with_checks();
    open(&mut rig, "clean");
    require_of(&mut rig, FORGE_ACCOUNT);
    asked(&mut rig, 1, &story.feature);

    let every = Query::Tool(ToolQuery::Changes(ChangesArgs {
        repo: REPO.into(),
        state: Some("open".into()),
        cursor: None,
    }));
    let Reply::Tool { json, .. } = abi::decode(&rig.query(&every).unwrap()).unwrap() else {
        panic!("a tool answers its text")
    };
    let said: serde_json::Value = serde_json::from_str(&json).unwrap();
    let changes = said["changes"].as_array().unwrap().iter();
    let mut waits: Vec<_> = changes
        .map(|change| (change["number"].as_u64(), change["in_merge_line"].as_bool()))
        .collect();
    waits.sort_unstable();
    assert_eq!(waits, [(Some(1), Some(true)), (Some(2), Some(false))]);
}

fn open_from(rig: &mut Rig, branches: [&str; 2]) {
    for branch in branches {
        open(rig, branch);
    }
}

#[test]
fn a_change_its_target_conflicts_with_leaves_as_it_is_asked_behind_another() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    main_takes(&mut rig, &story, &story.conflict);
    open_from(&mut rig, ["clean", "feature"]);
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.clean);
    let answer = asked(&mut rig, 2, &story.feature);
    let OpReply::Left { n: 2, reason, .. } = answer else {
        panic!("{answer:?}")
    };
    assert!(reason.contains("could not be built"), "{reason}");
    let (front, waiting) = line(&rig);
    assert_eq!(front.map(|front| front.n), Some(1));
    assert_eq!(waiting.iter().map(|w| w.n).collect::<Vec<_>>(), [1]);
}

#[test]
fn a_change_waits_behind_one_that_settles_its_conflict_with_the_target() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut story = Story::pushed(&mut rig);
    main_takes(&mut rig, &story, &story.conflict);
    let (feature, main) = (story.feature.clone(), story.conflict.clone());
    let upper = story.push_branch(&mut rig, "upper", &feature, "upper.txt", b"upper\n");
    let settled = story.push_settled(&mut rig, &main);
    open_from(&mut rig, ["feature", "upper"]);
    require_merge(&mut rig);
    asked(&mut rig, 1, &settled);
    let answer = asked(&mut rig, 2, &upper);
    assert!(matches!(answer, OpReply::Change { n: 2, .. }), "{answer:?}");
    let first = staged(&rig).commit;
    report(&mut rig, &first, CheckState::Passed);
    assert_eq!(merged(&rig), [(1, first)]);
    assert_eq!(staged(&rig).n, 2);
}

#[test]
fn a_change_in_its_line_goes_into_no_other_branch_until_it_is_out() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Line")).unwrap();
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
    let retarget = Op::ChangeRetarget {
        repo: REPO.into(),
        n: 1,
        into: b"refs/heads/clean".to_vec(),
    };
    let refused = rig.refused(&retarget);
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("MergeLeave"), "{refused:?}");
}
