//! A merge line that tests several of its changes at once: each squash stands on the last one in
//! front of it that may still land, and only the front change lands or leaves by its test.
use crate::common;
use common::line::*;
use common::sandbox::{CHECKS, CHECKS_ACCOUNT};
use common::story::*;
use common::*;
use forge::{CheckState, MergeTested, OpReply, StagedMerge};

fn set_depth(depth: u64) -> Op {
    Op::SetMergeDepth {
        repo: REPO.into(),
        depth,
    }
}

fn depth_and_tested(rig: &Rig) -> (u64, Vec<MergeTested>) {
    let query = Query::MergeTested {
        repo: REPO.into(),
        into: MAIN.to_vec(),
        page: PageRequest::default(),
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::MergeTested { depth, page, .. } => {
            let rows = page.items.iter();
            let tested = rows.map(|row| row.read().expect("this code wrote it"));
            (depth, tested.collect())
        }
        other => panic!("{other:?}"),
    }
}

fn squashes(rig: &Rig) -> Vec<StagedMerge> {
    let tested = depth_and_tested(rig).1;
    let staged = tested.iter().filter_map(MergeTested::staged);
    staged.cloned().collect()
}

fn numbers(squashes: &[StagedMerge]) -> Vec<u64> {
    squashes.iter().map(|squash| squash.n).collect()
}

#[track_caller]
fn stacked_on(rig: &Rig, head: &str) -> Vec<StagedMerge> {
    let squashes = squashes(rig);
    let mut in_front = head;
    for squash in &squashes {
        assert_eq!(squash.base, in_front, "change {}", squash.n);
        in_front = &squash.commit;
    }
    squashes
}

fn opened(mut rig: Rig) -> (Rig, Story, [String; 4]) {
    let mut story = Story::pushed(&mut rig);
    let root = story.root.clone();
    let third = story.push_branch(&mut rig, "third", &root, "third.txt", b"third\n");
    let fourth = story.push_branch(&mut rig, "fourth", &root, "z-fourth.txt", b"fourth\n");
    for branch in ["clean", "feature", "third", "fourth"] {
        open(&mut rig, branch);
    }
    let heads = [story.clean.clone(), story.feature.clone(), third, fourth];
    (rig, story, heads)
}

fn four_open() -> (Rig, Story, [String; 4]) {
    let (mut rig, story, heads) = opened(Rig::start(bounds(), HashKind::Sha1));
    require_merge(&mut rig);
    (rig, story, heads)
}

fn in_line(depth: u64, asks: usize) -> (Rig, Story) {
    let (mut rig, story, heads) = four_open();
    run(&mut rig, &set_depth(depth));
    for (n, head) in (1..).zip(&heads[..asks]) {
        asked(&mut rig, n, head);
    }
    (rig, story)
}

#[test]
fn as_many_changes_as_the_depth_are_tested_each_on_the_squash_in_front_of_it() {
    let (rig, story) = in_line(3, 4);
    let squashes = stacked_on(&rig, &story.root);
    assert_eq!(numbers(&squashes), [1, 2, 3]);
    let (front, waiting) = line(&rig);
    assert_eq!(front.as_ref(), squashes.first());
    assert_eq!(waiting.len(), 4);
    let told = squashes.into_iter().map(|squash| (squash.n, squash.commit));
    assert_eq!(staged_events(&rig), told.collect::<Vec<_>>());
}

#[test]
fn a_landing_keeps_every_test_behind_it_and_brings_the_next_change_in() {
    let (mut rig, _) = in_line(3, 4);
    let before = squashes(&rig);

    report(&mut rig, &before[0].commit, CheckState::Passed);

    assert_eq!(main_head(&rig), Some(before[0].commit.clone()));
    let after = stacked_on(&rig, &before[0].commit);
    assert_eq!(numbers(&after), [2, 3, 4]);
    assert_eq!(after[..2], before[1..]);
}

