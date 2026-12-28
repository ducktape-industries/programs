//! A long history: the log reads the pages its list shows, and no more.
use std::cell::Cell;
use std::rc::Rc;

use super::{answer, answer_in_pages, asks_the_rest, opened, phone_tests, reply};
use crate::api::Ask;
use forge::{CommitInfo, PageResponse, Query, Reply, Revision};
use view::Role;
use view::host::Error;
use view::testing::TestAppContext;
use view::wire::Node;

const COMMITS: usize = 500;

/// What forge puts in a page at most.
const PAGE_SIZE: u64 = 128;

fn long_log(query: &Query) -> Reply {
    let Query::Log { page, .. } = query else {
        panic!("{query:?} is no log");
    };
    let Reply::Log { page: fixture, .. } = reply("log") else {
        panic!("the log fixture is a log");
    };
    let start = page.after.as_ref().map_or(0, |cursor| {
        u64::from_be_bytes(cursor.as_slice().try_into().expect("an offset")) as usize
    });
    let end = (start + page.bounded(PAGE_SIZE).limit() as usize).min(COMMITS);
    let items = (start..end)
        .map(|n| CommitInfo {
            oid: format!("{n:040x}"),
            message: format!("Commit {n}").into_bytes(),
            ..fixture.items[0].clone()
        })
        .collect();
    Reply::Log {
        height: 1,
        tip: format!("{:040x}", 0),
        page: PageResponse {
            height: 1,
            items,
            next: (end < COMMITS).then(|| (end as u64).to_be_bytes().to_vec()),
        },
    }
}

fn serve_long_log(cx: &TestAppContext) -> Rc<Cell<usize>> {
    let bytes = Rc::new(Cell::new(0));
    let counted = bytes.clone();
    cx.host().handle::<Ask>(move |query| {
        if !browsed(&query) {
            return Ok(answer(&query, "default"));
        }
        let reply = long_log(&query);
        counted.set(counted.get() + borsh::to_vec(&reply).unwrap().len());
        Ok(reply)
    });
    bytes
}

fn browsed(query: &Query) -> bool {
    matches!(
        query,
        Query::Log {
            from: Revision::Ref(_),
            ..
        }
    )
}

fn pages(cx: &TestAppContext) -> Vec<usize> {
    cx.host()
        .requests::<Ask>()
        .iter()
        .filter(|query| browsed(query))
        .map(|query| {
            query
                .page()
                .and_then(|page| page.after.as_ref())
                .map_or(0, |cursor| {
                    u64::from_be_bytes(cursor.as_slice().try_into().unwrap()) as usize
                })
        })
        .collect()
}

fn listed(cx: &TestAppContext) -> usize {
    match cx.node("forge-log") {
        Node::UniformList { count, .. } => *count,
        Node::List { item_count, .. } => *item_count,
        other => panic!("the log is no list: {other:?}"),
    }
}

fn comes(cx: &TestAppContext, row: usize) -> bool {
    let commit = cx.node(&format!("forge-commit-{row:040x}"));
    let words = (commit.children().iter()).find(|node| node.key() == Some("words"));
    let words = words.and_then(|words| words.interactivity());
    words.is_some_and(|words| (words.motion.as_ref()).is_some_and(|motion| motion.enter.is_some()))
}

#[test]
fn a_log_draws_down_its_line_as_it_opens_and_a_commit_scrolled_to_stands() {
    let (mut cx, _) = opened("default");
    serve_long_log(&cx);
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    assert!(comes(&cx, 0) && comes(&cx, 5));
    cx.simulate_range("forge-log", 40..54);
    assert!(!comes(&cx, 45));
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    assert!(comes(&cx, 0), "opened again, it draws again");
}

