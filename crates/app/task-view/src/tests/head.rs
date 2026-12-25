//! The opened task's head: it alone says the title, and it holds the buttons.
use view::methods::LinkPlace;
use view::prelude::Role;

use super::*;

const TITLE: &str = "T-1111 · Op cards";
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
fn an_opened_task_says_its_title_once_folded_unfolded_and_while_it_is_renamed() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        assert_eq!(times_said(&cx), 1, "folded: {:?}", cx.texts());
        unfold(&mut cx);
        assert_eq!(times_said(&cx), 1, "unfolded: {:?}", cx.texts());
        cx.simulate_click("task-rename-start");
        cx.run_until_parked();
        assert_eq!(times_said(&cx), 1, "renamed: {:?}", cx.texts());
    }
}

#[test]
fn the_title_opens_the_task_beside_and_the_heads_buttons_stand_with_it() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        for button in ["task-rename-start", "task-fold"] {
            assert!(holds(cx.node("task-page-title"), button), "{button}");
        }
        assert_eq!(cx.interactivity("task-page-open").role, Some(Role::Button));
        cx.simulate_click("task-page-open");
        cx.run_until_parked();
        let opened = "duck://example-0a1b2c3d/@ducktape-industries/task/1111";
        assert_eq!(cx.host().visited(LinkPlace::Beside), [opened]);
    }
}

#[test]
fn the_status_leads_who_does_it_whether_the_details_are_folded_or_not() {
    let mut cx = alone(PANE, false);
    let leads = |cx: &TestAppContext| {
        let texts = cx.texts();
        let status = texts.iter().position(|text| text == "Active");
        status.map(|at| texts[at + 1..at + 3].to_vec())
    };
    let who = Some(vec!["owner".to_owned(), "tech".to_owned()]);
    assert_eq!(leads(&cx), who, "{:?}", cx.texts());
    unfold(&mut cx);
    assert_eq!(leads(&cx), who, "{:?}", cx.texts());
}

#[test]
fn a_finger_finds_the_sessions_beside_the_status_and_leaves_the_title_the_head() {
    for (size, touch, head) in [(PHONE, true, false), (PANE, false, true)] {
        let cx = alone(size, touch);
        let toggle = "task-sessions-toggle";
        assert_eq!(holds(cx.node("task-page-title"), toggle), head);
        assert_eq!(holds(cx.node("task-standing"), toggle), !head);
    }
}