#[test]
fn changes_that_passed_before_their_turn_land_in_order_the_moment_the_front_does() {
    let (mut rig, story) = in_line(3, 3);
    let squashes = squashes(&rig);
    report(&mut rig, &squashes[2].commit, CheckState::Passed);
    report(&mut rig, &squashes[1].commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(story.root.clone()));

    report(&mut rig, &squashes[0].commit, CheckState::Passed);

    assert_eq!(main_head(&rig), Some(squashes[2].commit.clone()));
    let landed = squashes.into_iter().map(|squash| (squash.n, squash.commit));
    assert_eq!(merged(&rig), landed.collect::<Vec<_>>());
    assert_eq!(line(&rig), (None, Vec::new()));
    assert!(depth_and_tested(&rig).1.is_empty());
}

#[test]
fn a_front_change_that_fails_leaves_and_those_behind_are_tested_again_without_it() {
    let (mut rig, story) = in_line(3, 4);
    let before = squashes(&rig);

    report(&mut rig, &before[0].commit, CheckState::Failed);

    let reason = format!("merge failed on its merge commit {}", short(&before[0]));
    assert_eq!(left(&rig), [(1, reason)]);
    let after = stacked_on(&rig, &story.root);
    assert_eq!(numbers(&after), [2, 3, 4]);
    report(&mut rig, &before[1].commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(story.root));
    assert_eq!(squashes(&rig), after);
}

fn short(squash: &StagedMerge) -> &str {
    &squash.commit[..12]
}

#[test]
fn a_change_that_fails_behind_the_front_leaves_only_once_it_is_the_front() {
    let (mut rig, _) = in_line(3, 3);
    let before = squashes(&rig);
    report(&mut rig, &before[1].commit, CheckState::Failed);
    assert!(left(&rig).is_empty());
    let [front, failed, third] = &squashes(&rig)[..] else {
        panic!("three changes are tested");
    };
    assert_eq!([front, failed], [&before[0], &before[1]]);
    assert_eq!((third.n, &third.base), (3, &front.commit));

    report(&mut rig, &front.commit, CheckState::Passed);

    let reason = format!("merge failed on its merge commit {}", short(failed));
    assert_eq!(left(&rig), [(2, reason)]);
    assert_eq!(squashes(&rig), std::slice::from_ref(third));
}

#[test]
fn a_change_that_fails_behind_the_front_gives_its_turn_to_the_next_and_none_waits_for_it() {
    let (mut rig, _) = in_line(3, 4);
    let before = squashes(&rig);
    assert_eq!(numbers(&before), [1, 2, 3]);

    report(&mut rig, &before[1].commit, CheckState::Failed);

    let [front, _, third, fourth] = &squashes(&rig)[..] else {
        panic!("the fourth change has its turn");
    };
    assert_eq!((third.n, &third.base), (3, &front.commit));
    assert_eq!((fourth.n, &fourth.base), (4, &third.commit));
    report(&mut rig, &third.commit, CheckState::Passed);
    report(&mut rig, &fourth.commit, CheckState::Passed);

    report(&mut rig, &front.commit, CheckState::Passed);

    assert_eq!(main_head(&rig), Some(fourth.commit.clone()));
    let gone = left(&rig).into_iter().map(|(n, _)| n);
    assert_eq!(gone.collect::<Vec<_>>(), [2]);
}

#[test]
fn a_change_that_passes_behind_the_front_gives_its_turn_to_the_next() {
    let (mut rig, story) = in_line(2, 4);
    let before = squashes(&rig);
    assert_eq!(numbers(&before), [1, 2]);

    report(&mut rig, &before[1].commit, CheckState::Passed);

    let after = stacked_on(&rig, &story.root);
    assert_eq!(numbers(&after), [1, 2, 3]);
    assert_eq!(after[..2], before);
    report(&mut rig, &before[0].commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(before[1].commit.clone()));
    assert_eq!(numbers(&stacked_on(&rig, &before[1].commit)), [3, 4]);
}

#[test]
fn a_front_change_that_fails_has_every_change_that_had_its_turn_tested_again() {
    let (mut rig, story) = in_line(2, 4);
    for failed in [1, 2] {
        let commit = squashes(&rig)[failed].commit.clone();
        report(&mut rig, &commit, CheckState::Failed);
    }
    let before = squashes(&rig);
    assert_eq!(numbers(&before), [1, 2, 3, 4]);
    assert_eq!(before[3].base, before[0].commit);

    report(&mut rig, &before[0].commit, CheckState::Failed);

    let after = stacked_on(&rig, &story.root);
    assert_eq!(numbers(&after), [2, 3, 4]);
}

