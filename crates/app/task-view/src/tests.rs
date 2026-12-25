//! The task view against a fake host: the list's sections by status, their counts and folds, the
//! river and period, a row opening its task beside the list or in its place, the task's head, its
//! links under their kinds unfolding in place, the rows answering its conversation, the width.
use ::task::{
    BriefRow, Happened, PageRequest, PageResponse, Query, Reply, Stamp, Status, Step, TaskRow, What,
};
use conversations::frame::{Given, LANDED, Landed, ROWS, Rows, RowsAsk, THREAD_OPEN, ThreadOpened};
use view::methods::{
    BlobGet, ChainHeads, ChainStatus, FrameAnswer, FrameAnswering, Head, HostRoute, HostSession,
    HostShowing, HostTitle, LinkPlace, LinkVisit, NodeStatus, Session,
};
use view::prelude::{Error, Query as Asked};
use view::testing::TestAppContext;
use view::wire::Node;

use super::*;
use crate::river::Period;

mod head;
mod lines;
mod long;
mod making;
mod narrow;
mod parts;
mod stages;
mod two_writers;
mod unseen;
mod waits;

const DAY: u64 = 86_400_000;
const NOW: u64 = 100 * DAY;
const CHANGE: &str = "duck://example-0a1b2c3d/@ducktape-industries/forge/programs/change/1490";
const CHANGED: &str = "duck://example-0a1b2c3d/forge/programs/change/1669";
const PAGE_LINK: &str = "duck://example-0a1b2c3d/@ducktape-industries/pages/1796200001";
const LONG_TASK: u32 = 1188;
const LONG_LINKS: usize = 40;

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

fn path(program: &str, tail: &[String]) -> String {
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(program, &tail).expect("a resource has a path")
}

fn announced(link: Option<&str>, address: String, kind: &str, event: Vec<u8>) -> What {
    What::Happened {
        link: link.map(str::to_owned),
        happened: Happened::Announced {
            text: format!("{kind} at {address}"),
            address,
            kind: kind.into(),
            settles: true,
            asks: false,
            event,
        },
    }
}

fn forged(kind: &str, tail: &[String], event: &forge::Watched) -> What {
    let event = conversations::frame::encode(event);
    announced(Some(CHANGE), path(forge::PROGRAM, tail), kind, event)
}

fn reviewed() -> What {
    let review = forge::Watched::Reviewed {
        repo: "programs".into(),
        n: 1490,
        id: 4,
        verdict: forge::Verdict::Approve,
        by: conversations::Principal::Account(56),
    };
    forged("reviewed", &forge::change_path("programs", 1490), &review)
}

fn listed() -> Vec<TaskRow> {
    vec![
        row(1112, "halo light proof", Status::Todo, "", 98 * DAY),
        row(
            1111,
            "Op cards",
            Status::Active,
            "reading the schema",
            90 * DAY,
        ),
        row(1105, "Design boards", Status::Done, "", 60 * DAY),
    ]
}

fn in_status(rows: Vec<TaskRow>, status: Status) -> Reply {
    let rows = rows.into_iter().filter(|row| row.status == status);
    Reply::Tasks(page(rows.collect()))
}

fn counted(empty: bool) -> Reply {
    let counts = [
        (Status::Todo, 1),
        (Status::Active, 1),
        (Status::Waiting, 0),
        (Status::Done, 1180),
        (Status::Cancelled, 41),
    ];
    let counts = counts.map(|(status, count)| (status, if empty { 0 } else { count }));
    Reply::Counts(counts.to_vec())
}

fn answer(query: Query, empty: bool) -> Result<Reply, Error> {
    match query {
        Query::NewestInStatus { .. } if empty => Ok(Reply::Tasks(page(Vec::new()))),
        Query::NewestInStatus { status, .. } => Ok(in_status(listed(), status)),
        Query::Counts => Ok(counted(empty)),
        Query::AwaitedBy { .. } => Ok(Reply::Tasks(page(Vec::new()))),
        Query::Numbered { tasks, .. } => {
            let rows = listed().into_iter().filter(|row| tasks.contains(&row.id));
            Ok(Reply::Tasks(page(rows.collect())))
        }
        Query::Task { task: 1111 } => Ok(Reply::Task(Some(row(
            1111,
            "Op cards",
            Status::Active,
            "reading the schema",
            90 * DAY,
        )))),
        Query::Task { task: LONG_TASK } => Ok(Reply::Task(Some(row(
            LONG_TASK,
            "Many links",
            Status::Active,
            "",
            90 * DAY,
        )))),
        Query::Task { .. } => Ok(Reply::Task(None)),
        Query::KindedLinks { task: 1111, .. } => Ok(Reply::KindedLinks(page(vec![
            (PAGE_LINK.into(), Some("Specification".into())),
            (CHANGE.into(), None),
            (CHANGED.into(), Some("Related change".into())),
        ]))),
        Query::KindedLinks {
            task: LONG_TASK, ..
        } => Ok(Reply::KindedLinks(page(
            (0..LONG_LINKS)
                .map(|n| (format!("{CHANGE}{n}"), None))
                .collect(),
        ))),
        Query::KindedLinks { .. } => Ok(Reply::KindedLinks(page(Vec::new()))),
        Query::Brief { task: 1111 } => Ok(Reply::Brief(Some(BriefRow {
            text: "Ops read as cards".into(),
            at: at(15, 90 * DAY),
        }))),
        Query::Brief { .. } => Ok(Reply::Brief(None)),
        Query::Stages { .. } => Ok(Reply::Stages(None)),
        Query::Participants { .. } => Ok(Reply::Accounts(page(vec![15, 17, 21]))),
        Query::ParticipantsOf { tasks, .. } => {
            let people = |task| match task {
                1111 => vec![15, 17, 18, 21, 56],
                _ => vec![15, 21],
            };
            let people = tasks.into_iter().map(|task| (task, people(task)));
            Ok(Reply::AccountsOf(page(people.collect())))
        }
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
                step(
                    6,
                    checked(forge::CheckState::Failed, "tests.toml#crates"),
                    37,
                    92 * DAY,
                ),
                step(
                    5,
                    checked(forge::CheckState::Passed, "interfaces.toml#schema"),
                    37,
                    92 * DAY,
                ),
                step(4, said(9, None), 15, 92 * DAY),
                step(3, reviewed(), 56, 92 * DAY),
            ],
            next: Some(vec![3]),
        })),
        Query::NewestSteps { task: 1111, .. } => Ok(Reply::Steps(page(vec![
            step(2, What::Status(Status::Active), 21, 91 * DAY),
            step(1, What::Now("reading the schema".into()), 21, 91 * DAY),
            step(0, What::Opened("Op cards".into()), 17, 90 * DAY),
        ]))),
        Query::NewestSteps { .. } => Ok(Reply::Steps(page(Vec::new()))),
        other => panic!("unexpected task query: {other:?}"),
    }
}

