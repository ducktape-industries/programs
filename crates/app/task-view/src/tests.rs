//! The task view against a fake host: the list and its river, the period choice, a row opening
//! its task beside the list or in its place, the task with its brief, participants, link cards,
//! steps and conversation panel, at a desktop's width and a phone's.
use ::task::{BriefRow, Happened, PageResponse, Query, Reply, Stamp, Status, Step, TaskRow, What};
use view::methods::{
    ChainHeads, Head, HostRoute, HostSession, HostShowing, HostTitle, LinkPane, Session,
};
use view::prelude::{Changes, Error, Query as Asked};
use view::testing::TestAppContext;

use super::*;

const DAY: u64 = 86_400_000;
const NOW: u64 = 100 * DAY;
const CHANGE: &str = "duck://duckpond-725bcad1/forge/programs/change/1490";
const PAGE_LINK: &str = "duck://duckpond-725bcad1/@ducktape-industries/pages/1796200001";

fn at(by: u64, time: u64) -> Stamp {
    Stamp {
        by,
        height: time / 1000,
        time,
    }
}

fn row(id: u32, title: &str, status: Status, now: &str, opened: u64) -> TaskRow {
    let finished = matches!(status, Status::Done).then(|| at(21, opened + DAY));
    TaskRow {
        id,
        title: title.into(),
        status,
        owner: Some(21),
        requester: Some(15),
        now: now.into(),
        created: at(17, opened),
        updated: at(21, NOW - 3_600_000),
        finished,
        steps: 3,
    }
}

fn step(seq: u32, what: What, by: u64, time: u64) -> Step {
    Step {
        task: 1111,
        seq,
        at: at(by, time),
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
    match query {
        Query::River { .. } if empty => Ok(Reply::Tasks(page(Vec::new()))),
        Query::River { .. } => Ok(Reply::Tasks(page(vec![
            row(1112, "halo light proof", Status::Todo, "", 98 * DAY),
            row(
                1111,
                "Op cards",
                Status::Active,
                "reading the schema",
                90 * DAY,
            ),
            row(1105, "Design boards", Status::Done, "", 60 * DAY),
        ]))),
        Query::Task { task: 1111 } => Ok(Reply::Task(Some(row(
            1111,
            "Op cards",
            Status::Active,
            "reading the schema",
            90 * DAY,
        )))),
        Query::Task { .. } => Ok(Reply::Task(None)),
        Query::Brief { task: 1111 } => Ok(Reply::Brief(Some(BriefRow {
            text: "Ops read as cards".into(),
            at: at(15, 90 * DAY),
        }))),
        Query::Brief { .. } => Ok(Reply::Brief(None)),
        Query::Links { task: 1111, .. } => {
            Ok(Reply::Links(page(vec![CHANGE.into(), PAGE_LINK.into()])))
        }
        Query::Links { .. } => Ok(Reply::Links(page(Vec::new()))),
        Query::Participants { .. } => Ok(Reply::Accounts(page(vec![15, 17, 21]))),
        Query::NewestSteps { task: 1111, .. } => Ok(Reply::Steps(page(vec![
            step(
                3,
                What::Happened {
                    link: Some(CHANGE.into()),
                    happened: Happened::Reviewed {
                        verdict: "approve".into(),
                    },
                },
                56,
                92 * DAY,
            ),
            step(2, What::Status(Status::Active), 21, 91 * DAY),
            step(1, What::Now("reading the schema".into()), 21, 91 * DAY),
            step(0, What::Opened("Op cards".into()), 17, 90 * DAY),
        ]))),
        Query::NewestSteps { .. } => Ok(Reply::Steps(page(Vec::new()))),
        other => panic!("unexpected task query: {other:?}"),
    }
}

fn named(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| match query {
            identity::Query::Profile { number } => {
                let name = match number {
                    21 => "tech",
                    15 => "orthory",
                    17 => "chief",
                    56 => "reviewer",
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
    answer_the_host(&cx);
    cx.open::<Tasks>();
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "duckpond-725bcad1".into(),
        ..Session::default()
    });
    head_at(&mut cx, NOW);
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx
}

fn head_at(cx: &mut TestAppContext, time: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        time,
        ..Head::default()
    });
    cx.run_until_parked();
}

fn answer_the_host(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<programs_contract::Contract>>(|query| match query {
            programs_contract::Query::Program(_) => Ok(programs_contract::Reply::Program {
                height: 1,
                entry: None,
            }),
            other => panic!("unexpected programs query: {other:?}"),
        });
}

