use ::task::{PageResponse, Query, Reply, Stamp, Status, Step, TaskRow, What};
use view::methods::{HostRoute, HostShowing, HostTitle};
use view::prelude::{Changes, Error, Query as Asked};
use view::testing::TestAppContext;

use super::*;

const CHANGE: &str = "duck://duckpond-725bcad1/forge/programs/change/1490";

fn at(by: u64, height: u64) -> Stamp {
    Stamp {
        by,
        height,
        time: 0,
    }
}

fn row(id: u32, title: &str, status: Status, now: &str) -> TaskRow {
    TaskRow {
        id,
        title: title.into(),
        status,
        owner: Some(21),
        requester: Some(15),
        now: now.into(),
        created: at(17, 100),
        updated: at(21, 130),
        finished: None,
        steps: 3,
    }
}

fn step(seq: u32, what: What, by: u64, height: u64) -> Step {
    Step {
        task: 1111,
        seq,
        at: at(by, height),
        what,
    }
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 140,
        items,
        next: None,
    }
}

fn answer(query: Query, empty: bool) -> Result<Reply, Error> {
    let shelf = |rows: Vec<TaskRow>| Ok(Reply::Tasks(page(rows)));
    match query {
        Query::Tasks { .. } if empty => shelf(Vec::new()),
        Query::Tasks {
            status: Status::Active,
            ..
        } => shelf(vec![row(
            1111,
            "Op cards",
            Status::Active,
            "reading the schema",
        )]),
        Query::Tasks {
            status: Status::Todo,
            ..
        } => shelf(vec![row(1112, "halo light proof", Status::Todo, "")]),
        Query::Tasks {
            status: Status::Done,
            ..
        } => shelf(vec![row(1105, "Design boards", Status::Done, "")]),
        Query::Tasks { .. } => shelf(Vec::new()),
        Query::Task { task: 1111 } => Ok(Reply::Task(Some(row(
            1111,
            "Op cards",
            Status::Active,
            "reading the schema",
        )))),
        Query::Task { .. } => Ok(Reply::Task(None)),
        Query::Links { task: 1111, .. } => Ok(Reply::Links(page(vec![CHANGE.into()]))),
        Query::Links { .. } => Ok(Reply::Links(page(Vec::new()))),
        Query::NewestSteps { task: 1111, .. } => Ok(Reply::Steps(page(vec![
            step(2, What::Status(Status::Active), 21, 130),
            step(1, What::Now("reading the schema".into()), 21, 120),
            step(0, What::Opened("Op cards".into()), 17, 100),
        ]))),
        Query::NewestSteps { .. } => Ok(Reply::Steps(page(Vec::new()))),
        other => panic!("unexpected task query: {other:?}"),
    }
}

fn paged(query: Query) -> Result<Reply, Error> {
    match query {
        Query::Tasks {
            status: Status::Todo,
            page,
        } => {
            let (ids, next) = match page.after {
                None => (2000..2020, Some(vec![1])),
                Some(_) => (2020..2021, None),
            };
            let items = ids.map(|id| row(id, "queued", Status::Todo, "")).collect();
            Ok(Reply::Tasks(PageResponse {
                height: 140,
                items,
                next,
            }))
        }
        Query::NewestSteps { task: 1111, page } => {
            let (seqs, next): (Vec<u32>, _) = match page.after {
                None => ((5..25).rev().collect(), Some(vec![5])),
                Some(_) => ((0..5).rev().collect(), None),
            };
            let said = |seq: u32| step(seq, What::Note(format!("step #{seq}")), 21, 200);
            Ok(Reply::Steps(PageResponse {
                height: 140,
                items: seqs.into_iter().map(said).collect(),
                next,
            }))
        }
        other => answer(other, false),
    }
}

fn reads(cx: &TestAppContext, of: impl Fn(&Query) -> bool) -> Vec<bool> {
    let asked = cx.host().requests::<Asked<::task::Task>>();
    (asked.iter())
        .filter(|query| of(query))
        .map(|query| match query {
            Query::Tasks { page, .. } | Query::NewestSteps { page, .. } => page.after.is_some(),
            _ => false,
        })
        .collect()
}

fn named(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| match query {
            identity::Query::Profile { number } => {
                let name = match number {
                    21 => "tech",
                    15 => "orthory",
                    17 => "chief",
                    _ => return Ok(identity::Reply::Profile(None)),
                };
                Ok(identity::Reply::Profile(Some(identity::Profile {
                    number,
                    name: name.into(),
                    kind: identity::Kind::User,
                })))
            }
            _ => Ok(identity::Reply::Profile(None)),
        });
}

fn opened_with(empty: bool, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| answer(query, empty));
    cx.open::<Tasks>();
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx
}

fn shelf_reads(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Asked<::task::Task>>();
    (asked.iter())
        .filter(|query| matches!(query, Query::Tasks { .. }))
        .count()
}