#[test]
fn a_long_log_reads_the_pages_its_list_shows() {
    let (mut cx, _) = opened("default");
    let bytes = serve_long_log(&cx);
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    let opened = (pages(&cx), bytes.get(), listed(&cx));
    eprintln!(
        "AUDIT opening a log of {COMMITS} commits: {} program.query asks, {} reply bytes",
        opened.0.len(),
        opened.1
    );
    assert!(cx.has_text("Commit 0"), "{:?}", cx.texts());
    cx.simulate_range("forge-log", 20..34);
    let inside = pages(&cx).len();
    cx.simulate_range("forge-log", 50..64);
    let scrolled = (pages(&cx), listed(&cx));
    cx.simulate_range("forge-log", 50..64);
    cx.simulate_range("forge-log", 40..54);
    let held = (pages(&cx).len(), bytes.get());
    let pushed_to = |query: &Query| match (query, long_log(query)) {
        (
            _,
            Reply::Log {
                height,
                tip,
                mut page,
            },
        ) => {
            for commit in &mut page.items {
                commit.message = [b"Pushed: ".to_vec(), commit.message.clone()].concat();
            }
            Reply::Log { height, tip, page }
        }
        (_, other) => other,
    };
    cx.host().handle::<Ask>(move |query| match browsed(&query) {
        true => Ok(pushed_to(&query)),
        false => Ok(answer(&query, "default")),
    });
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
    let pushed = (pages(&cx), listed(&cx));

    assert_eq!(opened.0, [0], "opening: the first page alone");
    assert_eq!(opened.2, 51, "50 commits and the row that reads on");
    assert_eq!(inside, 1, "rows inside the page held ask nothing");
    assert_eq!(scrolled.0, [0, 50], "the end of the page: the next page");
    assert_eq!(scrolled.1, 101);
    assert!(cx.has_text("Pushed: Commit 64"), "{:?}", cx.texts());
    assert_eq!(held.0, 2, "rows held ask nothing");
    assert_eq!(
        pushed.0,
        [0, 50],
        "a push moves the pages held where they stand"
    );
    assert_eq!(pushed.1, 101);
}

#[test]
fn the_row_past_the_commits_held_reads_on() {
    let (mut cx, _) = opened("default");
    serve_long_log(&cx);
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    assert!(
        cx.find("forge-log-more").is_none(),
        "not in the first window"
    );
    cx.host().never::<Ask>();
    cx.simulate_range("forge-log", 50..64);
    assert!(cx.is_reading("Reading the history"), "{:?}", cx.texts());
    assert_eq!(cx.interactivity("forge-log-more").role, None);
    cx.simulate_theme(true);
    assert!(cx.is_reading("Reading the history"), "{:?}", cx.texts());
    assert_eq!(pages(&cx), [0, 50], "one page out");
}

#[test]
fn a_log_read_to_its_end_has_no_row_that_reads_on() {
    let (mut cx, _) = opened("default");
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    assert_eq!(listed(&cx), 2);
    assert!(!cx.is_reading("Reading the history"), "{:?}", cx.texts());
}

#[test]
fn a_commit_past_the_first_page_is_read_by_itself_after_a_restore() {
    let (mut cx, _) = opened("default");
    serve_long_log(&cx);
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    cx.simulate_range("forge-log", 40..51);
    cx.simulate_range("forge-log", 56..70);
    let oid = format!("{:040x}", 64);
    cx.simulate_click(&format!("forge-commit-{oid}"));
    cx.run_until_parked();
    assert!(cx.has_text("Commit 64"), "{:?}", cx.texts());
    let own = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask>();
        asked
            .iter()
            .filter(|query| matches!(query, Query::Log { from: Revision::Oid(from), .. } if *from == oid))
            .count()
    };
    assert_eq!(own(&cx), 0, "the log on screen holds the commit");
    let snapshot = cx.snapshot().unwrap();
    let mut cx = TestAppContext::new();
    super::configure(&mut cx, "default");
    cx.host().handle::<Ask>(move |query| match &query {
        Query::Log {
            from: Revision::Oid(from),
            ..
        } => {
            let Reply::Log { page: fixture, .. } = reply("log") else {
                panic!("the log fixture is a log");
            };
            let commit = CommitInfo {
                oid: from.clone(),
                message: b"Commit 64".to_vec(),
                ..fixture.items[0].clone()
            };
            Ok(Reply::Log {
                height: 1,
                tip: from.clone(),
                page: PageResponse {
                    height: 1,
                    items: vec![commit],
                    next: Some(1u64.to_be_bytes().to_vec()),
                },
            })
        }
        query if browsed(query) => Ok(long_log(query)),
        query => Ok(answer(query, "default")),
    });
    cx.restore::<crate::Forge>(&snapshot).unwrap();
    cx.run_until_parked();
    assert_eq!(pages(&cx), [0], "the log, its first page");
    assert_eq!(own(&cx), 1, "the commit's own row, once");
    assert!(cx.has_text("Commit 64"), "{:?}", cx.texts());
    let diffs: Vec<Query> = cx
        .host()
        .requests::<Ask>()
        .into_iter()
        .filter(|query| matches!(query, Query::Diff { .. }))
        .collect();
    let Reply::Log { page: fixture, .. } = reply("log") else {
        panic!("the log fixture is a log");
    };
    let parent = fixture.items[0].parents.first().cloned();
    assert!(
        matches!(diffs.as_slice(), [Query::Diff { base, head, .. }] if *base == parent && *head == oid),
        "one diff, against the commit's parent: {diffs:?}"
    );
}

