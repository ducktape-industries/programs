//! A change's checks as one bar, and its turn in the merge line it waits in, on both designs.
use super::phone_tests::change;
use super::{answer, change_screen};
use crate::api::Ask;
use crate::state::ChangeTab;
use forge::{ChangeState, CheckState, CommitStatus, MergeWaiting, PageResponse, Query, Reply};
use std::cell::RefCell;
use std::rc::Rc;
use view::testing::TestAppContext;

const MINE: u64 = 1;

/// The line forge answers with, front first, and the changes that have merged.
#[derive(Default)]
struct Line {
    waiting: Vec<u64>,
    merged: Vec<u64>,
}

fn waits_in(cx: &TestAppContext) -> Rc<RefCell<Line>> {
    let line = Rc::new(RefCell::new(Line::default()));
    let held = line.clone();
    cx.host().handle::<Ask>(move |query| {
        let line = held.borrow();
        Ok(match query {
            Query::MergeLine { .. } => Reply::MergeLine {
                height: 1,
                staged: None,
                page: PageResponse {
                    height: 1,
                    items: line.waiting.iter().map(|n| waiting(*n)).collect(),
                    next: None,
                },
            },
            Query::Change { n, .. } if line.merged.contains(&n) => {
                let mut answered = answer(&query, "default");
                if let Reply::Change { change, .. } = &mut answered {
                    change.state = ChangeState::Merged;
                }
                answered
            }
            query => answer(&query, "default"),
        })
    });
    line
}

fn waiting(n: u64) -> MergeWaiting {
    MergeWaiting {
        n,
        source: format!("{n:040x}"),
        by: forge::Principal::Account(2),
    }
}

fn stands(cx: &mut TestAppContext, line: &Rc<RefCell<Line>>, waiting: &[u64], merged: &[u64]) {
    *line.borrow_mut() = Line {
        waiting: waiting.to_vec(),
        merged: merged.to_vec(),
    };
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
}

#[test]
fn a_change_says_how_many_merge_before_it_and_each_that_merges_goes_in_under_the_branch() {
    let desktop = change_screen("default", ChangeTab::Conversation).0;
    for mut cx in [desktop, change("default")] {
        assert!(cx.find("forge-line").is_none(), "it waits in no line");
        let line = waits_in(&cx);
        stands(&mut cx, &line, &[7, 8, MINE, 9], &[]);
        assert!(cx.has_text("2 ahead of this change"), "{:?}", cx.texts());
        assert!(cx.find("halo-7").is_none(), "nothing has merged");

        stands(&mut cx, &line, &[8, MINE, 9], &[7]);
        assert!(cx.has_text("1 ahead of this change"), "{:?}", cx.texts());
        assert!(cx.find("halo-7").is_some(), "7 merged");
        assert!(cx.find("forge-line-7").is_some(), "its card goes in");

        stands(&mut cx, &line, &[MINE, 9], &[7]);
        assert!(cx.has_text("Next to merge"), "{:?}", cx.texts());
        assert!(
            cx.find("halo-8").is_none(),
            "8 left the line and is still open"
        );
        assert!(cx.find("forge-line-8").is_none());

        for behind in [&[9][..], &[]] {
            stands(&mut cx, &line, behind, &[7, MINE, 9]);
            assert!(cx.has_text("Merged into main"), "{:?}", cx.texts());
            assert!(cx.find("halo-1").is_some(), "it stands so for its reader");
        }
    }
}

#[test]
fn a_change_taken_out_of_its_line_has_no_turn() {
    let mut cx = change_screen("default", ChangeTab::Conversation).0;
    let line = waits_in(&cx);
    stands(&mut cx, &line, &[MINE, 8], &[]);
    assert!(cx.has_text("Next to merge"), "{:?}", cx.texts());
    stands(&mut cx, &line, &[8], &[]);
    assert!(cx.find("forge-line").is_none(), "{:?}", cx.texts());
    assert!(!cx.has_text("Merged into main"), "it is still open");
}

fn ends(cx: &mut TestAppContext, state: CheckState) {
    cx.host().handle::<Ask>(move |query| {
        let mut answered = answer(&query, "default");
        if let Reply::Statuses { page, .. } = &mut answered {
            let ends = |check: &mut CommitStatus| check.state = state.clone();
            page.items.iter_mut().for_each(ends);
        }
        Ok(answered)
    });
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
}

#[test]
fn a_changes_checks_fill_one_bar_as_each_ends() {
    let fills = |cx: &TestAppContext, place: usize| {
        let segment = cx.node(&format!("forge-segment-{place}")).children();
        let fill = segment.first().and_then(|fill| fill.interactivity());
        let motion = fill.and_then(|fill| fill.motion.as_ref());
        motion.map(|motion| (motion.enter.is_some(), motion.repeat.is_some()))
    };
    let desktop = change_screen("default", ChangeTab::Conversation).0;
    for mut cx in [desktop, change("default")] {
        assert!(cx.has_text("1 of 2 passed"), "{:?}", cx.texts());
        assert_ne!(fills(&cx, 0), Some((true, false)), "it had ended before");
        assert_eq!(fills(&cx, 1), Some((false, true)), "a band crosses it");

        ends(&mut cx, CheckState::Passed);
        assert!(cx.has_text("All checks passed"), "{:?}", cx.texts());
        let filled = (0..2).filter(|place| fills(&cx, *place) == Some((true, false)));
        assert_eq!(filled.count(), 1, "the one that ended on screen fills");

        ends(&mut cx, CheckState::Failed);
        assert!(cx.has_text("0 of 2 passed · 2 failed"), "{:?}", cx.texts());
    }
}