#[test]
fn a_change_that_failed_behind_one_that_fails_too_is_tested_again_without_it() {
    let (mut rig, story) = in_line(3, 3);
    let before = squashes(&rig);
    report(&mut rig, &before[1].commit, CheckState::Failed);

    report(&mut rig, &before[0].commit, CheckState::Failed);

    let gone = left(&rig).into_iter().map(|(n, _)| n);
    assert_eq!(gone.collect::<Vec<_>>(), [1]);
    let after = stacked_on(&rig, &story.root);
    assert_eq!(numbers(&after), [2, 3]);
    report(&mut rig, &after[0].commit, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(after[0].commit.clone()));
}

#[test]
fn a_change_whose_head_fails_while_it_waits_leaves_before_its_squash_is_built() {
    let (mut rig, story) = in_line(1, 3);
    let front = staged(&rig);
    report(&mut rig, &story.feature, CheckState::Failed);
    assert!(left(&rig).is_empty());

    report(&mut rig, &front.commit, CheckState::Passed);

    assert_eq!(left(&rig), [(2, failed_head(&story.feature))]);
    assert_eq!(numbers(&stacked_on(&rig, &front.commit)), [3]);
    let told = staged_events(&rig).into_iter().map(|(n, _)| n);
    assert_eq!(told.collect::<Vec<_>>(), [1, 3]);
}

#[test]
fn a_change_whose_head_fails_while_it_is_tested_keeps_that_test_and_gets_no_other() {
    let (mut rig, story) = in_line(3, 3);
    let before = squashes(&rig);
    report(&mut rig, &story.feature, CheckState::Failed);
    assert!(left(&rig).is_empty());
    assert_eq!(squashes(&rig), before);

    report(&mut rig, &before[0].commit, CheckState::Failed);

    let front = format!("merge failed on its merge commit {}", short(&before[0]));
    let second = failed_head(&story.feature);
    assert_eq!(left(&rig), [(1, front), (2, second)]);
    assert_eq!(numbers(&stacked_on(&rig, &story.root)), [3]);
}

#[test]
fn a_change_taken_out_of_the_middle_has_only_those_behind_it_tested_again() {
    let ways_out: [fn(&mut Rig, &mut Story); 3] = [
        |rig, story| {
            story.push_follow_up(rig, "z-more.txt", b"more\n");
        },
        |rig, _| {
            let leave = Op::MergeLeave {
                repo: REPO.into(),
                n: 2,
            };
            rig.execute(&leave).unwrap();
        },
        |rig, _| {
            let close = Op::ChangeClose {
                repo: REPO.into(),
                n: 2,
            };
            rig.execute(&close).unwrap();
        },
    ];
    for way_out in ways_out {
        let (mut rig, mut story) = in_line(3, 4);
        let before = squashes(&rig);

        way_out(&mut rig, &mut story);
        settle(&mut rig);

        let after = stacked_on(&rig, &story.root);
        assert_eq!(numbers(&after), [1, 3, 4]);
        assert_eq!(after[0], before[0]);
    }
}

#[test]
fn a_target_a_push_moves_has_the_whole_line_tested_again_and_no_old_squash_lands() {
    let (mut rig, story, heads) = four_open();
    run(&mut rig, &set_depth(3));
    asked(&mut rig, 2, &heads[1]);
    asked(&mut rig, 3, &heads[2]);
    let before = squashes(&rig);
    let main_unprotected = Op::Configure {
        repo: REPO.into(),
        settings: Settings {
            head: b"refs/heads/clean".to_vec(),
            ..Settings::default()
        },
    };
    run(&mut rig, &main_unprotected);

    story.push_main_to_clean(&mut rig);
    settle(&mut rig);

    let after = stacked_on(&rig, &story.clean);
    assert_eq!(numbers(&after), [2, 3]);
    for old in &before {
        report(&mut rig, &old.commit, CheckState::Passed);
    }
    assert_eq!(main_head(&rig), Some(story.clean));
    assert_eq!(squashes(&rig), after);
    for new in &after {
        report(&mut rig, &new.commit, CheckState::Passed);
    }
    assert_eq!(main_head(&rig), Some(after[1].commit.clone()));
}