fn places(node: &Node, said: &mut Vec<(Option<usize>, Option<usize>)>) {
    let row = node.interactivity();
    let row = row.filter(|row| row.role == Some(Role::ListBoxOption));
    said.extend(row.map(|row| (row.aria.position_in_set, row.aria.size_of_set)));
    for child in node.children() {
        places(child, said);
    }
}

#[test]
fn a_commit_says_of_how_many_it_is_only_once_the_log_is_read_to_its_end() {
    for on_a_phone in [false, true] {
        for is_long in [true, false] {
            let mut cx = match on_a_phone {
                true => phone_tests::repository("default"),
                false => opened("default").0,
            };
            if is_long {
                serve_long_log(&cx);
            }
            cx.simulate_click("forge-tab-commits");
            cx.run_until_parked();
            let mut said = Vec::new();
            places(cx.node("forge-log-list"), &mut said);
            let of = (!is_long).then_some(2);
            assert_eq!(said[..2], [(Some(1), of), (Some(2), of)]);
        }
    }
}

#[test]
fn a_commits_file_says_of_how_many_it_is_only_once_its_diff_is_read_to_its_end() {
    let (mut cx, _) = opened("wide");
    cx.host().handle_or_hold::<Ask>(|query| {
        let is_answered = !asks_the_rest(&query);
        is_answered.then(|| Ok(answer_in_pages(&query)))
    });
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    cx.simulate_click("forge-commit-26607f522099476177a45a8058a93108fba5a84d");
    cx.run_until_parked();
    let first_two = |cx: &TestAppContext| {
        let mut said = Vec::new();
        places(cx.node("forge-commit-diff-files"), &mut said);
        said.truncate(2);
        said
    };
    assert_eq!(first_two(&cx), [(Some(1), None), (Some(2), None)]);

    cx.host().handle::<Ask>(|query| Ok(answer_in_pages(&query)));
    cx.host().answer_held::<Ask>();
    cx.run_until_parked();
    assert_eq!(first_two(&cx), [(Some(1), Some(264)), (Some(2), Some(264))]);
}

#[test]
fn a_page_of_the_log_that_was_refused_is_read_again_by_a_press() {
    let desktop = (opened("default").0, "forge-log-more");
    let phone = (phone_tests::repository("default"), "forge-log-list-more");
    for (mut cx, more) in [desktop, phone] {
        let refused = format!("{more}-refused");
        serve_long_log(&cx);
        cx.simulate_click("forge-tab-commits");
        cx.run_until_parked();
        cx.host().handle::<Ask>(|query| match browsed(&query) {
            true => Err(Error::new("internal", "forge is behind")),
            false => Ok(answer(&query, "default")),
        });
        cx.simulate_range("forge-log", 40..51);
        cx.run_until_parked();
        assert!(cx.find(&refused).is_some(), "{:?}", cx.texts());
        assert!(!cx.is_reading("Reading the history"), "{:?}", cx.texts());

        serve_long_log(&cx);
        cx.simulate_click(&format!("{more}-retry"));
        cx.run_until_parked();
        assert!(cx.find(&refused).is_none());
        assert_eq!(listed(&cx), 101, "the next page, and that more come");
    }
}
