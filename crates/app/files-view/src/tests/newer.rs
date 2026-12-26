//! The snapshots a list shows while others come: it stands still, says how many came, and brings
//! them in at a press.
use super::desktop::{answers_held_reads, holds_reads};
use super::*;

const NEWER: &str = "files-newer";
const LIST: &str = "files-snapshots";

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn comes(net: &Network, cx: &mut TestAppContext, message: &str) {
    let ada = net.person("ada");
    let more = put(net, "/shared/more.txt", message.as_bytes());
    commit(net, ada, message, vec![more]);
    cx.run_until_parked();
}

fn listed(cx: &TestAppContext) -> Vec<u64> {
    let is_listed = |seq: &u64| cx.find(&format!("files/snapshot/{seq}")).is_some();
    (1..10).rev().filter(is_listed).collect()
}

#[test]
fn the_history_stands_still_until_what_came_is_asked_for() {
    for (touch, history) in [(false, "files/tab/history"), (true, "files/place/history")] {
        let net = seeded();
        let mut cx = opened_as(&net, net.session(), touch);
        press(&mut cx, history);
        assert_eq!(listed(&cx), [3, 2, 1]);
        assert!(cx.find(NEWER).is_none(), "nothing came yet");
        comes(&net, &mut cx, "One more");
        assert!(cx.has_text("Show 1 new"), "{:?}", cx.texts());
        comes(&net, &mut cx, "And another");
        assert!(cx.has_text("Show 2 new"), "{:?}", cx.texts());
        assert_eq!(listed(&cx), [3, 2, 1]);
        press(&mut cx, NEWER);
        assert_eq!(listed(&cx), [5, 4, 3, 2, 1]);
        assert!(cx.find(NEWER).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn the_newest_snapshots_stand_still_on_places_and_the_history_opens_with_what_came() {
    let net = seeded();
    let mut cx = desktop(&net);
    comes(&net, &mut cx, "One more");
    assert_eq!(listed(&cx), [3, 2, 1]);
    assert!(cx.has_text("Show 1 new"), "{:?}", cx.texts());
    press(&mut cx, "files/tab/history");
    assert_eq!(listed(&cx), [4, 3, 2, 1]);
    assert!(cx.find(NEWER).is_none(), "{:?}", cx.texts());
    comes(&net, &mut cx, "And another");
    assert_eq!(listed(&cx), [4, 3, 2, 1]);
    press(&mut cx, "files/tab/places");
    assert_eq!(listed(&cx), [5, 4, 3, 2, 1]);
}

#[test]
fn on_a_phone_the_row_of_the_history_names_the_newest_snapshot_as_it_comes() {
    let net = seeded();
    let mut cx = phone(&net);
    comes(&net, &mut cx, "One more");
    assert!(cx.has_text("One more"), "{:?}", cx.texts());
}

#[test]
fn the_history_beside_a_snapshot_and_once_it_is_closed_is_as_it_was_left() {
    let net = seeded();
    let mut cx = desktop_at(&net, 1440.);
    press(&mut cx, "files/tab/history");
    press(&mut cx, "files/snapshot/2");
    comes(&net, &mut cx, "One more");
    assert_eq!(listed(&cx), [3, 2, 1]);
    assert!(cx.has_text("Show 1 new"), "{:?}", cx.texts());
    press(&mut cx, "files/tab/history");
    assert!(cx.find("files-snapshot").is_none(), "{:?}", cx.texts());
    assert_eq!(listed(&cx), [3, 2, 1]);
    assert!(cx.has_text("Show 1 new"), "{:?}", cx.texts());
}

#[test]
fn back_from_a_snapshot_on_a_phone_the_history_is_as_it_was_left() {
    let net = seeded();
    let mut cx = phone(&net);
    press(&mut cx, "files/place/history");
    press(&mut cx, "files/snapshot/2");
    comes(&net, &mut cx, "One more");
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(listed(&cx), [3, 2, 1]);
    assert!(cx.has_text("Show 1 new"), "{:?}", cx.texts());
}

#[test]
fn a_history_opened_from_a_folder_waits_for_what_came_and_shows_it_at_once() {
    let net = seeded();
    let mut cx = desktop(&net);
    press(&mut cx, "files/place/home");
    comes(&net, &mut cx, "One more");
    holds_reads(&cx);
    press(&mut cx, "files/tab/history");
    assert!(
        cx.find("files/entry/notes.txt").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("files-coming").is_some());
    answers_held_reads(&mut cx, &net);
    assert_eq!(listed(&cx), [4, 3, 2, 1]);
    assert!(cx.find(NEWER).is_none(), "{:?}", cx.texts());
    assert!(cx.find("files-coming").is_none());
}

#[test]
fn a_press_by_key_leaves_the_keys_at_the_newest_snapshot() {
    let net = seeded();
    let mut cx = desktop(&net);
    press(&mut cx, "files/tab/history");
    comes(&net, &mut cx, "One more");
    cx.simulate_enter(NEWER);
    cx.run_until_parked();
    assert_eq!(cx.focused().and_then(view::wire::Node::key), Some(LIST));
    let newest = cx.interactivity("files/snapshot/4");
    assert!(newest.aria.active_descendant, "{:?}", cx.texts());
}

#[test]
fn what_comes_is_counted_though_a_commit_comes_in_every_block() {
    let net = seeded();
    let mut cx = desktop(&net);
    comes(&net, &mut cx, "Warm up");
    let one_look = cx.reports().len();
    for tick in 0..2 * one_look {
        let tick = format!("Tick {tick}");
        let more = put(&net, "/home/dev/tick.txt", tick.as_bytes());
        commit(&net, net.me(), &tick, vec![more]);
        cx.tick(Vec::new());
    }
    assert!(cx.find(NEWER).is_some(), "{:?}", cx.texts());
    assert!(!cx.has_text("Show 1 new"), "{:?}", cx.texts());
}
