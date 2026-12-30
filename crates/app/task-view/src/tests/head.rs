//! The opened task's head: it alone says the title, which opens the task separately where the task does
//! not fill the screen already, and it holds the way to the details. Under the title it says the task's NOW,
//! which nothing else of the opened task says.
use view::prelude::Role;

use super::*;

const TITLE: &str = "Op cards";
const PHONE: (f32, f32) = (390., 844.);
const PANE: (f32, f32) = (700., 900.);

fn alone((width, height): (f32, f32), touch: bool) -> TestAppContext {
    let mut cx = routed(touch, "1111");
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    assert!(cx.find("tasks-list").is_none(), "the task stands alone");
    cx
}

fn times_said(cx: &TestAppContext, words: &str) -> usize {
    cx.texts().iter().filter(|text| *text == words).count()
}

#[test]
fn an_opened_task_says_its_title_once_whatever_stands_beside_it() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        assert_eq!(times_said(&cx, TITLE), 1, "{:?}", cx.texts());
        details(&mut cx);
        path_to(&cx, "task-head", true);
        assert_eq!(times_said(&cx, TITLE), 1, "{:?}", cx.texts());
    }
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    seat_as(&mut cx, 15);
    let its_row_and_its_head = 2;
    assert_eq!(times_said(&cx, TITLE), its_row_and_its_head);
    details(&mut cx);
    assert!(cx.find("task-details-shut").is_some());
    assert_eq!(
        times_said(&cx, TITLE),
        its_row_and_its_head,
        "{:?}",
        cx.texts()
    );
}

#[test]
fn what_the_task_says_now_stands_once_under_its_title_and_is_no_message() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        reads_in_order(&cx, &[TITLE, SAID_NOW, "tech"]);
        assert!(holds(cx.node("task-head"), "task-now"));
        assert_eq!(times_said(&cx, SAID_NOW), 1, "{:?}", cx.texts());
        let newest = rows_asked(&mut cx, 1, None);
        let oldest = rows_asked(&mut cx, 2, newest.next);
        assert_eq!(oldest.reached, Some(0), "down to the first step");
        for row in newest.items.iter().chain(&oldest.items) {
            let says_it = format!("{row:?}").contains(SAID_NOW);
            assert!(!says_it, "{row:?}");
        }
    }
}

#[test]
fn a_task_that_says_nothing_now_has_its_turns_right_under_its_title() {
    let mut cx = alone(PHONE, true);
    route(&mut cx, "1188");
    assert!(shows_task(&cx));
    assert!(cx.find("task-now").is_none());
}

#[test]
fn what_the_task_says_now_is_pressed_as_the_markdown_it_is_written_in() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        route(&mut cx, "1188");
        cx.host()
            .handle::<Asked<::task::Task>>(|query| match query {
                Query::Task { task: 1111 } => {
                    let now = format!("**Merged** in {CHANGE}");
                    let task = row(1111, TITLE, Status::Active, &now, 90 * DAY);
                    Ok(Reply::Task(Some(task)))
                }
                query => answer(query, false),
            });
        route(&mut cx, "1111");
        lacks(&cx, &["**Merged**", CHANGE]);
        cx.simulate_rich_click("task-now-words-0", 0);
        cx.run_until_parked();
        assert_eq!(cx.host().visited(LinkPlace::Here), [CHANGE]);
    }
}

#[test]
fn the_title_opens_the_task_separately_and_the_way_to_its_details_stands_over_it() {
    let mut cx = alone(PANE, false);
    assert!(holds(cx.node("task-head"), "task-details-open"));
    assert_eq!(cx.interactivity("task-title").role, Some(Role::Heading));
    assert_eq!(cx.interactivity("task-page-open").role, Some(Role::Button));
    press(&mut cx, "task-page-open");
    let opened = "duck://example-0a1b2c3d/@ducktape-industries/task/1111";
    assert_eq!(cx.host().visited(LinkPlace::Beside), [opened]);
}

#[test]
fn on_a_phone_which_the_task_fills_already_the_title_takes_no_press() {
    let cx = alone(PHONE, true);
    assert!(holds(cx.node("task-page-title"), "task-details-open"));
    assert_eq!(cx.interactivity("task-title").role, Some(Role::Heading));
    assert!(cx.find("task-page-open").is_none());
}