fn checked(state: forge::CheckState, context: &str) -> What {
    let status = forge::Watched::Status {
        repo: "programs".into(),
        commit: "dd75c25e1f04".into(),
        status: forge::CommitStatus {
            reporter: conversations::Principal::Account(37),
            context: context.into(),
            state,
            url: None,
            height: 1,
        },
    };
    let tail = forge::check_path("programs", "dd75c25e1f04", context);
    forged("checked", &tail, &status)
}

fn said(seq: u64, thread: Option<u64>) -> What {
    let posted = conversations::Posted {
        resource: ::task::resource(1111),
        seq,
        message_id: "m".into(),
        author: conversations::Principal::Account(17),
        thread,
        mentions: Vec::new(),
        notice: false,
    };
    let room = conversations::Address::of(::task::resource(1111));
    let tail = conversations::link::path(&room, thread);
    let address = path(conversations::PROGRAM, &tail);
    let event = conversations::frame::encode(&posted);
    announced(None, address, conversations::POSTED_KIND, event)
}

const PEOPLE: [(u64, &str); 5] = [
    (15, "orthory"),
    (17, "chief"),
    (18, "eddy"),
    (21, "tech"),
    (56, "reviewer"),
];

fn named(cx: &TestAppContext) {
    pictured(cx, None);
}

fn pictured(cx: &TestAppContext, avatar: Option<harness::BlobId>) {
    cx.host().handle::<Asked<identity::Identity>>(move |query| {
        let faces = PEOPLE.map(|(number, name)| identity::Face {
            avatar,
            ..identity::Face::from(identity::Profile {
                number,
                name: name.into(),
                kind: identity::Kind::User,
            })
        });
        let found = identity::mock::found(&faces, &query);
        Ok(found.unwrap_or(identity::Reply::Account(None)))
    });
}

fn hosted(empty: bool) -> TestAppContext {
    let cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| answer(query, empty));
    answer_the_host(&cx);
    told_by_forge(&cx);
    sessions_of_1111(&cx);
    cx
}

fn session(conversation: u64, agent: u64, asking: harness::Asking) -> harness::BoundConversation {
    harness::BoundConversation {
        conversation,
        agent,
        asking,
        opened: 1,
        last_time: NOW,
        kept: None,
        waiting: None,
    }
}

fn sessions_of_1111(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<harness::Harness>>(|query| match query {
            harness::Query::BoundHere { at, .. } => {
                let at_1111 = at == conversations::Address::in_thread(::task::resource(1111), None);
                let mut waiting = session(42, 56, harness::Asking::Idle);
                waiting.waiting = Some(harness::WaitFor::Change {
                    repo: "programs".into(),
                    n: 1902,
                });
                let mut resting = session(43, 17, harness::Asking::Idle);
                resting.waiting = Some(harness::WaitFor::Height { height: 7_200 });
                let items = match at_1111 {
                    true => vec![session(41, 21, harness::Asking::Running), waiting, resting],
                    false => Vec::new(),
                };
                Ok(harness::Reply::BoundHere(harness::PageResponse {
                    height: 1,
                    items,
                    next: None,
                }))
            }
            harness::Query::StandingOf { .. } => {
                Ok(harness::Reply::BoundHere(harness::PageResponse {
                    height: 1,
                    items: Vec::new(),
                    next: None,
                }))
            }
            harness::Query::TurnsNow { conversations } => Ok(harness::Reply::TurnsNow(
                (conversations.contains(&41))
                    .then(|| harness::TurnNow {
                        conversation: 41,
                        tools: 3,
                        latest: "committing code".into(),
                        kind: None,
                        icon: Default::default(),
                    })
                    .map(Into::into)
                    .into_iter()
                    .collect(),
            )),
            other => panic!("unexpected harness query: {other:?}"),
        });
}

fn holds_picture(node: &Node) -> bool {
    matches!(node, Node::Image { fallback: true, .. }) || node.children().iter().any(holds_picture)
}

#[test]
fn each_row_wears_the_picture_of_who_wrote_its_now_and_it_is_read_once() {
    let mut cx = hosted(false);
    pictured(&cx, Some(harness::BlobId::Sha256([21; 32])));
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nface".to_vec())));
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    for row in ["task-1111", "task-1112"] {
        assert!(holds_picture(cx.node(row)), "{row}: {:?}", cx.texts());
    }
    assert_eq!(cx.host().requests::<BlobGet>().len(), 1);
}

#[test]
fn an_opened_task_lists_its_sessions_working_and_waiting() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    let two_hours_on = design::clock(NOW + 7_200_000);
    let until = format!("waiting until about {two_hours_on}");
    for line in [
        "tech · conversation 41",
        "committing code · tool 3",
        "reviewer · conversation 42",
        "waiting on ducktape-industries/forge · programs/change/1902",
        "chief · conversation 43",
        &until,
    ] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn opened_with(empty: bool, touch: bool) -> TestAppContext {
    let mut cx = hosted(empty);
    cx.open::<Tasks>();
    in_session(&mut cx, touch);
    cx
}

fn in_session(cx: &mut TestAppContext, touch: bool) {
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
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
    cx.host().handle::<FrameAnswer>(|_| Ok(()));
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            time: NOW,
            block_time_ms: 1_000,
            ..NodeStatus::default()
        })
    });
}

