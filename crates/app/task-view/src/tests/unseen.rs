//! The list and an opened task for a person who holds no pointer or does not see the screen: what
//! the keys reach, what each row and head says, and what is told as a task moves or refuses.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use view::prelude::Role;

use super::making::{opened_in, press, refuses};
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
    has(&cx, &["Waiting on"]);
    assert_eq!(cx.interactivity("task-1702").aria.selected, Some(true));
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
    cx.simulate_tab(true);
    assert_ne!(holds_the_keys(&cx), Some("tasks-list"));
    cx.simulate_tab(false);
    assert_eq!(holds_the_keys(&cx), Some("tasks-list"));
}

#[test]
fn a_row_says_all_that_it_shows_and_the_names_its_faces_stand_for() {
    let cx = opened_with(false, false);
    let row = heard(&cx, "task-1111");
    let says = "T-1111, Op cards. Active. With tech, orthory, chief, eddy and others. reading the schema. Opened ";
    assert!(row.starts_with(says), "{row}");
    assert!(row.contains(". Updated "), "{row}");
    let cx = seen_by(Some(EDDY), false);
    let row = heard(&cx, "task-1720");
    assert!(
        row.starts_with("T-1720, Payment words. Waiting, eddy’s answer. "),
        "{row}"
    );
    let row = heard(&cx, "yours-1720");
    let says =
        "T-1720, Payment words. Answer in ducktape-industries/chat, channel-1. Waiting since ";
    assert!(row.starts_with(says), "{row}");
}

#[test]
fn a_sections_head_is_a_heading_that_says_its_count_and_whether_it_is_open() {
    let mut cx = opened_with(false, false);
    assert_eq!(
        cx.interactivity("section-Done-head").role,
        Some(Role::Heading)
    );
    assert_eq!(heard(&cx, "section-Done"), "Done, 1180");
    let is_open = |cx: &TestAppContext| cx.interactivity("section-Done").aria.expanded;
    assert_eq!(is_open(&cx), Some(false));
    press(&mut cx, "section-Done");
    assert_eq!(is_open(&cx), Some(true));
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
fn an_opened_task_says_its_title_and_what_it_waits_on() {
    let mut cx = seen_by(None, false);
    open_task(&mut cx, ASKS_EDDY);
    assert_eq!(heard(&cx, "task-page-open"), "T-1720, Payment words");
    let waits = heard(&cx, "task-wait-0");
    let says = "Waiting on eddy’s answer in ducktape-industries/chat, channel-1. Since ";
    assert!(waits.starts_with(says), "{waits}");
}

#[test]
fn each_thing_a_task_waits_on_is_a_stop_that_says_its_own() {
    let mut cx = seen_by(None, false);
    open_task(&mut cx, 1638);
    let room = "ducktape-industries/chat, channel-1";
    for (line, place) in [("task-wait-0", "T-1624"), ("task-wait-1", room)] {
        let waits = heard(&cx, line);
        assert!(waits.starts_with("Waiting on "), "{waits}");
        assert!(waits.contains(place), "{waits}");
        assert!(waits.contains(". Since "), "{waits}");
        assert_eq!(cx.interactivity(line).role, Some(Role::Button));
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
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    let moved = Some((Role::Status, "Active. Owner: tech".to_owned()));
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
