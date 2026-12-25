//! What a waiting task waits on, as a person meets it at a desktop's width and a phone's: the tasks
//! waiting on their own answer lead the list and open where to answer, each waiting row and the line
//! under a waiting task's title say what holds it, and the block that ends a wait takes it away.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ::task::WaitState;

use super::*;

const HOUR: u64 = 3_600_000;
pub(super) const EDDY: u64 = 18;
pub(super) const ASKS_EDDY: u32 = 1720;
const ROOM: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/channel-1";
const ROOM_NAMED: &str = "ducktape-industries/chat · channel-1";
const ANSWER: &str = "Answer in ducktape-industries/chat · channel-1";
const OTHER_TASK: &str = "duck://example-0a1b2c3d/@ducktape-industries/task/1624";
const CHANGE_NAMED: &str = "ducktape-industries/forge · programs/change/1490";

fn waiting(answered: bool) -> Vec<TaskRow> {
    let first = match answered {
        true => Status::Active,
        false => Status::Waiting,
    };
    let rows = [
        (ASKS_EDDY, "Payment words", first),
        (1702, "File preview", Status::Waiting),
        (1638, "Role names", Status::Waiting),
        (1601, "Old roles", Status::Waiting),
        (1590, "Old notices", Status::Waiting),
    ];
    rows.map(|(id, title, status)| row(id, title, status, "", 90 * DAY))
        .to_vec()
}

const KEVIN: u64 = 99;

fn waits() -> Vec<(u32, ::task::Wait)> {
    let wait = |link: &str, awaited, state, hours: u64| ::task::Wait {
        link: link.into(),
        awaited,
        state,
        at: at(21, NOW - hours * HOUR),
    };
    vec![
        (ASKS_EDDY, wait(ROOM, Some(EDDY), WaitState::Waiting, 2)),
        (ASKS_EDDY, wait(CHANGE, None, WaitState::Waiting, 1)),
        (1702, wait(CHANGE, None, WaitState::Waiting, 6)),
        (1638, wait(OTHER_TASK, None, WaitState::Waiting, 5)),
        (1638, wait(ROOM, Some(KEVIN), WaitState::Waiting, 4)),
        (1601, wait(OTHER_TASK, None, WaitState::Unwoken, 3)),
    ]
}

pub(super) fn hosting(answered: Arc<AtomicBool>) -> TestAppContext {
    let cx = hosted(false);
    cx.host().handle::<Asked<::task::Task>>(move |query| {
        let answered = answered.load(Ordering::SeqCst);
        let rows = waiting(answered);
        let picked = |held: &dyn Fn(&TaskRow) -> bool| {
            let rows = rows.iter().filter(|row| held(row)).cloned();
            Ok(Reply::Tasks(page(rows.collect())))
        };
        match query {
            Query::NewestInStatus {
                status: status @ (Status::Active | Status::Waiting),
                ..
            } => picked(&|row| row.status == status),
            Query::Numbered { tasks, .. } => picked(&|row| tasks.contains(&row.id)),
            Query::AwaitedBy { account, .. } => picked(&|row| {
                let asks_eddy = row.id == ASKS_EDDY && account == EDDY;
                let asks_kevin = row.id == 1638 && account == KEVIN;
                asks_kevin || (asks_eddy && !answered)
            }),
            Query::Waits { tasks, .. } => {
                let held = waits().into_iter().filter(|(id, _)| tasks.contains(id));
                Ok(Reply::Waits(page(held.collect())))
            }
            Query::Task { task } => {
                let found = rows.iter().find(|row| row.id == task);
                Ok(Reply::Task(found.cloned()))
            }
            query => answer(query, false),
        }
    });
    cx
}

pub(super) fn seat(cx: &mut TestAppContext, account: Option<u64>, touch: bool) {
    cx.simulate_touch(touch);
    let (width, height) = match touch {
        true => (390., 844.),
        false => (1600., 900.),
    };
    cx.simulate_resize(width, height);
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        account,
        ..Session::default()
    });
    head_at(cx, NOW);
}

pub(super) fn seen_by(account: Option<u64>, touch: bool) -> TestAppContext {
    let mut cx = hosting(Arc::default());
    cx.open::<Tasks>();
    seat(&mut cx, account, touch);
    cx
}

pub(super) fn open_task(cx: &mut TestAppContext, task: u32) {
    cx.host().stream::<HostRoute>().send(task.to_string());
    cx.run_until_parked();
}

#[test]
fn the_tasks_waiting_on_the_readers_answer_lead_the_list_and_open_where_to_answer() {
    for touch in [false, true] {
        let mut cx = seen_by(Some(EDDY), touch);
        has(&cx, &["Waiting on you", ANSWER]);
        let texts = cx.texts();
        let reads_at = |text: &str| texts.iter().position(|shown| shown == text);
        assert!(reads_at("Waiting on you") < reads_at("All"), "{texts:?}");
        assert!(cx.find("yours-1702").is_none(), "it waits on a change");
        cx.simulate_click("yours-1720");
        cx.run_until_parked();
        assert_eq!(cx.host().visited(LinkPlace::Beside), [ROOM]);
        assert!(!shows_task(&cx), "the place opens, not the task");
    }
}