fn routed(touch: bool, route: &str) -> TestAppContext {
    let mut cx = opened_with(false, touch);
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

fn last_step(cx: &TestAppContext) -> Option<view::methods::Navigation> {
    cx.host().requests::<view::methods::HostNavigate>().pop()
}

fn reads_of(cx: &TestAppContext, read: impl Fn(&Query) -> bool) -> usize {
    let asked = cx.host().requests::<Asked<::task::Task>>();
    asked.iter().filter(|query| read(query)).count()
}

fn status_reads(cx: &TestAppContext, word: Status) -> usize {
    reads_of(
        cx,
        |query| matches!(query, Query::NewestInStatus { status, .. } if *status == word),
    )
}

fn listed_rows(cx: &TestAppContext) -> Vec<String> {
    (cx.texts().into_iter())
        .filter(|text| text.starts_with("T-"))
        .collect()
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

fn talk_given(cx: &TestAppContext) -> Given {
    let view::wire::Node::Embed {
        given, body: true, ..
    } = cx.node("task-talk-frame")
    else {
        panic!("the conversation is no embed");
    };
    conversations::frame::decode::<Given>(given).expect("the conversation is handed a given")
}

fn given_rows(cx: &TestAppContext) -> Option<u64> {
    talk_given(cx).rows
}

fn shows_task(cx: &TestAppContext) -> bool {
    cx.find("task-standing").is_some()
}

fn unfold(cx: &mut TestAppContext) {
    cx.simulate_click("task-fold");
    cx.run_until_parked();
}

fn answered(cx: &TestAppContext, ask: u64) -> Vec<u8> {
    let answers = cx.host().requests::<FrameAnswer>();
    let found = answers.into_iter().find(|answer| answer.ask == ask);
    let FrameAnswering { body, .. } = found.unwrap_or_else(|| panic!("ask {ask} unanswered"));
    body
}

fn rows_answered(cx: &mut TestAppContext, ask: u64, asked: RowsAsk) -> Rows {
    let body = conversations::frame::encode(&asked);
    cx.simulate_frame_ask("task-talk-frame", Some(ask), ROWS, body);
    cx.run_until_parked();
    conversations::frame::decode::<Rows>(&answered(cx, ask)).expect("rows decode")
}

fn rows_asked(cx: &mut TestAppContext, ask: u64, after: Option<Vec<u8>>) -> Rows {
    let asked = RowsAsk {
        since: None,
        after,
        limit: 20,
    };
    rows_answered(cx, ask, asked)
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
            Query::NewestInStatus {
                status: Status::Todo,
                ..
            } if seen.load(Ordering::SeqCst) => {
                let mut rows = vec![row(1113, "new task", Status::Todo, "", 99 * DAY)];
                rows.extend(listed());
                Ok(in_status(rows, Status::Todo))
            }
            query => answer(query, false),
        });
    answer_the_host(&cx);
    cx.open::<Tasks>();
    cx.run_until_parked();
    created.store(true, Ordering::SeqCst);
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    assert_eq!(
        listed_rows(&cx),
        [
            "T-1111 · Op cards",
            "T-1113 · new task",
            "T-1112 · halo light proof"
        ]
    );
    let _ = cx.style("bar-1113");
}

fn turns_active(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestInStatus { status, .. } => {
                let mut rows = listed();
                rows[0].status = Status::Active;
                Ok(in_status(rows, status))
            }
            query => answer(query, false),
        });
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
}

fn comes_in(cx: &TestAppContext, row: &str) -> bool {
    let motion = cx.interactivity(row).motion.as_ref();
    let motion = motion.unwrap_or_else(|| panic!("{row} moves where it stands"));
    assert!(motion.moves.is_some(), "{row} slides to a new place");
    assert!(motion.repeat.is_none(), "{row} comes to rest");
    motion.enter.is_some()
}

#[test]
fn a_task_whose_status_moves_comes_into_its_new_section_and_the_rest_slide() {
    for touch in [false, true] {
        let mut cx = opened_with(false, touch);
        for line in ["task-1111", "task-1112", "section-Todo"] {
            assert!(!comes_in(&cx, line), "{line} is read with the list");
        }
        turns_active(&mut cx);
        assert!(comes_in(&cx, "task-1112"));
        for line in ["task-1111", "section-Todo"] {
            assert!(!comes_in(&cx, line), "{line} stands or slides");
        }
    }
}

#[test]
fn a_rows_faces_say_who_takes_part_and_only_a_finger_presses_them() {
    const FACES: &str = "task-1111-people";
    let everyone = "tech, orthory, chief, eddy and others";
    for touch in [false, true] {
        let mut cx = opened_with(false, touch);
        let label = cx.interactivity(FACES).aria.label.clone();
        assert_eq!(label.as_deref(), Some(everyone));
        has(&cx, &["reading the schema"]);
        lacks(&cx, &[everyone]);
        let turn = |cx: &mut TestAppContext, open: bool| match touch {
            true => cx.simulate_click(FACES),
            false => cx.simulate_hover(FACES, open),
        };
        turn(&mut cx, true);
        cx.run_until_parked();
        has(&cx, &[everyone]);
        assert!(!shows_task(&cx), "the row under them is not pressed");
        turn(&mut cx, false);
        cx.run_until_parked();
        lacks(&cx, &[everyone]);
    }
}

/// What the last frame drew anew, by id; an entity has none.
fn parts_drawn(cx: &mut TestAppContext) -> Vec<String> {
    let mut lowered = cx.memos_lowered();
    lowered.retain(|part| !part.starts_with("entity "));
    lowered
}

#[test]
fn pointing_at_one_rows_faces_draws_that_row_and_keeps_the_others() {
    let mut cx = opened_with(false, false);
    cx.simulate_hover("task-1111-people", true);
    cx.run_until_parked();
    assert_eq!(parts_drawn(&mut cx), ["task-1111"]);
    assert!(cx.memos_kept().iter().any(|row| row == "task-1112"));
}

fn handed_to_the_reviewer(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::Task { task: 1111 } => {
                let mut handed = row(1111, "Op cards", Status::Active, "reviewing it", 90 * DAY);
                handed.owner = Some(56);
                Ok(Reply::Task(Some(handed)))
            }
            query => answer(query, false),
        });
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
}

#[test]
fn a_task_handed_over_before_the_reader_flies_from_one_face_to_the_other_once() {
    for touch in [false, true] {
        let mut cx = routed(touch, "1111");
        cx.simulate_resize(1600., 900.);
        cx.run_until_parked();
        unfold(&mut cx);
        has(&cx, &["owner", "tech"]);
        assert!(cx.find("flies").is_none(), "it is hers from the start");
        handed_to_the_reviewer(&mut cx);
        has(&cx, &["reviewer", "tech", "reviewing it"]);
        let flight = cx.interactivity("flies").motion.clone();
        let flight = flight.expect("the task flies across");
        assert!(flight.enter.is_some() && flight.repeat.is_none());
        for face in ["person-21", "person-56", "person-15"] {
            let _ = cx.style(face);
        }
        unfold(&mut cx);
        unfold(&mut cx);
        assert!(cx.find("flies").is_none(), "shown again, it stands still");
    }
}

