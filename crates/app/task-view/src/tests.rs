//! The task view against a fake host: the list and its river, the period choice, a row opening
//! its task beside the list or in its place, the task as one timeline from its brief to the reply
//! box with its facts beside it or over it, at a desktop's width and a phone's.
use ::task::{
    BriefRow, Happened, PageRequest, PageResponse, Query, Reply, Stamp, Status, Step, TaskRow, What,
};
use view::methods::{
    ChainHeads, Head, HostRoute, HostSession, HostShowing, HostTitle, LinkPane, Session, Submit,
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
        Query::Task { task: 1105 } => Ok(Reply::Task(Some(row(
            1105,
            "Design boards",
            Status::Done,
            "",
            60 * DAY,
        )))),
        Query::Task { .. } => Ok(Reply::Task(None)),
        Query::LinkKinds { task: 1111, .. } => Ok(Reply::LinkKinds(page(vec![(
            PAGE_LINK.into(),
            "Specification".into(),
        )]))),
        Query::LinkKinds { .. } => Ok(Reply::LinkKinds(page(Vec::new()))),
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
        Query::NewestSteps {
            task: 1111,
            page: PageRequest { after: None, .. },
        } => Ok(Reply::Steps(PageResponse {
            height: 140,
            items: vec![
                step(8, said(11, Some(9)), 17, 93 * DAY),
                step(
                    7,
                    What::Note("Cards read their schema".into()),
                    21,
                    92 * DAY,
                ),
                step(6, checked("failed", "tests.toml#crates"), 37, 92 * DAY),
                step(5, checked("passed", "interfaces.toml#schema"), 37, 92 * DAY),
                step(4, said(9, None), 15, 92 * DAY),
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
            ],
            next: Some(vec![3]),
        })),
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

fn checked(state: &str, context: &str) -> What {
    What::Happened {
        link: Some(CHANGE.into()),
        happened: Happened::Checked {
            commit: "dd75c25e1f04".into(),
            context: context.into(),
            state: state.into(),
        },
    }
}

fn said(seq: u64, thread: Option<u64>) -> What {
    What::Happened {
        link: None,
        happened: Happened::Said { seq, thread },
    }
}

fn message(seq: u64, thread: Option<u64>, text: &str) -> conversations::MsgRow {
    conversations::MsgRow {
        author: conversations::Principal::Account(15),
        base_rev: None,
        blocks: conversations::parse_message(text),
        deleted: false,
        edited: false,
        edited_at: None,
        height: 1,
        last_reply_seq: None,
        message_id: format!("message-{seq}"),
        reactions: Vec::new(),
        reply_count: 0,
        rev: 0,
        root_key: String::new(),
        seq,
        tags: Vec::new(),
        text: text.into(),
        thread,
        time: 92 * DAY,
    }
}

fn quoted(query: conversations::Query) -> Result<conversations::Reply, Error> {
    match query {
        conversations::Query::Quotes { sources, .. } => {
            let items = (sources.into_iter())
                .map(|(resource, seq)| {
                    let row = match seq {
                        9 => message(9, None, "Please read the spec first"),
                        _ => message(seq, Some(9), "Read it, starting now"),
                    };
                    ((resource, seq), Some(row))
                })
                .collect();
            Ok(conversations::Reply::Quoted(page(items)))
        }
        other => panic!("unexpected conversations query: {other:?}"),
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

fn hosted(empty: bool) -> TestAppContext {
    let cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| answer(query, empty));
    answer_the_host(&cx);
    cx
}

fn opened_with(empty: bool, touch: bool) -> TestAppContext {
    let mut cx = hosted(empty);
    cx.open::<Tasks>();
    in_session(&mut cx, touch);
    cx
}

fn in_session(cx: &mut TestAppContext, touch: bool) {
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "duckpond-725bcad1".into(),
        ..Session::default()
    });
    head_at(cx, NOW);
    cx.simulate_touch(touch);
    cx.run_until_parked();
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
    cx.host()
        .handle::<Asked<conversations::Conversations>>(quoted);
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

fn has_part(cx: &TestAppContext, part: &str) {
    let texts = cx.texts();
    let found = texts.iter().any(|text| text.contains(part));
    assert!(found, "{part}: {texts:?}");
}

fn place_of(cx: &TestAppContext, line: &str) -> usize {
    let texts = cx.texts();
    let found = texts.iter().position(|text| text == line);
    found.unwrap_or_else(|| panic!("{line}: {texts:?}"))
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
fn a_task_reads_as_one_timeline_from_its_brief_to_the_reply_box_with_its_facts_beside() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    has(
        &cx,
        &[
            "wrote the brief",
            "Ops read as cards",
            "reviewed: approve",
            "Please read the spec first",
            "replied in a thread",
            "Read it, starting now",
            "noted",
            "Cards read their schema",
            "Show earlier",
            "Specification",
            "NOW",
            "reading the schema",
            "People",
            "Links",
            "Open the conversation",
        ],
    );
    has_part(&cx, "dd75c25 checks: 1 passed, 1 failed");
    lacks(&cx, &["opened the task: Op cards"]);
    let head = format!(
        "owner tech · asked by orthory · opened {}",
        view::design::date(90 * DAY)
    );
    has(&cx, &[&head]);
    assert!(cx.find("task-facts").is_some(), "the facts dock beside it");
    assert!(cx.find("task-info").is_none());
    assert!(cx.find("task-reply").is_some());
    let brief = place_of(&cx, "Ops read as cards");
    let first = place_of(&cx, "Please read the spec first");
    let then = place_of(&cx, "Read it, starting now");
    assert!(brief < first, "the brief opens the timeline");
    assert!(first < then, "oldest first");
    let asked = cx.host().requests::<Asked<conversations::Conversations>>();
    let quoted = asked.iter().find_map(|query| match query {
        conversations::Query::Quotes { sources, .. } => Some(sources.len()),
        _ => None,
    });
    assert_eq!(quoted, Some(2), "one read for the page's messages");
    for person in ["person-15", "person-17", "person-21"] {
        let _ = cx.style(person);
    }
    cx.simulate_click("more-steps");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "opened the task: Op cards",
            "set the status to Active",
            "changed NOW",
        ],
    );
    assert!(place_of(&cx, "opened the task: Op cards") < place_of(&cx, "reviewed: approve"));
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
fn the_checks_on_one_commit_fold_into_one_line_that_unfolds_to_each_check() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    lacks(&cx, &["tests.toml#crates: failed"]);
    cx.simulate_click("checks-2");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "interfaces.toml#schema: passed",
            "tests.toml#crates: failed",
        ],
    );
    cx.simulate_click("checks-2");
    cx.run_until_parked();
    lacks(&cx, &["tests.toml#crates: failed"]);
}

