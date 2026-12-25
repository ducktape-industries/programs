//! The opened task's head: it alone says the title, which opens the task separately where the task does
//! not fill the screen already, and it holds the way to the details.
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

fn times_said(cx: &TestAppContext) -> usize {
    cx.texts().iter().filter(|text| *text == TITLE).count()
}

#[test]
fn an_opened_task_says_its_title_once_whatever_stands_beside_it() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        assert_eq!(times_said(&cx), 1, "{:?}", cx.texts());
        details(&mut cx);
        assert_eq!(times_said(&cx), 0, "in its place: {:?}", cx.texts());
    }
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    seat_as(&mut cx, 15);
    let its_row_and_its_head = 2;
    assert_eq!(times_said(&cx), its_row_and_its_head);
    details(&mut cx);
    assert!(cx.find("task-details-shut").is_some());
    assert_eq!(times_said(&cx), its_row_and_its_head, "{:?}", cx.texts());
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