#[test]
fn a_task_whose_status_moves_changes_section_and_nothing_is_asked_again() {
    let mut cx = opened_with(false, false);
    let asked =
        |cx: &TestAppContext| reads_of(cx, |query| !matches!(query, Query::ParticipantsOf { .. }));
    let before = asked(&cx);
    turns_active(&mut cx);
    assert_eq!(asked(&cx), before);
    assert_eq!(
        listed_rows(&cx),
        ["T-1112 · halo light proof", "T-1111 · Op cards"]
    );
}

#[test]
fn the_list_shows_a_section_per_status_in_order_each_with_its_count_and_done_folded() {
    let cx = opened_with(false, false);
    has(
        &cx,
        &[
            "All",
            "Week",
            "T-1112 · halo light proof",
            "T-1111 · Op cards",
            "reading the schema",
            "1h",
            "Active",
            "Waiting",
            "Todo",
            "Done",
            "Cancelled",
            "1180",
            "41",
        ],
    );
    lacks(&cx, &["todo", "active", "done", "T-1105 · Design boards"]);
    assert_eq!(
        listed_rows(&cx),
        ["T-1111 · Op cards", "T-1112 · halo light proof"]
    );
    for id in ["bar-1112", "bar-1111"] {
        let _ = cx.style(id);
    }
    assert_eq!(status_reads(&cx, Status::Done), 0);
    assert_eq!(status_reads(&cx, Status::Cancelled), 0);
}

#[test]
fn pressing_a_sections_head_opens_or_folds_it_and_the_fold_is_kept() {
    let mut cx = opened_with(false, false);
    cx.simulate_click("section-Done");
    cx.run_until_parked();
    assert_eq!(status_reads(&cx, Status::Done), 1);
    has(&cx, &["T-1105 · Design boards"]);
    cx.simulate_click("section-Active");
    cx.run_until_parked();
    lacks(&cx, &["T-1111 · Op cards"]);
    has(&cx, &["1180", "T-1112 · halo light proof"]);
    let snapshot = cx.snapshot().unwrap();
    let mut restored = hosted(false);
    restored.restore::<Tasks>(&snapshot).unwrap();
    in_session(&mut restored, false);
    has(&restored, &["T-1105 · Design boards"]);
    lacks(&restored, &["T-1111 · Op cards"]);
    assert_eq!(status_reads(&restored, Status::Active), 0);
}

#[test]
fn the_axis_runs_from_the_earliest_shown_opening_to_now_and_a_period_narrows_it() {
    let mut cx = opened_with(false, false);
    has(
        &cx,
        &[&view::design::day(90 * DAY), &view::design::day(NOW)],
    );
    cx.simulate_click("period-Day");
    cx.run_until_parked();
    has(
        &cx,
        &[&view::design::clock(NOW - DAY), &view::design::clock(NOW)],
    );
    lacks(&cx, &[&view::design::day(90 * DAY)]);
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
    assert!(shows_task(&cx), "the task opens beside the list");
    has(&cx, &["T-1112 · halo light proof"]);
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("1111"));
    assert!(
        cx.host().visited(LinkPlace::Window).is_empty(),
        "a plain press turns this frame and opens no window"
    );
}

#[test]
fn a_secondary_press_on_a_row_opens_its_task_in_a_new_window_and_leaves_this_frame_as_it_was() {
    let secondaries = [
        (true, view::Modifiers::command()),
        (false, view::Modifiers::control()),
    ];
    for (command_keys, secondary) in secondaries {
        let mut cx = opened_with(false, false);
        cx.host().handle::<LinkVisit>(|_| Ok(()));
        cx.simulate_command_keys(command_keys);
        cx.simulate_resize(1600., 900.);
        cx.run_until_parked();
        cx.simulate_click_with("task-1111", secondary);
        cx.run_until_parked();
        let link = ducklink::mint("example-0a1b2c3d", ::task::PROGRAM, &["1111"]);
        assert_eq!(cx.host().visited(LinkPlace::Window), Vec::from_iter(link));
        assert!(!shows_task(&cx), "this frame opens no task");
        let showing = cx.host().requests::<HostShowing>();
        assert!(
            !showing.iter().any(|shown| shown == "1111"),
            "this frame stays on what it showed"
        );
    }
}

#[test]
fn every_row_keeps_its_content_height_after_more_load() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestInStatus {
                status: Status::Active,
                page,
            } if page.after.is_none() => Ok(Reply::Tasks(PageResponse {
                height: 140,
                items: vec![
                    row(1111, "Op cards", Status::Active, "", 90 * DAY),
                    row(1110, "Board cleanup", Status::Active, "", 80 * DAY),
                ],
                next: Some(vec![1]),
            })),
            Query::NewestInStatus {
                status: Status::Active,
                ..
            } => Ok(Reply::Tasks(page(vec![row(
                1104,
                "Sessions",
                Status::Active,
                "",
                60 * DAY,
            )]))),
            query => answer(query, false),
        });
    answer_the_host(&cx);
    cx.open::<Tasks>();
    cx.run_until_parked();
    cx.simulate_click("more-Active");
    cx.run_until_parked();
    has(&cx, &["T-1104 · Sessions"]);
    assert_eq!(
        listed_rows(&cx),
        [
            "T-1111 · Op cards",
            "T-1110 · Board cleanup",
            "T-1104 · Sessions",
            "T-1112 · halo light proof"
        ]
    );
    for row in ["task-1111", "task-1110", "task-1104"] {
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
fn a_task_reads_its_head_brief_and_now_over_its_conversation() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    assert!(
        cx.find("participants").is_none() && cx.find("task-links").is_none(),
        "a task opens with its preamble folded"
    );
    assert!(
        talk_given(&cx).latest,
        "and its conversation at its newest message"
    );
    unfold(&mut cx);
    cx.simulate_click("task-links");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "Brief",
            "Ops read as cards",
            "NOW",
            "reading the schema",
            "Specification",
            "T-1112 · halo light proof",
        ],
    );
    let asked = format!(
        "· asked by orthory · opened by chief · {}",
        view::design::date(90 * DAY)
    );
    has(&cx, &["owner", "tech", &asked]);
    for person in ["person-15", "person-17", "person-21"] {
        let _ = cx.style(person);
    }
    assert!(
        cx.find("task-talk-frame").is_some(),
        "the conversation under it"
    );
    assert!(
        given_rows(&cx).is_some(),
        "the conversation is told rows come"
    );
    for gone in ["task-reply", "task-facts", "task-info", "checks-2"] {
        assert!(cx.find(gone).is_none(), "{gone}");
    }
    let titles = cx.host().requests::<HostTitle>();
    assert_eq!(
        titles.last().map(String::as_str),
        Some("🛠️ T-1111 · Op cards")
    );
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("1111"));
}