fn with_a_conflict_in_the_middle() -> (Rig, Story) {
    let (mut rig, story, heads) = four_open();
    open(&mut rig, "conflict");
    run(&mut rig, &set_depth(2));
    for (n, head) in [(2, &heads[1]), (5, &story.conflict), (3, &heads[2])] {
        asked(&mut rig, n, head);
    }
    (rig, story)
}

#[test]
fn a_change_that_conflicts_with_the_front_waits_and_those_behind_are_tested_without_it() {
    let (mut rig, _) = with_a_conflict_in_the_middle();
    let tested = depth_and_tested(&rig).1;
    let [
        MergeTested::Staged(front),
        MergeTested::Refused(conflict),
        MergeTested::Staged(behind),
    ] = &tested[..]
    else {
        panic!("{tested:?}");
    };
    assert_eq!((conflict.n, &conflict.base), (5, &front.commit));
    let why = &conflict.reason;
    assert!(why.contains("could not be built"), "{why}");
    assert_eq!((behind.n, &behind.base), (3, &front.commit));
    assert!(left(&rig).is_empty());

    report(&mut rig, &front.commit, CheckState::Passed);

    assert_eq!(left(&rig), [(5, conflict.reason.clone())]);
    assert_eq!(squashes(&rig), std::slice::from_ref(behind));
}

#[test]
fn a_change_that_conflicts_with_one_that_leaves_is_tested_without_it() {
    let (mut rig, story) = with_a_conflict_in_the_middle();
    let front = staged(&rig);

    report(&mut rig, &front.commit, CheckState::Failed);

    let after = stacked_on(&rig, &story.root);
    assert_eq!(numbers(&after), [5, 3]);
}

fn two_at_once_on_a_main_that_conflicts_with_feature() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    main_takes(&mut rig, &story, &story.conflict);
    require_merge(&mut rig);
    run(&mut rig, &set_depth(2));
    (rig, story)
}

#[test]
fn a_change_its_target_conflicts_with_leaves_as_it_is_asked_when_its_turn_has_come() {
    let (mut rig, story) = two_at_once_on_a_main_that_conflicts_with_feature();
    open(&mut rig, "clean");
    open(&mut rig, "feature");
    asked(&mut rig, 1, &story.clean);
    let before = squashes(&rig);

    let answer = asked(&mut rig, 2, &story.feature);

    assert!(matches!(answer, OpReply::Left { n: 2, .. }), "{answer:?}");
    assert_eq!(numbers(&before), [1]);
    assert_eq!(squashes(&rig), before);
}

#[test]
fn a_change_is_tested_behind_one_that_makes_the_edit_its_target_conflicts_with() {
    let (mut rig, mut story) = two_at_once_on_a_main_that_conflicts_with_feature();
    let (main, feature) = (story.conflict.clone(), story.feature.clone());
    let same_edit = story.push_branch_with_the_files_of(&mut rig, "same-edit", &main, &feature);
    let upper = story.push_branch(&mut rig, "upper", &feature, "z-upper.txt", b"upper\n");
    open(&mut rig, "same-edit");
    open(&mut rig, "upper");

    asked(&mut rig, 1, &same_edit);
    asked(&mut rig, 2, &upper);

    assert_eq!(numbers(&stacked_on(&rig, &main)), [1, 2]);
    assert!(left(&rig).is_empty());
}

#[test]
fn two_asks_in_one_block_are_both_tested() {
    let (mut rig, story, heads) = four_open();
    run(&mut rig, &set_depth(3));
    rig.advance();
    for (n, head) in (1..).zip(&heads[..2]) {
        let origin = Origin::Signed(TESTER.to_vec());
        let ask = merge_ask(n, head);
        rig.sandbox.frame(origin, rig.height, TIME, &ask).unwrap();
    }
    settle(&mut rig);
    assert_eq!(numbers(&stacked_on(&rig, &story.root)), [1, 2]);
}

#[test]
fn a_depth_raised_over_a_standing_line_keeps_the_test_it_has_and_adds_the_others() {
    let (mut rig, story) = in_line(1, 4);
    let alone = squashes(&rig);
    assert_eq!(numbers(&alone), [1]);

    run(&mut rig, &set_depth(3));

    let after = stacked_on(&rig, &story.root);
    assert_eq!(numbers(&after), [1, 2, 3]);
    assert_eq!(after[0], alone[0]);
}

