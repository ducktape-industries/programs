//! A change's turn in its merge line, kept through a clash and a new head, and lost with a failed
//! check or a leave.
use crate::common;

use common::line::*;
use common::story::*;
use common::*;
use forge::tables::MERGE_TURN;
use forge::{CheckState, OpReply};

const CLEAN: u64 = 1;
const FEATURE: u64 = 2;
const THIRD: u64 = 3;
const FOURTH: u64 = 4;

fn four_open() -> (Rig, Story, [String; 4]) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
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

fn four_waiting() -> (Rig, Story, [String; 4]) {
    let (mut rig, story, heads) = four_open();
    require_merge(&mut rig);
    for (n, head) in (1..).zip(&heads) {
        asked(&mut rig, n, head);
    }
    (rig, story, heads)
}

fn standing(rig: &Rig) -> Vec<u64> {
    line(rig).1.iter().map(|waiting| waiting.n).collect()
}

fn asks_told(rig: &Rig) -> usize {
    let said = rig.sandbox.announced().into_iter();
    said.filter(|said| said.kind == "merge_asked").count()
}

fn left_alone(rig: &Rig) -> Vec<u64> {
    left(rig).into_iter().map(|(n, _)| n).collect()
}

#[test]
fn a_clean_merge_of_the_target_keeps_the_place_and_the_ask() {
    let (mut rig, mut story, heads) = four_open();
    story.push_main_to_clean(&mut rig);
    require_merge(&mut rig);
    asked(&mut rig, FEATURE, &heads[1]);
    asked(&mut rig, THIRD, &heads[2]);
    let asked_at = merge_asked_at(&rig, FEATURE);

    let main = story.clean.clone();
    let merged_in = story.push_merge(&mut rig, &main, &[]);
    settle(&mut rig);

    assert!(left(&rig).is_empty(), "{:?}", left(&rig));
    assert_eq!(standing(&rig), [FEATURE, THIRD]);
    assert_eq!(merge_asked_at(&rig, FEATURE), asked_at);
    assert_eq!(asks_told(&rig), 2);
    let tested = staged(&rig);
    assert_eq!((tested.n, tested.source), (FEATURE, merged_in));
    report(&mut rig, &tested.commit, CheckState::Passed);
    assert_eq!(merged(&rig), [(FEATURE, tested.commit)]);
}

#[test]
fn new_work_leaves_and_comes_back_at_its_turn_behind_what_is_tested() {
    let ahead_of_later_asks = [CLEAN, FEATURE, THIRD, FOURTH];
    let behind_the_second_tested = [CLEAN, THIRD, FEATURE, FOURTH];
    for (depth, comes_back) in [(1, ahead_of_later_asks), (2, behind_the_second_tested)] {
        let (mut rig, mut story, _) = four_waiting();
        let set_depth = Op::SetMergeDepth {
            repo: REPO.into(),
            depth,
        };
        run(&mut rig, &set_depth);
        let tested = staged(&rig);

        let tip = story.push_follow_up(&mut rig, "z-more.txt", b"more\n");
        settle(&mut rig);
        assert_eq!(left_alone(&rig), [FEATURE]);
        assert_eq!(standing(&rig), [CLEAN, THIRD, FOURTH]);

        let answer = asked(&mut rig, FEATURE, &tip);
        assert!(
            matches!(answer, OpReply::Change { n: FEATURE, .. }),
            "{answer:?}"
        );
        assert_eq!(standing(&rig), comes_back, "depth {depth}");
        assert_eq!(staged(&rig), tested, "nobody's test is begun again");
        report(&mut rig, &tested.commit, CheckState::Passed);
        assert_eq!(staged(&rig).n, comes_back[1]);
    }
}

#[test]
fn a_change_that_clashed_as_the_front_comes_back_behind_the_one_now_tested() {
    let (mut rig, mut story, heads) = four_open();
    let main = story.conflict.clone();
    main_takes(&mut rig, &story, &main);
    require_merge(&mut rig);
    let clashed = asked(&mut rig, FEATURE, &heads[1]);
    let OpReply::Left { reason, .. } = clashed else {
        panic!("{clashed:?}")
    };
    assert!(reason.contains("it has its turn back"), "{reason}");
    for n in [CLEAN, THIRD, FOURTH] {
        asked(&mut rig, n, &heads[n as usize - 1]);
    }

    let settled = story.push_settled(&mut rig, &main);
    asked(&mut rig, FEATURE, &settled);

    assert_eq!(standing(&rig), [CLEAN, FEATURE, THIRD, FOURTH]);
    let front = staged(&rig).commit;
    report(&mut rig, &front, CheckState::Passed);
    let next = staged(&rig);
    assert_eq!((next.n, next.base), (FEATURE, front));
}

#[test]
fn a_change_that_failed_or_was_taken_out_comes_back_at_the_end() {
    let ways_out: [fn(&mut Rig); 2] = [
        |rig| {
            let tested = staged(rig).commit;
            report(rig, &tested, CheckState::Failed);
        },
        |rig| {
            let leave = Op::MergeLeave {
                repo: REPO.into(),
                n: CLEAN,
            };
            run(rig, &leave);
        },
    ];
    for way_out in ways_out {
        let (mut rig, _, heads) = four_waiting();
        way_out(&mut rig);
        assert_eq!(standing(&rig), [FEATURE, THIRD, FOURTH]);
        asked(&mut rig, CLEAN, &heads[0]);
        assert_eq!(standing(&rig), [FEATURE, THIRD, FOURTH, CLEAN]);
    }
}

#[test]
fn a_change_whose_check_only_errored_keeps_its_turn() {
    let (mut rig, _, heads) = four_waiting();
    let tested = staged(&rig).commit;
    report(&mut rig, &tested, CheckState::Errored);
    assert_eq!(standing(&rig), [FEATURE, THIRD, FOURTH]);
    asked(&mut rig, CLEAN, &heads[0]);
    assert_eq!(standing(&rig), [FEATURE, CLEAN, THIRD, FOURTH]);
}

#[test]
fn an_ask_at_the_new_head_before_the_line_followed_it_keeps_the_place() {
    let (mut rig, mut story, _) = four_waiting();
    let tip = story.push_follow_up(&mut rig, "z-more.txt", b"more\n");
    let answer = asked(&mut rig, FEATURE, &tip);
    let OpReply::Change { height, .. } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(merge_asked_at(&rig, FEATURE), Some(height));
    assert!(left(&rig).is_empty(), "{:?}", left(&rig));
    let (_, waiting) = line(&rig);
    assert_eq!(standing(&rig), [CLEAN, FEATURE, THIRD, FOURTH]);
    assert_eq!(waiting[1].source, tip);
    assert_eq!(asks_told(&rig), 4);
}

#[test]
fn a_line_an_older_forge_filled_keeps_its_order_as_the_turns() {
    let (mut rig, mut story, _) = four_waiting();
    for n in [CLEAN, FEATURE, THIRD, FOURTH] {
        let turn = MERGE_TURN.key(&(REPO.to_owned(), n));
        let had_one = rig.sandbox.forge.borrow_mut().state.remove(&turn);
        assert!(had_one.is_some());
    }
    let tip = story.push_follow_up(&mut rig, "z-more.txt", b"more\n");
    settle(&mut rig);
    asked(&mut rig, FEATURE, &tip);
    assert_eq!(standing(&rig), [CLEAN, FEATURE, THIRD, FOURTH]);
}