#[test]
fn every_link_shows_under_its_kind_and_one_with_none_under_other() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    unfold(&mut cx);
    cx.simulate_click("task-links");
    cx.run_until_parked();
    for card in ["link-0-unfold", "link-1-unfold", "link-2-unfold"] {
        assert!(cx.find(card).is_some(), "{card}");
    }
    let texts = cx.texts();
    let at = |text: &str| texts.iter().position(|said| said == text);
    let heads = [at("Related change"), at("Specification"), at("Other")];
    assert!(heads.iter().all(Option::is_some), "{texts:?}");
    assert!(
        heads.is_sorted(),
        "kinds in order, the unkinded last: {texts:?}"
    );
}

#[test]
fn a_link_unfolds_what_it_links_in_place_and_opens_it_in_a_pane() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    unfold(&mut cx);
    cx.simulate_click("task-links");
    cx.run_until_parked();
    assert!(cx.find("link-0").is_none(), "a link starts folded");
    cx.simulate_click("link-0-unfold");
    cx.run_until_parked();
    let view::wire::Node::Embed {
        link, body: false, ..
    } = cx.node("link-0")
    else {
        panic!("the unfolded card holds no frame");
    };
    assert_eq!(link, PAGE_LINK, "the frame shows the linked page");
    cx.simulate_click("link-0-unfold");
    cx.run_until_parked();
    assert!(cx.find("link-0").is_none(), "pressed again, it folds");
    cx.simulate_click("link-0-open");
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Beside), [PAGE_LINK]);
}

#[test]
fn the_conversation_asks_for_rows_and_is_answered_the_steps_a_page_at_a_time() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    let first = rows_asked(&mut cx, 1, None);
    let keys: Vec<&str> = first.items.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "step-7",
            "checks-dd75c25e1f04-duck://example-0a1b2c3d/@ducktape-industries/forge/programs/change/1490",
            "step-3"
        ],
        "the task's messages are its own"
    );
    assert_eq!(first.next, Some(vec![3]));
    let older = rows_asked(&mut cx, 2, first.next.clone());
    let keys: Vec<&str> = older.items.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(keys, ["step-2", "step-1", "step-0"]);
    assert_eq!(older.next, None);
}

#[test]
fn a_thread_the_conversation_asks_to_open_opens_below_and_a_write_reads_the_rows_again() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    let body = conversations::frame::encode(&conversations::frame::ThreadOpen {
        at: conversations::Address::in_thread(::task::resource(1111), None),
        root: 9,
        seq: None,
        landing: false,
    });
    cx.simulate_frame_ask("task-talk-frame", Some(5), THREAD_OPEN, body);
    cx.run_until_parked();
    let opened = conversations::frame::decode::<ThreadOpened>(&answered(&cx, 5));
    assert_eq!(opened, Some(ThreadOpened::Below));
    let before = given_rows(&cx);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::Task { task: 1111 } => {
                let mut stepped = row(1111, "Op cards", Status::Active, "", 90 * DAY);
                stepped.steps += 1;
                Ok(Reply::Task(Some(stepped)))
            }
            query => answer(query, false),
        });
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    assert_ne!(
        given_rows(&cx),
        before,
        "a new revision asks the rows again"
    );
}

fn held(cx: &TestAppContext, line: &str) -> (f32, f32, f32) {
    let hold = cx.hold(line).expect("the pane the line holds");
    (hold.size, hold.min, hold.max)
}

#[test]
fn the_list_beside_a_task_takes_the_width_it_is_dragged_to_within_its_bounds() {
    let side = view::design::width::SIDE as f32;
    let detail = view::design::width::DETAIL as f32;
    let mut cx = hosted(false);
    let tasks = cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.host().stream::<HostRoute>().send("1111".into());
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    assert_eq!(held(&cx, "tasks-list-resize"), (560., side, 1600. - detail));
    cx.simulate_drag("tasks-list-resize", 40., 0.);
    tasks.read(|tasks| assert_eq!(tasks.list_w, 600.));
    assert_eq!(held(&cx, "tasks-list-resize"), (600., side, 1600. - detail));
    cx.simulate_drag("tasks-list-resize", 5000., 0.);
    tasks.read(|tasks| assert_eq!(tasks.list_w, 1600. - detail));
    cx.simulate_drag("tasks-list-resize", -5000., 0.);
    tasks.read(|tasks| {
        assert_eq!(
            tasks.list_w, side,
            "a drag past the edge stops at the least width"
        );
    });
}

#[test]
fn the_panes_keep_their_places_over_a_run_of_widths_with_nothing_drawn_again() {
    let detail = view::design::width::DETAIL as f32;
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    let renders = cx.renders();
    for width in 1400..1600 {
        cx.simulate_resize(width as f32, 900.);
    }
    assert_eq!(cx.renders(), renders);
    let (list, _, most) = held(&cx, "tasks-list-resize");
    assert_eq!((list, most), (1599. * 0.35, 1599. - detail));
    cx.simulate_resize(1200., 900.);
    assert_eq!(
        cx.renders(),
        renders + 1,
        "the list's axis has room for one label fewer"
    );
    cx.simulate_resize(1000., 900.);
    assert!(cx.renders() > renders + 1, "the sessions no longer fit");
    assert!(cx.find("task-sessions-resize").is_none());
}

#[test]
fn a_snapshot_from_before_the_conversation_moved_restores_the_task_it_had_open() {
    #[derive(Default, Serialize, Deserialize)]
    struct Titled {
        title: String,
    }
    #[derive(Default, Serialize, Deserialize)]
    struct Before {
        opened: Option<u32>,
        period: Period,
        task: Reread<Option<Titled>>,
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
    assert!(shows_task(&cx), "the task it had open is drawn");
}

#[test]
fn a_phone_width_shows_the_list_then_the_task_with_back() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    has(&cx, &["T-1112 · halo light proof", "reading the schema"]);
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    assert!(shows_task(&cx), "the task takes the phone's page");
    lacks(&cx, &["T-1112 · halo light proof"]);
    assert!(cx.find("task-talk-frame").is_some());
    assert!(cx.find("tasks-list-resize").is_none());
    cx.simulate_back();
    cx.run_until_parked();
    has(&cx, &["T-1112 · halo light proof"]);
    assert!(!shows_task(&cx), "back on the list");
}

