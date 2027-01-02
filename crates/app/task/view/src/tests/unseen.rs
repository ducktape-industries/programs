//! The list and an opened task for a person who holds no pointer or does not see the screen: what
//! the keys reach, what each row and head says, and what is told as a task moves or refuses.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use view::prelude::Role;

use super::making::{opened_in, refuses};
use super::waits::{ASKS_EDDY, EDDY, hosting, open_task, seat, seen_by};
use super::*;

pub(super) fn holds_the_keys(cx: &TestAppContext) -> Option<&str> {
    cx.focused()?.key()
}

pub(super) fn is_met(cx: &TestAppContext, key: &str) -> bool {
    cx.interactivity(key).aria.active_descendant
}

fn heard(cx: &TestAppContext, key: &str) -> String {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.expect("a name").to_owned()
}

fn described(cx: &TestAppContext, key: &str) -> String {
    let description = cx.interactivity(key).aria.description.as_deref();
    description.expect("a description").to_owned()
}

pub(super) fn keys(cx: &mut TestAppContext, list: &str, pressed: &[&str]) {
    for key in pressed {
        cx.simulate_key_down(list, key);
        cx.run_until_parked();
    }
}

fn told(cx: &TestAppContext, place: &str) -> Option<(Role, String)> {
    let told = cx.find(place)?.children().first()?.interactivity()?;
    let words = told.aria.label.as_deref()?;
    Some((told.role?, words.to_owned()))
}

#[test]
fn the_list_is_one_stop_of_the_keys_and_the_arrows_open_its_tasks() {
    let mut cx = seen_by(None, false);
    cx.simulate_focus("tasks-list");
    assert!(is_met(&cx, "task-1720"));
    keys(&mut cx, "tasks-list", &["down"]);
    assert!(is_met(&cx, "task-1702") && !is_met(&cx, "task-1720"));
    keys(&mut cx, "tasks-list", &["enter"]);
    has(&cx, &["Waits for programs #1490"]);
    assert_eq!(cx.interactivity("task-1702").aria.selected, Some(true));
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
    cx.simulate_tab(true);
    assert_ne!(holds_the_keys(&cx), Some("tasks-list"));
    cx.simulate_tab(false);
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
}

#[test]
fn a_row_is_named_by_its_task_with_its_status_and_who_is_at_it_and_tells_its_now_last() {
    let cx = opened_with(false, false);
    let name = "Op cards. Under way. tech, at work: committing code";
    assert_eq!(heard(&cx, "task-1111"), name);
    let rest = described(&cx, "task-1111");
    assert!(rest.starts_with("Updated "), "{rest}");
    assert!(rest.ends_with(". reading the schema"), "{rest}");
    let cx = seen_by(None, false);
    assert_eq!(heard(&cx, "task-1720"), "Payment words. Waiting. tech");
    let rest = described(&cx, "task-1720");
    assert!(rest.ends_with(". eddy’s answer"), "{rest}");
}

#[test]
fn a_sections_head_is_a_heading_that_says_its_count_and_whether_it_is_open() {
    let mut cx = opened_with(false, false);
    assert_eq!(
        cx.interactivity("section-done-head").role,
        Some(Role::Heading)
    );
    assert_eq!(heard(&cx, "section-done"), "All finished, 1,180");
    let is_open = |cx: &TestAppContext| cx.interactivity("section-done").aria.expanded;
    assert_eq!(is_open(&cx), Some(false));
    press(&mut cx, "section-done");
    assert_eq!(is_open(&cx), Some(true));
}

#[test]
fn the_arrows_reach_the_fold_button_and_walk_past_what_it_hides() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    cx.simulate_focus("tasks-list");
    let head = "section-active";
    let open = |cx: &TestAppContext| cx.interactivity(head).aria.expanded;
    assert_eq!(
        cx.interactivity("section-active-head").role,
        Some(Role::Heading)
    );
    assert_eq!(cx.interactivity(head).role, Some(Role::Button));
    assert_eq!(open(&cx), Some(true));
    keys(&mut cx, "tasks-list", &["up", "enter"]);
    assert!(is_met(&cx, head));
    assert_eq!(open(&cx), Some(false));
    assert_eq!(heard(&cx, head), "1 under way, 1 being worked on now");
    keys(&mut cx, "tasks-list", &["down"]);
    assert!(is_met(&cx, "section-todo"));
    keys(&mut cx, "tasks-list", &["up", "space", "down"]);
    assert_eq!(open(&cx), Some(true));
    assert!(is_met(&cx, "task-1111"));
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
}

#[test]
fn back_from_a_task_on_a_phone_returns_the_keys_to_its_row() {
    let mut cx = seen_by(None, true);
    cx.simulate_focus("tasks-list");
    keys(&mut cx, "tasks-list", &["down", "enter"]);
    assert!(shows_task(&cx));
    press(&mut cx, "task-page-back");
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
    assert!(is_met(&cx, "task-1702"));
}

#[test]
fn an_opened_task_says_its_title_and_whom_it_waits_for() {
    let mut cx = seen_by(None, false);
    open_task(&mut cx, ASKS_EDDY);
    assert_eq!(heard(&cx, "task-page-open"), "Payment words");
    assert_eq!(
        heard(&cx, "turn-21"),
        "tech. Waits for eddy and programs #1490"
    );
    assert_eq!(cx.interactivity("turn-21").role, Some(Role::Link));
}

#[test]
fn each_thing_a_task_waits_on_is_a_stop_that_says_its_own_and_since_when() {
    let mut cx = seen_by(None, false);
    open_task(&mut cx, 1638);
    details(&mut cx);
    let says = [
        ("task-wait-0", "Waits for another task. Since "),
        ("task-wait-1", "’s answer in a conversation. Since "),
    ];
    for (line, says) in says {
        let waits = heard(&cx, line);
        assert!(waits.starts_with("Waits for "), "{waits}");
        assert!(waits.contains(says), "{waits}");
        assert_eq!(cx.interactivity(line).role, Some(Role::Link));
    }
}

#[test]
fn the_opened_tasks_status_is_told_as_it_moves_and_not_as_it_opens() {
    const PLACE: &str = "tasks-told-1720-true";
    let answered = Arc::new(AtomicBool::new(false));
    let mut cx = hosting(answered.clone());
    cx.open::<Tasks>();
    seat(&mut cx, Some(EDDY), false);
    open_task(&mut cx, ASKS_EDDY);
    assert!(cx.find(PLACE).is_some());
    assert_eq!(told(&cx, PLACE), None);
    answered.store(true, Ordering::SeqCst);
    parts::a_block_moved_it(&mut cx);
    let moved = Some((Role::Status, "Under way. Owner: tech".to_owned()));
    assert_eq!(told(&cx, PLACE), moved);
}

#[test]
fn a_refused_change_cuts_in_with_why() {
    let mut cx = opened_in(Status::Active);
    refuses(&cx, "only its workspace changes it");
    press(&mut cx, "task-done");
    let (role, why) = told(&cx, "tasks-told-1111-true").expect("why it was refused");
    assert_eq!(role, Role::Alert);
    assert!(
        why.to_lowercase().contains("only its workspace changes it"),
        "{why}"
    );
}