#[test]
fn a_task_waiting_on_two_things_shows_the_first_and_opens_to_a_reader_the_one_they_end() {
    let mut cx = seen_by(Some(KEVIN), false);
    has(&cx, &["Waiting on you", "· T-1624"]);
    cx.simulate_click("yours-1638");
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Beside), [ROOM]);
}

#[test]
fn a_reader_no_task_waits_on_sees_no_section() {
    for account in [None, Some(15)] {
        let cx = seen_by(account, false);
        lacks(&cx, &["Waiting on you", ANSWER]);
        has(&cx, &["T-1720 · Payment words"]);
    }
}

#[test]
fn pressing_the_sections_head_folds_it_and_the_fold_is_kept() {
    let mut cx = seen_by(Some(EDDY), false);
    cx.simulate_click("section-yours");
    cx.run_until_parked();
    has(&cx, &["Waiting on you"]);
    lacks(&cx, &[ANSWER]);
    let snapshot = cx.snapshot().unwrap();
    let mut restored = hosting(Arc::default());
    restored.restore::<Tasks>(&snapshot).unwrap();
    seat(&mut restored, Some(EDDY), false);
    has(&restored, &["Waiting on you"]);
    lacks(&restored, &[ANSWER]);
    restored.simulate_click("section-yours");
    restored.run_until_parked();
    has(&restored, &[ANSWER]);
}

#[test]
fn each_waiting_row_says_what_it_waits_on_and_one_that_names_nothing_is_stopped() {
    for touch in [false, true] {
        let cx = seen_by(None, touch);
        let change = format!("· {CHANGE_NAMED}");
        has(
            &cx,
            &[
                "· eddy’s answer",
                "· T-1624",
                &change,
                "Stopped",
                "Not woken",
            ],
        );
        let ink = |id: &str| format!("{:?}", cx.style(id).background);
        assert_eq!(ink("bar-1720"), ink("bar-1702"));
        for otherwise in ["bar-1590", "bar-1601"] {
            assert_ne!(ink("bar-1720"), ink(otherwise), "{otherwise}");
        }
    }
}

#[test]
fn a_waiting_task_says_under_its_title_what_holds_it_and_a_press_opens_it() {
    let untold = "tech could not be told that this ended:";
    let cases = [
        (
            ASKS_EDDY,
            vec!["Waiting on", "eddy’s answer in", ROOM_NAMED, "2h"],
            ROOM,
        ),
        (1702, vec!["Waiting on", CHANGE_NAMED, "6h"], CHANGE),
        (1601, vec!["Not woken", untold, "T-1624", "3h"], OTHER_TASK),
    ];
    for touch in [false, true] {
        for (task, lines, link) in &cases {
            let mut cx = seen_by(None, touch);
            open_task(&mut cx, *task);
            has(&cx, lines);
            cx.simulate_click("task-wait-0");
            cx.run_until_parked();
            assert_eq!(cx.host().visited(LinkPlace::Beside), [*link]);
        }
    }
}

#[test]
fn an_opened_task_lists_all_it_waits_on_and_each_line_opens_its_own() {
    for touch in [false, true] {
        for (line, link) in [("task-wait-0", OTHER_TASK), ("task-wait-1", ROOM)] {
            let mut cx = seen_by(None, touch);
            open_task(&mut cx, 1638);
            has(&cx, &["T-1624", "5h", ROOM_NAMED, "4h"]);
            cx.simulate_click(line);
            cx.run_until_parked();
            assert_eq!(cx.host().visited(LinkPlace::Beside), [link]);
        }
    }
}

#[test]
fn a_waiting_task_that_names_nothing_says_so_and_opens_nothing() {
    for touch in [false, true] {
        let mut cx = seen_by(None, touch);
        open_task(&mut cx, 1590);
        has(&cx, &["Stopped", "Nothing says what this task waits on."]);
        assert!(!cx.interactivity("task-wait-0").focusable);
    }
}

#[test]
fn the_block_that_ends_a_wait_takes_its_task_out_of_the_section() {
    let answered = Arc::new(AtomicBool::new(false));
    let mut cx = hosting(answered.clone());
    cx.open::<Tasks>();
    seat(&mut cx, Some(EDDY), false);
    open_task(&mut cx, ASKS_EDDY);
    has(&cx, &["Waiting on you", "eddy’s answer in"]);
    answered.store(true, Ordering::SeqCst);
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    lacks(&cx, &["Waiting on you", ANSWER, "eddy’s answer in"]);
    assert!(cx.find("task-wait-0").is_none());
    has(&cx, &["T-1720 · Payment words"]);
}

#[test]
fn on_a_phone_the_line_under_the_title_ages_while_no_list_is_drawn() {
    let mut cx = seen_by(None, true);
    open_task(&mut cx, ASKS_EDDY);
    has(&cx, &["2h"]);
    let renders = cx.renders();
    head_at(&mut cx, NOW + 1000);
    assert_eq!(cx.renders(), renders, "a second moves no age");
    head_at(&mut cx, NOW + HOUR);
    has(&cx, &["3h"]);
}