#[test]
fn a_task_a_route_opened_is_named_to_the_host_and_left_by_the_window_s_back() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let named = view::methods::Navigation::Visit(b"1111 1".to_vec());
    assert_eq!(last_step(&cx), Some(named));
    assert_eq!(cx.back_handler(), None, "Back from it is the host's");
    cx.simulate_click("task-page-back");
    cx.run_until_parked();
    assert_eq!(last_step(&cx), Some(view::methods::Navigation::Back));
    assert!(shows_task(&cx), "the host takes Back");
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(Vec::new());
    cx.run_until_parked();
    has(&cx, &["T-1112 · halo light proof"]);
    assert!(!shows_task(&cx), "the host's return leaves the task");
    let root = view::methods::Navigation::Replace(Vec::new());
    assert_eq!(last_step(&cx), Some(root));
}

#[test]
fn a_task_picked_from_the_list_pops_to_the_list_and_replaces_its_visit() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    let named = view::methods::Navigation::Visit(b"1111 1".to_vec());
    assert_eq!(last_step(&cx), Some(named));
    cx.simulate_back();
    cx.run_until_parked();
    let root = view::methods::Navigation::Replace(Vec::new());
    assert_eq!(last_step(&cx), Some(root));
}

#[test]
fn a_route_with_no_task_says_so() {
    let cx = routed(false, "999");
    has(&cx, &["No task 999."]);
    assert!(cx.find("task-talk-frame").is_none());
}

#[test]
fn the_conversation_stays_drawn_from_one_task_to_the_next_and_back() {
    for touch in [false, true] {
        let mut cx = routed(touch, "1188");
        let first = talk_link(&cx);
        cx.host()
            .handle_or_hold::<Asked<::task::Task>>(|query| match query {
                Query::Task { .. } => None,
                query => Some(answer(query, false)),
            });
        let routes = cx.host().stream::<HostRoute>();
        routes.send("1111".into());
        cx.run_until_parked();
        assert!(!shows_task(&cx), "its head is still read");
        let next = talk_link(&cx);
        assert_ne!(next, first);
        cx.host()
            .handle::<Asked<::task::Task>>(|query| answer(query, false));
        cx.host().answer_held::<Asked<::task::Task>>();
        cx.run_until_parked();
        assert!(shows_task(&cx));
        assert_eq!(talk_link(&cx), next);
    }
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
fn every_section_still_reading_says_so_in_a_line_of_its_own() {
    let mut cx = TestAppContext::new();
    named(&cx);
    answer_the_host(&cx);
    cx.host().never::<Asked<::task::Task>>();
    cx.open::<Tasks>();
    cx.run_until_parked();
    for word in ["Active", "Waiting", "Todo"] {
        let line = format!("tasks-reading-{word}");
        assert!(cx.find(&line).is_some(), "{line}");
    }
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
    assert!(shows_task(&cx), "the task opens in the row's place");
}

fn told_by_forge(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<forge::Forge>>(|query| match query {
            forge::Query::Review {
                repo,
                n: 1490,
                id: 4,
            } if repo == "programs" => Ok(forge::Reply::Review {
                height: 140,
                review: forge::Review {
                    id: 4,
                    author: forge::Principal::Account(56),
                    height: 92,
                    time: 92 * DAY,
                    draft: forge::ReviewDraft {
                        commit_oid: "dd75c25e1f04".into(),
                        base_oid: None,
                        verdict: forge::Verdict::Approve,
                        body: "Cards read the schema the program declares.\nNo copy of it is kept."
                            .into(),
                        comments: Vec::new(),
                    },
                },
            }),
            other => panic!("unexpected forge query: {other:?}"),
        });
}

#[test]
fn a_reviews_row_says_what_the_review_said_as_forge_keeps_it() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    let first = rows_asked(&mut cx, 1, None);
    let review = (first.items.iter())
        .find(|row| row.key == "step-3")
        .expect("the review's row");
    assert_eq!(
        review.pieces.last(),
        Some(&conversations::frame::Piece::Text(
            "Cards read the schema the program declares.".into()
        ))
    );
    assert_eq!(
        review.details,
        [vec![conversations::frame::Piece::Text(
            "No copy of it is kept.".into()
        )]]
    );
    rows_asked(&mut cx, 2, None);
    let asked = cx.host().requests::<Asked<forge::Forge>>();
    assert_eq!(
        asked.len(),
        1,
        "a review's words are read once for the task"
    );
}

fn holds(node: &view::wire::Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

#[test]
fn how_a_task_stands_stays_over_a_preamble_that_scrolls_itself_and_a_conversation_that_fills() {
    let mut cx = routed(false, "1188");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    unfold(&mut cx);
    let preamble = format!("task-preamble-{LONG_TASK}");
    for apart in ["task-standing", "task-talk-frame"] {
        assert!(
            !holds(cx.node(&preamble), apart),
            "{apart} stands outside the preamble"
        );
    }
    assert!(cx.find("link-0-unfold").is_none(), "the links start folded");
    cx.simulate_click("task-links");
    cx.run_until_parked();
    let last = format!("link-{}-unfold", LONG_LINKS - 1);
    for part in ["participants", "task-links", "link-0-unfold", &last] {
        assert!(holds(cx.node(&preamble), part), "{part} is in the preamble");
    }
    let scrolled = cx.style("task-preamble-room");
    assert_eq!(
        format!("{:?}", scrolled.overflow.y),
        "Some(Scroll)",
        "a preamble taller than its share scrolls itself"
    );
    assert_eq!(
        view::testing::drawn_px(scrolled.min_size.height),
        Some(0.),
        "and gives way to the conversation"
    );
    let talk = cx.style("task-talk-frame");
    assert_eq!(
        view::testing::drawn_px(talk.min_size.height),
        Some(300.),
        "the conversation keeps a frame's height under it"
    );
    let view::wire::Node::Embed { flows, fits, .. } = cx.node("task-talk-frame") else {
        panic!("the conversation is a frame");
    };
    assert!(
        !*flows && !*fits,
        "the conversation fills its box and scrolls its own messages"
    );
}

#[test]
fn pressing_the_links_head_opens_or_folds_them_and_the_choice_is_kept() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    unfold(&mut cx);
    lacks(&cx, &["Specification"]);
    cx.simulate_click("task-links");
    cx.run_until_parked();
    has(&cx, &["Specification"]);
    let snapshot = cx.snapshot().unwrap();
    let mut restored = hosted(false);
    restored.restore::<Tasks>(&snapshot).unwrap();
    in_session(&mut restored, false);
    restored.host().stream::<HostRoute>().send("1188".into());
    restored.run_until_parked();
    assert!(
        restored.find("link-0-unfold").is_some(),
        "the links stay open on the next task"
    );
    restored.simulate_click("task-links");
    restored.run_until_parked();
    assert!(
        restored.find("link-0-unfold").is_none(),
        "pressed again, they fold"
    );
}