#[test]
fn a_depth_lowered_over_a_standing_line_throws_no_test_away_and_starts_none_behind() {
    let (mut rig, _) = in_line(3, 4);
    let before = squashes(&rig);

    run(&mut rig, &set_depth(1));

    assert_eq!(squashes(&rig), before);
    report(&mut rig, &before[0].commit, CheckState::Passed);
    assert_eq!(squashes(&rig), before[1..]);
    report(&mut rig, &before[1].commit, CheckState::Failed);
    let third = staged(&rig);
    assert_eq!((third.n, &third.base), (3, &before[0].commit));
    report(&mut rig, &third.commit, CheckState::Passed);
    let fourth = staged(&rig);
    assert_eq!((fourth.n, &fourth.base), (4, &third.commit));
}

#[test]
fn a_depth_is_one_or_more_where_unset_one_and_set_by_whoever_sets_the_repository() {
    let (mut rig, _, _) = four_open();
    assert_eq!(depth_and_tested(&rig).0, 1);
    let refused = rig.refused(&set_depth(0));
    assert!(refused.message.contains("1 or more"), "{}", refused.message);
    rig.actor = b"reviewer".to_vec();
    assert_eq!(rig.refused(&set_depth(2)).code, code::UNAUTHORIZED);
    rig.actor = TESTER.to_vec();
    run(&mut rig, &set_depth(2));
    assert_eq!(depth_and_tested(&rig).0, 2);
}

#[test]
fn a_status_required_from_now_on_has_the_whole_line_tested_again() {
    let (mut rig, story) = in_line(3, 3);
    let told = staged_events(&rig).len();
    let require = Op::RequireStatus {
        repo: REPO.into(),
        context: "lint".into(),
        reporter: rig.principal(b"talker"),
        required: true,
    };

    run(&mut rig, &require);

    let events = staged_events(&rig);
    let told_again = events[told..].iter().map(|(n, _)| *n);
    assert_eq!(told_again.collect::<Vec<_>>(), [1, 2, 3]);
    let front = staged(&rig).commit;
    report(&mut rig, &front, CheckState::Passed);
    assert_eq!(main_head(&rig), Some(story.root));
}

fn checks_said(rig: &Rig, commit: &str) -> Vec<(bool, bool)> {
    let said = rig.sandbox.announced().into_iter();
    said.filter(|said| ["passed", "failed", "errored"].contains(&said.kind.as_str()))
        .filter(|said| said.text.contains(commit))
        .map(|said| (said.settles, said.asks))
        .collect()
}

#[test]
fn a_check_that_fails_behind_the_front_ends_a_wait_and_asks_nobody_to_look() {
    let (mut rig, _) = in_line(3, 3);
    let squashes = squashes(&rig);

    report(&mut rig, &squashes[1].commit, CheckState::Failed);
    report(&mut rig, &squashes[0].commit, CheckState::Failed);

    assert_eq!(checks_said(&rig, &squashes[1].commit), [(true, false)]);
    assert_eq!(checks_said(&rig, &squashes[0].commit), [(true, true)]);
}

fn checked_by_ci(depth: u64) -> (Rig, [String; 4]) {
    let rig = Rig::start_on(MemorySandbox::with_checks(), bounds(), HashKind::Sha1);
    let (mut rig, _, heads) = opened(rig);
    require_of(&mut rig, CHECKS_ACCOUNT);
    run(&mut rig, &set_depth(depth));
    (rig, heads)
}

#[test]
fn a_squash_ci_refuses_behind_the_front_leaves_in_cis_words_once_it_is_the_front() {
    let (mut rig, heads) = checked_by_ci(3);
    rig.sandbox.checks_refuse_change(2);
    for (n, head) in (1..).zip(&heads[..3]) {
        asked(&mut rig, n, head);
    }
    let tested = depth_and_tested(&rig).1;
    let [
        MergeTested::Staged(front),
        MergeTested::Refused(refused),
        MergeTested::Staged(behind),
    ] = &tested[..]
    else {
        panic!("{tested:?}");
    };
    let why = &refused.reason;
    assert!(why.ends_with(": it runs no checks here"), "{why}");
    assert_eq!(behind.base, front.commit);
    assert_eq!(last_left(&rig, 2), None);
    let told = told_staged(&rig).into_iter().map(|(n, _)| n);
    assert_eq!(told.collect::<Vec<_>>(), [1, 3]);

    reported_by(&mut rig, CHECKS, &front.commit, CheckState::Passed);

    let left = last_left(&rig, 2).expect("no word of ci would ever have come");
    assert_eq!(left.reason, refused.reason);
    assert_eq!(squashes(&rig), std::slice::from_ref(behind));
}