fn routed(touch: bool, route: &str) -> TestAppContext {
    let mut cx = opened_with(false, touch);
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

fn river_reads(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Asked<::task::Task>>();
    (asked.iter())
        .filter(|query| matches!(query, Query::River { .. }))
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
fn a_task_created_while_the_list_is_open_is_listed_once() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut cx = TestAppContext::new();
    named(&cx);
    let created = Arc::new(AtomicBool::new(false));
    let seen = created.clone();
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::River { .. } if seen.load(Ordering::SeqCst) => {
                let mut rows = vec![row(1113, "new task", Status::Todo, "", 99 * DAY)];
                match answer(query, false)? {
                    Reply::Tasks(listed) => rows.extend(listed.items),
                    other => return Ok(other),
                }
                Ok(Reply::Tasks(page(rows)))
            }
            query => answer(query, false),
        });
    answer_the_host(&cx);
    cx.open::<Tasks>();
    cx.run_until_parked();
    created.store(true, Ordering::SeqCst);
    cx.host().stream::<Changes<::task::Task>>().send(None);
    cx.run_until_parked();
    let rows: Vec<String> = (cx.texts().into_iter())
        .filter(|text| text.starts_with("T-"))
        .collect();
    assert_eq!(
        rows,
        [
            "T-1113 · new task",
            "T-1112 · halo light proof",
            "T-1111 · Op cards",
            "T-1105 · Design boards"
        ]
    );
    let _ = cx.style("bar-1113");
}

#[test]
fn the_list_shows_every_task_newest_first_each_row_its_item_and_its_bar() {
    let cx = opened_with(false, false);
    has(
        &cx,
        &[
            "All",
            "Week",
            "T-1112 · halo light proof",
            "T-1111 · Op cards",
            "reading the schema",
            "T-1105 · Design boards",
            "1h",
            "Todo",
            "Active",
            "Done",
        ],
    );
    lacks(&cx, &["todo", "active", "done"]);
    let rows: Vec<String> = (cx.texts().into_iter())
        .filter(|text| text.starts_with("T-"))
        .collect();
    assert_eq!(
        rows,
        [
            "T-1112 · halo light proof",
            "T-1111 · Op cards",
            "T-1105 · Design boards"
        ]
    );
    for id in ["bar-1112", "bar-1111", "bar-1105"] {
        let _ = cx.style(id);
    }
}

#[test]
fn the_axis_runs_from_the_earliest_shown_opening_to_now_and_a_period_narrows_it() {
    let mut cx = opened_with(false, false);
    has(
        &cx,
        &[&view::design::day(60 * DAY), &view::design::day(NOW)],
    );
    cx.simulate_click("period-Day");
    cx.run_until_parked();
    has(
        &cx,
        &[&view::design::clock(NOW - DAY), &view::design::clock(NOW)],
    );
    lacks(&cx, &[&view::design::day(60 * DAY)]);
    let ticks = format!("{:?}", cx.style("ticks"));
    assert!(ticks.contains("SpaceBetween"), "{ticks}");
    for n in 0..5 {
        let tick = format!("{:?}", cx.style(&format!("tick-{n}")));
        assert!(
            tick.contains("white_space: Some(Nowrap)"),
            "tick-{n}: {tick}"
        );
        assert!(!tick.contains("Absolute"), "tick-{n}: {tick}");
    }
}

#[test]
fn the_axis_ends_at_the_newest_head() {
    let mut cx = opened_with(false, false);
    head_at(&mut cx, NOW + 2 * DAY);
    has(&cx, &[&view::design::day(NOW + 2 * DAY)]);
    lacks(&cx, &[&view::design::day(NOW)]);
}

#[test]
fn pressing_a_row_opens_its_task_beside_the_list() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    has(&cx, &["Ops read as cards", "T-1112 · halo light proof"]);
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("1111"));
}

#[test]
fn every_row_keeps_its_content_height_after_more_load() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::River { page } if page.after.is_none() => Ok(Reply::Tasks(PageResponse {
                height: 140,
                items: vec![
                    row(1112, "halo light proof", Status::Todo, "", 98 * DAY),
                    row(
                        1111,
                        "Op cards",
                        Status::Active,
                        "reading the schema",
                        90 * DAY,
                    ),
                ],
                next: Some(vec![1]),
            })),
            Query::River { .. } => Ok(Reply::Tasks(page(vec![row(
                1105,
                "Design boards",
                Status::Done,
                "",
                60 * DAY,
            )]))),
            query => answer(query, false),
        });
    answer_the_host(&cx);
    cx.open::<Tasks>();
    cx.run_until_parked();
    cx.simulate_click("more-tasks");
    cx.run_until_parked();
    has(&cx, &["T-1105 · Design boards"]);
    for row in ["task-1112", "task-1111", "task-1105"] {
        let style = cx.style(row);
        assert_eq!(
            style.flex_shrink,
            Some(0.),
            "{row} shrinks below its content"
        );
        assert!(style.size.height.is_none(), "{row} has a fixed height");
    }
}