#[test]
fn the_head_folds_the_whole_preamble_and_the_links_keep_their_own_fold() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    unfold(&mut cx);
    cx.simulate_click("task-links");
    cx.run_until_parked();
    has(&cx, &["Specification"]);
    cx.simulate_click("task-fold");
    cx.run_until_parked();
    lacks(&cx, &["Specification"]);
    for folded in ["participants", "task-links"] {
        assert!(
            cx.find(folded).is_none(),
            "{folded} folds with the preamble"
        );
    }
    for kept in ["task-standing", "task-page-open", "task-talk-frame"] {
        assert!(cx.find(kept).is_some(), "{kept} stays");
    }
    let snapshot = cx.snapshot().unwrap();
    let mut restored = hosted(false);
    restored.restore::<Tasks>(&snapshot).unwrap();
    in_session(&mut restored, false);
    restored.host().stream::<HostRoute>().send("1188".into());
    restored.run_until_parked();
    assert!(
        restored.find("participants").is_none(),
        "the fold is kept on the next task"
    );
    restored.simulate_click("task-fold");
    restored.run_until_parked();
    assert!(
        restored.find("link-0-unfold").is_some(),
        "its links are open as they were left"
    );
}

fn talk_link(cx: &TestAppContext) -> String {
    let view::wire::Node::Embed { link, .. } = cx.node("task-talk-frame") else {
        panic!("the conversation is no embed");
    };
    link.clone()
}

#[test]
fn a_route_to_a_message_names_it_to_the_conversation_until_the_frame_takes_it() {
    let mut cx = routed(false, "1188");
    cx.run_until_parked();
    let plain = talk_link(&cx);
    cx.host().stream::<HostRoute>().send("task:1188/620".into());
    cx.run_until_parked();
    let landing = talk_link(&cx);
    assert!(landing.ends_with("/620"), "{landing} names the message");
    cx.host().stream::<HostRoute>().send("1188".into());
    cx.run_until_parked();
    assert_eq!(talk_link(&cx), landing, "the task's own route keeps it");
    let at = conversations::Address::in_thread(::task::resource(LONG_TASK), None);
    let landed = conversations::frame::encode(&Landed { at, seq: 620 });
    cx.simulate_frame_ask("task-talk-frame", None, LANDED, landed);
    cx.run_until_parked();
    assert_eq!(
        talk_link(&cx),
        plain,
        "taken, the link names the conversation alone"
    );
    cx.host().stream::<HostRoute>().send("task:1188/620".into());
    cx.run_until_parked();
    cx.host().stream::<HostRoute>().send("1111".into());
    cx.run_until_parked();
    assert!(
        !talk_link(&cx).ends_with("/620"),
        "another task opens where it stands"
    );
}

fn steps(cx: &TestAppContext) -> Vec<view::methods::Navigation> {
    cx.host().requests::<view::methods::HostNavigate>()
}

#[test]
fn a_link_from_a_task_is_one_visit_be_it_to_another_task_or_to_a_message_of_its_own() {
    use view::methods::Navigation::Visit;
    let mut cx = routed(false, "1188");
    let follow = |cx: &mut TestAppContext, route: &str| {
        cx.host().stream::<HostRoute>().send(route.into());
        cx.run_until_parked();
    };
    follow(&mut cx, "task:1188/620");
    follow(&mut cx, "task:1188/620");
    follow(&mut cx, "1188");
    let two = [b"1188 1", b"1188 2"].map(|place| Visit(place.to_vec()));
    let mut named = steps(&cx);
    named.dedup();
    assert_eq!(named, two, "only the link into the task moved the reader");
    assert_eq!(talk_given(&cx).visit, 2);
    follow(&mut cx, "1111");
    assert_eq!(steps(&cx).last(), Some(&Visit(b"1111 3".to_vec())));
}

#[test]
fn a_task_returned_to_tells_its_conversation_which_visit_it_is_and_lands_nowhere_again() {
    let mut cx = routed(false, "1188");
    let plain = talk_link(&cx);
    cx.host().stream::<HostRoute>().send("task:1188/620".into());
    cx.run_until_parked();
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(b"1188 1".to_vec());
    cx.run_until_parked();
    assert_eq!(talk_given(&cx).visit, 1);
    assert_eq!(talk_link(&cx), plain);
    returns.send(b"1188".to_vec());
    cx.run_until_parked();
    assert!(
        cx.find("task-talk-frame").is_some(),
        "a place named before visits were numbered"
    );
}

#[test]
fn the_host_asking_a_routes_item_hears_its_task() {
    let mut cx = routed(false, "");
    let asks = cx.host().stream::<view::methods::WatchItemAsks>();
    for (ask, route) in [(1, "1169"), (2, "task:1169/620"), (3, "")] {
        let route = route.to_owned();
        asks.send(view::methods::ItemAsk { ask, route });
    }
    cx.run_until_parked();
    let items: Vec<(u64, String)> = (cx.host().requests::<view::methods::AnswerItem>())
        .into_iter()
        .map(|answer| (answer.ask, answer.item))
        .collect();
    let expected = [(1, "1169"), (2, "1169"), (3, "")].map(|(ask, item)| (ask, item.to_owned()));
    assert_eq!(items, expected);
}