#[test]
fn a_marked_link_comes_first_and_reads_in_the_middle_until_the_timeline_is_back() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    cx.simulate_click("link-0-unfold");
    cx.run_until_parked();
    assert!(
        cx.find("task-reading").is_some(),
        "the spec reads in the middle"
    );
    assert!(cx.find("task-body").is_none());
    assert!(cx.find("task-facts").is_some());
    cx.simulate_click("task-back-to-timeline");
    cx.run_until_parked();
    assert!(cx.find("task-reading").is_none());
    assert!(cx.find("task-body").is_some());
    cx.simulate_click("link-1-open");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<LinkPane>(), [CHANGE]);
}

#[test]
fn a_reply_is_posted_at_the_top_of_the_tasks_conversation() {
    let mut cx = hosted(false);
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|_| {
            Ok(view::testing::applied(Vec::new()))
        });
    let tasks = cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.host().stream::<HostRoute>().send("1111".into());
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    cx.update(&tasks, |tasks, _, cx| {
        tasks.reply = view::TextField::new("on it");
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("task-reply-send");
    cx.run_until_parked();
    let top = conversations::Address::in_thread(::task::resource(1111), None);
    let posted = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    let at_the_top = posted.iter().any(|op| match op {
        conversations::Op::Post { at, .. } => *at == top,
        _ => false,
    });
    assert!(at_the_top, "{posted:?}");
    tasks.read(|tasks| assert!(tasks.reply.text().is_empty()));
}

#[test]
fn a_finished_task_takes_no_replies() {
    let cx = routed(false, "1105");
    has(&cx, &["This task is finished, so it takes no replies."]);
    assert!(cx.find("task-reply").is_none());
}

#[test]
fn a_snapshot_from_before_the_timeline_restores_the_task_it_had_open() {
    #[derive(Default, Serialize, Deserialize)]
    struct Before {
        opened: Option<u32>,
        period: Period,
        task: Reread<Option<Head>>,
        brief: Reread<Option<Said>>,
        talk: bool,
    }
    impl View for Before {
        const NAME: &'static str = "Tasks";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Before {
                opened: Some(1111),
                talk: true,
                ..Before::default()
            }
        }
    }
    impl Render for Before {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    let mut before = TestAppContext::new();
    before.open::<Before>();
    before.run_until_parked();
    let snapshot = before.snapshot().unwrap();
    let mut cx = hosted(false);
    let tasks = cx.restore::<Tasks>(&snapshot).unwrap();
    in_session(&mut cx, false);
    tasks.read(|tasks| assert_eq!(tasks.opened, Some(1111)));
    has(&cx, &["Ops read as cards"]);
}

#[test]
fn a_phone_width_shows_the_list_then_the_task_with_back_and_its_facts_over_it() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    has(&cx, &["T-1112 · halo light proof", "reading the schema"]);
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    has(&cx, &["Ops read as cards"]);
    lacks(&cx, &["T-1112 · halo light proof"]);
    assert!(cx.find("task-head-now").is_some(), "NOW under the head");
    assert!(cx.find("task-facts").is_none());
    cx.simulate_click("task-info");
    cx.run_until_parked();
    assert!(
        cx.find("task-facts-over").is_some(),
        "the facts open over the task"
    );
    cx.simulate_click("task-info");
    cx.run_until_parked();
    assert!(cx.find("task-facts-over").is_none());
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