#[test]
fn a_program_that_takes_the_role_is_told_every_squash_that_waits_for_its_word() {
    let (mut rig, heads) = checked_by_ci(2);
    for (n, head) in (1..).zip(&heads[..2]) {
        asked(&mut rig, n, head);
    }
    let told = told_staged(&rig);
    assert_eq!(told.len(), 2);

    let_checks_go(&mut rig);

    assert_eq!(told_staged(&rig), [told.clone(), told].concat());
}

#[test]
fn a_landing_that_is_refused_takes_its_own_change_out_and_tests_the_next_without_it() {
    let (mut rig, story, heads) = four_open();
    open_too_large_to_land(&mut rig);
    run(&mut rig, &set_depth(3));
    for (n, head) in [(1, &heads[0]), (5, &story.feature), (3, &heads[2])] {
        asked(&mut rig, n, head);
    }
    let before = squashes(&rig);
    assert_eq!(numbers(&before), [1, 5, 3]);
    report(&mut rig, &before[1].commit, CheckState::Passed);

    report(&mut rig, &before[0].commit, CheckState::Passed);

    let (n, reason) = left(&rig).pop().expect("change 5 left its line");
    assert_eq!(n, 5);
    let refusal = "its merge step was refused: a record is at most";
    assert!(reason.starts_with(refusal), "{reason}");
    assert_eq!(main_head(&rig), Some(before[0].commit.clone()));
    let after = stacked_on(&rig, &before[0].commit);
    assert_eq!(numbers(&after), [3]);
}

fn longer_than_messages_nest(rig: &mut Rig, story: &mut Story) -> u64 {
    let root = story.root.clone();
    let length = u64::from(program::MAX_DEPTH) + 2;
    for n in 5..5 + length {
        let branch = format!("long-{n}");
        let file = format!("z-long-{n}.txt");
        let head = story.push_branch(rig, &branch, &root, &file, b"long\n");
        open(rig, &branch);
        asked(rig, n, &head);
    }
    length
}

#[test]
fn a_line_longer_than_messages_nest_is_tested_and_lands_whole() {
    let (mut rig, mut story, _) = four_open();
    let length = longer_than_messages_nest(&mut rig, &mut story);
    assert_eq!(squashes(&rig).len(), 1);

    run(&mut rig, &set_depth(length));

    let squashes = stacked_on(&rig, &story.root);
    assert_eq!(squashes.len() as u64, length);
    let (front, behind) = squashes.split_first().expect("a line of changes");
    for squash in behind {
        report(&mut rig, &squash.commit, CheckState::Passed);
    }
    report(&mut rig, &front.commit, CheckState::Passed);
    assert!(left(&rig).is_empty(), "{:?}", left(&rig));
    let last = squashes.last().map(|squash| squash.commit.clone());
    assert_eq!(main_head(&rig), last);
}

#[test]
fn a_booked_step_refused_whole_is_taken_by_the_change_it_was_building() {
    let (mut rig, _) = in_line(1, 3);
    rig.execute(&set_depth(3)).unwrap();
    let scheduler = Origin::Program(scheduler::PROGRAM.into());
    let chain = &rig.sandbox.chain;
    let told = chain.submit(scheduler, forge::PROGRAM, &step_out_of_fuel());
    told.unwrap();

    settle(&mut rig);

    let tested = depth_and_tested(&rig).1;
    let [
        MergeTested::Staged(front),
        MergeTested::Refused(second),
        MergeTested::Staged(third),
    ] = &tested[..]
    else {
        panic!("{tested:?}");
    };
    let why = "its merge step was refused: the run ran out of fuel";
    assert_eq!((second.n, second.reason.as_str()), (2, why));
    assert_eq!(third.base, front.commit);
    assert!(left(&rig).is_empty());
}