#[test]
fn the_pencil_renames_the_tasks_own_title_and_the_field_closes_once_it_lands() {
    use view::methods::Submit;
    let mut cx = routed(false, "1111");
    cx.host()
        .handle::<Submit<::task::Task>>(|_| Ok(view::testing::applied(Vec::new())));
    assert!(cx.find("task-rename").is_none());
    cx.simulate_click("task-rename-start");
    cx.run_until_parked();
    assert!(
        cx.find("task-rename").is_some(),
        "its title's field stands under the head"
    );
    let has_the_keys = |cx: &TestAppContext, id: &str| {
        let held = cx.focused().and_then(|node| node.key());
        held.is_some_and(|held| held == id)
    };
    assert!(has_the_keys(&cx, "task-rename"), "the title can be typed");
    cx.simulate_input("task-rename", "A clearer title");
    cx.simulate_click("task-rename-save");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<::task::Task>>();
    assert!(
        matches!(sent.as_slice(), [::task::Op::Retitle { task: 1111, title }] if title == "A clearer title"),
        "{sent:?}"
    );
    assert!(cx.find("task-renaming").is_none(), "the field goes");
    assert!(
        has_the_keys(&cx, "task-rename-start"),
        "the pencil has them again"
    );
}

#[test]
fn a_refused_rename_stays_open_with_its_reason_and_cancel_lets_it_go() {
    use view::methods::{Submit, Submitted};
    let mut cx = routed(false, "1111");
    cx.host().handle::<Submit<::task::Task>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: view::prelude::Error::new("unauthorized", "only its owner retitles it"),
        })
    });
    cx.simulate_click("task-rename-start");
    cx.run_until_parked();
    cx.simulate_input("task-rename", "Another title");
    cx.simulate_click("task-rename-save");
    cx.run_until_parked();
    assert!(cx.find("task-rename").is_some(), "the field stays");
    assert!(
        (cx.texts().iter()).any(|text| text.to_lowercase().contains("only its owner retitles")),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("task-rename-cancel");
    cx.run_until_parked();
    assert!(cx.find("task-rename").is_none());
    assert!(cx.find("task-rename-start").is_some());
}

#[test]
fn the_sessions_dock_beside_a_wide_conversation_and_fold_at_the_toggle() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    assert!(cx.find("task-sessions").is_some(), "they dock beside it");
    assert!(cx.find("task-sessions-resize").is_some());
    cx.simulate_click("task-sessions-toggle");
    cx.run_until_parked();
    assert!(cx.find("task-sessions").is_none(), "the toggle folds them");
    lacks(&cx, &["tech · conversation 41"]);
    cx.simulate_click("task-sessions-toggle");
    cx.run_until_parked();
    has(&cx, &["tech · conversation 41"]);
}

#[test]
fn on_a_narrow_pane_the_sessions_start_folded_and_pinned_lie_over_the_conversation() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1000., 800.);
    cx.run_until_parked();
    assert!(cx.find("task-sessions").is_none(), "they start folded");
    cx.simulate_click("task-sessions-toggle");
    cx.run_until_parked();
    let look = format!("{:?}", cx.style("task-sessions"));
    assert!(look.contains("Absolute"), "{look}");
    assert!(cx.find("task-sessions-resize").is_none());
    assert!(cx.find("task-talk-frame").is_some());
    cx.simulate_click("task-sessions-toggle");
    cx.run_until_parked();
    assert!(
        cx.find("task-sessions").is_none(),
        "the toggle takes them off"
    );
}

#[test]
fn the_sessions_take_the_width_they_are_dragged_to_within_their_bounds() {
    let side = view::design::width::SIDE as f32;
    let detail = view::design::width::DETAIL as f32;
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    let most = 1600. - 560. - detail;
    assert_eq!(held(&cx, "task-sessions-resize"), (side, side, most));
    cx.simulate_drag("task-sessions-resize", -40., 0.);
    assert_eq!(held(&cx, "task-sessions-resize"), (side + 40., side, most));
    cx.simulate_drag("task-sessions-resize", 5000., 0.);
    assert_eq!(
        held(&cx, "task-sessions-resize"),
        (side, side, most),
        "a drag past the edge stops at the least width"
    );
}

#[test]
fn a_session_nothing_was_said_in_tells_no_time_of_it() {
    let mut cx = opened_with(false, false);
    cx.host()
        .handle::<Asked<harness::Harness>>(|query| match query {
            harness::Query::TurnsNow { .. } => Ok(harness::Reply::TurnsNow(Vec::new())),
            query => {
                let unsaid = harness::BoundConversation {
                    last_time: 0,
                    ..session(44, 21, harness::Asking::Idle)
                };
                let said = session(45, 17, harness::Asking::Idle);
                let items = match query {
                    harness::Query::BoundHere { .. } => vec![unsaid, said],
                    _ => Vec::new(),
                };
                Ok(harness::Reply::BoundHere(harness::PageResponse {
                    height: 1,
                    items,
                    next: None,
                }))
            }
        });
    cx.host().stream::<HostRoute>().send("1111".into());
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    assert!(cx.find("session-44").is_some(), "{:?}", cx.texts());
    let texts = cx.texts().into_iter();
    let timed: Vec<_> = texts.filter(|text| text.contains("last active")).collect();
    let told = design::date(NOW);
    assert!(
        matches!(&timed[..], [only] if only.contains(&told)),
        "{timed:?}"
    );
}

#[test]
fn pressing_a_session_opens_its_conversation_in_a_pane() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    assert!(
        cx.find("session-open-41").is_none(),
        "a session has no open icon of its own"
    );
    cx.simulate_click("session-41");
    cx.run_until_parked();
    let opened = working_view::work_link("example-0a1b2c3d", 21, 41).expect("a session's link");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [opened]);
}

#[test]
fn a_narrow_list_draws_as_many_ticks_as_their_dates_have_room_for() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1000., 800.);
    cx.run_until_parked();
    assert!(cx.find("tick-1").is_some());
    assert!(
        cx.find("tick-2").is_none(),
        "a list 350 wide holds two dates"
    );
}

#[test]
fn a_head_that_moves_nothing_the_list_shows_draws_nothing() {
    let mut cx = opened_with(false, false);
    let renders = cx.renders();
    for second in 1..=30 {
        head_at(&mut cx, NOW + second * 1000);
    }
    assert_eq!(
        cx.renders(),
        renders,
        "thirty heads a second apart moved no age, tick or bar"
    );
    head_at(&mut cx, NOW + DAY);
    assert!(
        cx.renders() > renders,
        "a day on, every age reads otherwise"
    );
}