fn has(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn lacks(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(!cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

#[test]
fn a_desktop_lists_the_open_tasks_by_status() {
    let cx = opened_with(false, false);
    has(
        &cx,
        &[
            "Tasks",
            "Active",
            "T-1111 · Op cards",
            "reading the schema",
            "Waiting",
            "None.",
            "To do",
            "T-1112 · halo light proof",
            "Show done and cancelled",
            "Pick a task to see its NOW and steps.",
        ],
    );
    lacks(&cx, &["T-1105 · Design boards", "Steps"]);
}

#[test]
fn pressing_a_task_opens_its_head_now_links_and_steps_newest_first() {
    let mut cx = opened_with(false, false);
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "active",
            "owner tech · asked by orthory · opened at block 100 · chief",
            "NOW",
            "block 120 · tech",
            "Links",
            CHANGE,
            "Steps",
            "Status active",
            "Opened: Op cards",
            "block 130 · tech",
        ],
    );
    let titles = cx.host().requests::<HostTitle>();
    assert_eq!(titles.last().map(String::as_str), Some("T-1111 · Op cards"));
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("1111"));
}

#[test]
fn a_route_opens_its_task_and_one_with_no_task_says_so() {
    let mut cx = opened_with(false, false);
    let routes = cx.host().stream::<HostRoute>();
    routes.send("1111".into());
    cx.run_until_parked();
    has(&cx, &["Steps", "Opened: Op cards"]);
    routes.send("999".into());
    cx.run_until_parked();
    has(&cx, &["No task 999."]);
    lacks(&cx, &["Opened: Op cards"]);
}

#[test]
fn done_and_cancelled_are_read_only_once_asked_for() {
    let mut cx = opened_with(false, false);
    let open_reads = shelf_reads(&cx);
    assert_eq!(open_reads, 3, "active, waiting and to do");
    cx.simulate_click("finished");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "Done",
            "T-1105 · Design boards",
            "Cancelled",
            "Hide done and cancelled",
        ],
    );
    assert_eq!(shelf_reads(&cx), open_reads + 2, "done and cancelled alone");
}

#[test]
fn a_shelf_pages_on_with_its_cursor() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host().handle::<Asked<::task::Task>>(paged);
    cx.open::<Tasks>();
    cx.run_until_parked();
    has(&cx, &["20+", "T-2019 · queued"]);
    lacks(&cx, &["T-2020 · queued"]);
    cx.simulate_click("more-todo");
    cx.run_until_parked();
    has(&cx, &["21", "T-2020 · queued"]);
    let todo = |query: &Query| {
        matches!(
            query,
            Query::Tasks {
                status: Status::Todo,
                ..
            }
        )
    };
    assert_eq!(
        reads(&cx, todo),
        [false, true],
        "the first page, then the one after it"
    );
}

#[test]
fn steps_read_newest_first_a_page_at_a_time_and_a_write_reads_only_the_pages_reached() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host().handle::<Asked<::task::Task>>(paged);
    cx.open::<Tasks>();
    cx.run_until_parked();
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    has(&cx, &["step #24", "step #5"]);
    lacks(&cx, &["step #4"]);
    let steps = |query: &Query| matches!(query, Query::NewestSteps { .. });
    assert_eq!(reads(&cx, steps), [false]);
    cx.host().stream::<Changes<::task::Task>>().send(None);
    cx.run_until_parked();
    assert_eq!(reads(&cx, steps), [false, false], "the page reached, again");
    cx.simulate_click("more-steps");
    cx.run_until_parked();
    has(&cx, &["step #4", "step #0"]);
    assert_eq!(reads(&cx, steps), [false, false, true]);
}

#[test]
fn the_tasks_are_read_again_whenever_task_writes() {
    let mut cx = opened_with(false, false);
    let reads = shelf_reads(&cx);
    cx.host().stream::<Changes<::task::Task>>().send(None);
    cx.run_until_parked();
    assert_eq!(shelf_reads(&cx), reads + 3);
}

#[test]
fn a_refusal_is_shown_and_retried() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .refuse::<Asked<::task::Task>>("unavailable", "The node is away.");
    cx.open::<Tasks>();
    cx.run_until_parked();
    has(&cx, &["The node is away."]);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| answer(query, false));
    cx.simulate_click("tasks-retry");
    cx.run_until_parked();
    has(&cx, &["T-1111 · Op cards"]);
}

#[test]
fn no_open_task_says_how_one_appears() {
    let cx = opened_with(true, false);
    has(&cx, &["No open tasks"]);
}

#[test]
fn a_phone_goes_from_the_list_to_a_task_and_back() {
    let mut cx = opened_with(false, true);
    has(&cx, &["T-1112 · halo light proof"]);
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    has(&cx, &["T-1111 · Op cards", "Steps"]);
    lacks(&cx, &["T-1112 · halo light proof"]);
}
