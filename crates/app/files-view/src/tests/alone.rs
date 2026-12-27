//! A file opened by a link in a wide pane: it has the pane to itself and its path leads to its folder,
//! while a list the reader had opened stays beside what a link in its file leads to.
use view::methods::{HostNavigate, HostRoute, Navigation};

use super::desktop::{answers_held_reads, holds_reads};
use super::*;

const WIDE: f32 = 1440.;

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn a_link_opens(cx: &mut TestAppContext, path: &str) {
    cx.host().stream::<HostRoute>().send(path.into());
    cx.run_until_parked();
}

fn has_a_list(cx: &TestAppContext) -> bool {
    cx.find("files-list").is_some()
}

fn last_step(cx: &TestAppContext) -> Option<Navigation> {
    cx.host().requests::<HostNavigate>().pop()
}

fn alone_in_its_visit() -> Navigation {
    Navigation::Replace(b"home/dev/notes.txt".to_vec())
}

#[test]
fn a_file_a_link_opens_has_the_pane_to_itself_and_its_path_leads_to_its_folder() {
    let net = seeded();
    let mut cx = desktop_at(&net, WIDE);
    a_link_opens(&mut cx, "home/dev/notes.txt");
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert!(!has_a_list(&cx), "{:?}", cx.texts());
    assert!(cx.find("files-folder").is_none(), "{:?}", cx.texts());
    press(&mut cx, "files/crumb:/home/dev");
    assert!(has_a_list(&cx), "{:?}", cx.texts());
    press(&mut cx, "files/entry/notes.txt");
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert!(has_a_list(&cx), "a file pressed in a list keeps it");
    a_link_opens(&mut cx, "home/dev/docs/plan.md");
    assert!(!has_a_list(&cx), "{:?}", cx.texts());
    a_link_opens(&mut cx, "home/dev/docs");
    assert!(has_a_list(&cx), "a folder a link opens is a list");
}

#[test]
fn a_link_in_a_file_keeps_the_list_beside_it_and_brings_none_where_none_stood() {
    let net = with_guide();
    for from_a_list in [true, false] {
        let mut cx = desktop_at(&net, WIDE);
        if from_a_list {
            press(&mut cx, "files/place/home");
            press(&mut cx, "files/entry/docs");
            press(&mut cx, "files/entry/guide.md");
        } else {
            a_link_opens(&mut cx, "home/dev/docs/guide.md");
        }
        assert_eq!(has_a_list(&cx), from_a_list, "{:?}", cx.texts());
        cx.simulate_rich_click("files-markdown-1", 0);
        cx.run_until_parked();
        assert!(cx.has_text(NOTES), "{:?}", cx.texts());
        assert_eq!(has_a_list(&cx), from_a_list, "{:?}", cx.texts());
        if from_a_list {
            let opened = cx.interactivity("files/entry/notes.txt").aria.selected;
            assert_eq!(opened, Some(true), "the list is of its own folder");
        }
    }
}

#[test]
fn a_changed_file_opened_from_a_snapshot_brings_no_list_the_reader_did_not_open() {
    let net = seeded();
    let mut cx = desktop_at(&net, WIDE);
    press(&mut cx, "files/tab/history");
    press(&mut cx, "files/snapshot/3");
    press(&mut cx, "files/change:/home/dev/notes.txt");
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert!(!has_a_list(&cx), "{:?}", cx.texts());
}

#[test]
fn a_link_to_the_file_on_the_screen_takes_the_list_away_in_the_same_visit() {
    let net = seeded();
    let mut cx = desktop_at(&net, WIDE);
    press(&mut cx, "files/place/home");
    press(&mut cx, "files/entry/notes.txt");
    holds_reads(&cx);
    a_link_opens(&mut cx, "home/dev/notes.txt");
    assert!(
        cx.has_text(NOTES),
        "nothing is left to read: {:?}",
        cx.texts()
    );
    assert!(!has_a_list(&cx), "{:?}", cx.texts());
    assert_eq!(last_step(&cx), Some(alone_in_its_visit()));
}

#[test]
fn a_link_into_a_pane_restored_beside_a_list_draws_the_file_alone_in_one_visit() {
    let net = seeded();
    let mut cx = desktop_at(&net, WIDE);
    press(&mut cx, "files/place/home");
    press(&mut cx, "files/entry/notes.txt");
    let left = cx.snapshot().unwrap();
    let steps_before = cx.host().requests::<HostNavigate>().len();
    holds_reads(&cx);
    cx.restore::<Files>(&left).unwrap();
    cx.host().stream::<HostSession>().send(net.session());
    a_link_opens(&mut cx, "home/dev/notes.txt");
    assert!(cx.find("files-file").is_some(), "{:?}", cx.texts());
    assert!(!has_a_list(&cx), "{:?}", cx.texts());
    answers_held_reads(&mut cx, &net);
    assert!(cx.has_text(NOTES), "{:?}", cx.texts());
    assert!(!has_a_list(&cx), "{:?}", cx.texts());
    let steps = cx.host().requests::<HostNavigate>().split_off(steps_before);
    let is_in_place = |step: &Navigation| matches!(step, Navigation::Replace(_));
    assert!(steps.iter().all(is_in_place), "{steps:?}");
    assert_eq!(last_step(&cx), Some(alone_in_its_visit()));
}
