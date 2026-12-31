//! What forge keeps of how long merges take, and the figures it says are read from it.
use crate::common;
use abi::spread::bucket_of;
use common::line::*;
use common::story::*;
use common::*;
use figures_trait::{Figures as _, Takes};
use forge::{CheckState, Forge, MergeTimes, MergesTook, Took};

fn times(rig: &Rig) -> Vec<MergeTimes> {
    let query = Query::MergeTimes {
        page: PageRequest::default(),
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::MergeTimes(page) => {
            let rows = page.items.iter();
            rows.map(|row| row.read().expect("this code wrote it"))
                .collect()
        }
        other => panic!("{other:?}"),
    }
}

fn took(seconds: &[u64]) -> Took {
    let mut took = Took::default();
    for us in seconds.iter().map(|seconds| seconds * 1_000_000) {
        took.us += us;
        *took.spread.entry(bucket_of(us)).or_default() += 1;
    }
    took
}

fn of_the_repository(waited: &[u64], tested: &[u64]) -> Vec<MergeTimes> {
    let [waited, tested] = [waited, tested].map(took);
    vec![MergeTimes {
        repo: REPO.into(),
        took: MergesTook { waited, tested },
    }]
}

fn ended_after(rig: &mut Rig, seconds: u64, state: CheckState) {
    rig.time += seconds * 1_000;
    let commit = staged(rig).commit;
    report(rig, &commit, state);
}

fn two_open() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    for branch in ["clean", "feature"] {
        open(&mut rig, branch);
    }
    require_merge(&mut rig);
    assert_eq!(times(&rig), Vec::new());
    (rig, story)
}

#[test]
fn a_change_waits_from_its_ask_and_is_tested_from_its_squash() {
    let (mut rig, story) = two_open();
    asked(&mut rig, 1, &story.clean);
    asked(&mut rig, 2, &story.feature);

    ended_after(&mut rig, 90, CheckState::Passed);
    ended_after(&mut rig, 40, CheckState::Passed);

    assert_eq!(times(&rig), of_the_repository(&[90, 130], &[90, 40]));
}

#[test]
fn a_change_that_failed_was_tested_and_waits_anew_from_its_next_ask() {
    let (mut rig, story) = two_open();
    asked(&mut rig, 1, &story.clean);

    ended_after(&mut rig, 30, CheckState::Failed);
    assert_eq!(times(&rig), of_the_repository(&[], &[30]));

    rig.time += 500_000;
    asked(&mut rig, 1, &story.clean);
    ended_after(&mut rig, 60, CheckState::Passed);
    assert_eq!(times(&rig), of_the_repository(&[60], &[30, 60]));
}

#[test]
fn a_test_ends_with_its_checks_however_long_the_change_waits_for_those_in_front() {
    let (mut rig, story) = two_open();
    let side_by_side = Op::SetMergeDepth {
        repo: REPO.into(),
        depth: 2,
    };
    run(&mut rig, &side_by_side);
    asked(&mut rig, 1, &story.clean);
    asked(&mut rig, 2, &story.feature);
    let behind = |rig: &Rig| staged_events(rig).pop().unwrap().1;

    rig.time += 50_000;
    let second = behind(&rig);
    report(&mut rig, &second, CheckState::Passed);
    assert_eq!(times(&rig), of_the_repository(&[], &[50]));
    report(&mut rig, &second, CheckState::Passed);
    assert_eq!(times(&rig), of_the_repository(&[], &[50]));

    ended_after(&mut rig, 40, CheckState::Failed);
    assert_eq!(times(&rig), of_the_repository(&[], &[50, 90]));

    ended_after(&mut rig, 30, CheckState::Passed);
    assert_eq!(times(&rig), of_the_repository(&[120], &[50, 90, 30]));
}

#[test]
fn a_test_that_nothing_judged_is_not_counted() {
    let (mut rig, mut story) = two_open();
    asked(&mut rig, 1, &story.clean);
    ended_after(&mut rig, 10, CheckState::Pending);
    ended_after(&mut rig, 10, CheckState::Superseded { by: None });
    assert_eq!(left(&rig).len(), 1);

    asked(&mut rig, 2, &story.feature);
    rig.time += 15_000;
    story.push_follow_up(&mut rig, "later.txt", b"later\n");
    settle(&mut rig);
    assert_eq!(left(&rig).len(), 2);
    assert_eq!(times(&rig), Vec::new());
}

#[test]
fn asking_again_leaves_the_clock_running_and_taking_a_change_out_counts_nothing() {
    let (mut rig, story) = two_open();
    asked(&mut rig, 1, &story.clean);
    asked(&mut rig, 2, &story.feature);
    rig.time += 20_000;
    asked(&mut rig, 1, &story.clean);
    ended_after(&mut rig, 40, CheckState::Passed);
    assert_eq!(times(&rig), of_the_repository(&[60], &[60]));

    rig.time += 10_000;
    let leave = Op::MergeLeave {
        repo: REPO.into(),
        n: 2,
    };
    run(&mut rig, &leave);
    assert_eq!(times(&rig), of_the_repository(&[60], &[60]));
}

#[test]
fn the_figures_read_what_merge_times_answers() {
    let figures = Forge::figures().into_iter();
    let read = figures.map(|own| {
        let source = own.figure.source;
        assert_eq!(own.figure.takes, Takes::Spread);
        assert_eq!(source.query, r#"{"merge_times":{"page":{"limit":500}}}"#);
        assert_eq!(source.thing.unwrap(), "/merge_times/items/*/repo");
        (own.word, source.at, source.per.unwrap())
    });
    let expected = [("merge-wait", "waited"), ("merge-test", "tested")].map(|(word, took)| {
        let at = format!("/merge_times/items/*/took/{took}");
        (word.to_owned(), format!("{at}/us"), format!("{at}/spread"))
    });
    assert_eq!(read.collect::<Vec<_>>(), expected);
}