#[test]
fn a_tasks_window_shows_its_head_people_brief_now_links_and_steps_newest_first() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    has(
        &cx,
        &[
            "Brief",
            "Ops read as cards",
            "NOW",
            "Links",
            "1490",
            CHANGE,
            "1796200001",
            PAGE_LINK,
            "Steps",
            "reviewed: approve",
            "Status Active",
            "Opened: Op cards",
        ],
    );
    let head = format!(
        "owner tech · asked by orthory · opened by chief · {}",
        view::design::date(90 * DAY)
    );
    let linked = format!("linked by tech · {}", view::design::date(91 * DAY));
    let reviewed = format!("reviewer · {}", view::design::date(92 * DAY));
    has(&cx, &[&head, &reviewed]);
    lacks(&cx, &[&linked]);
    let _ = cx.style("step-link-0");
    for person in ["person-15", "person-17", "person-21"] {
        let _ = cx.style(person);
    }
    let titles = cx.host().requests::<HostTitle>();
    assert_eq!(
        titles.last().map(String::as_str),
        Some("🛠️ T-1111 · Op cards")
    );
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("1111"));
    has(&cx, &["T-1112 · halo light proof"]);
}

#[test]
fn a_link_card_unfolds_its_link_in_place_and_opens_it_in_a_pane() {
    let mut cx = routed(false, "1111");
    assert!(cx.find("link-0").is_none());
    cx.simulate_click("link-0-unfold");
    cx.run_until_parked();
    assert!(cx.find("link-0").is_some(), "the card unfolds its frame");
    cx.simulate_click("link-0-open");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<LinkPane>(), [CHANGE]);
}

#[test]
fn a_wide_body_docks_the_conversation_beside_the_task() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    cx.simulate_click("task-talk-toggle");
    cx.run_until_parked();
    assert!(cx.find("task-talk-frame").is_some());
    assert!(cx.find("task-talk-over").is_none());
    has(&cx, &["T-1112 · halo light proof", "Ops read as cards"]);
    cx.simulate_click("task-talk-close");
    cx.run_until_parked();
    assert!(cx.find("task-talk").is_none());
}

#[test]
fn a_phone_width_shows_the_list_then_the_task_with_back_and_the_conversation_over_it() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    has(&cx, &["T-1112 · halo light proof", "reading the schema"]);
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    has(&cx, &["Ops read as cards"]);
    lacks(&cx, &["T-1112 · halo light proof"]);
    cx.simulate_click("task-talk-toggle");
    cx.run_until_parked();
    assert!(
        cx.find("task-talk-over").is_some(),
        "the panel opens over the task"
    );
    assert!(cx.find("task-talk-frame").is_some());
    cx.simulate_click("task-talk-close");
    cx.run_until_parked();
    assert!(cx.find("task-talk-over").is_none());
    cx.simulate_back();
    cx.run_until_parked();
    has(&cx, &["T-1112 · halo light proof"]);
    lacks(&cx, &["Ops read as cards"]);
}

#[test]
fn a_route_with_no_task_says_so() {
    let cx = routed(false, "999");
    has(&cx, &["No task 999."]);
}

#[test]
fn the_list_is_read_again_whenever_task_writes() {
    let mut cx = opened_with(false, false);
    let reads = river_reads(&cx);
    cx.host().stream::<Changes<::task::Task>>().send(None);
    cx.run_until_parked();
    assert_eq!(river_reads(&cx), reads + 1);
}

#[test]
fn a_refusal_is_shown_and_retried() {
    let mut cx = TestAppContext::new();
    named(&cx);
    answer_the_host(&cx);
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
fn no_task_says_how_one_appears() {
    let cx = opened_with(true, false);
    has(&cx, &["No tasks"]);
}

#[test]
fn a_phone_draws_each_rows_river_under_its_item_and_opens_a_task_in_its_place() {
    let mut cx = opened_with(false, true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    has(&cx, &["T-1111 · Op cards", "reading the schema", "All"]);
    let _ = cx.style("bar-1111");
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    has(&cx, &["Ops read as cards"]);
}
