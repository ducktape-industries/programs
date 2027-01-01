//! A path a link opens on the phone in a Files not opened before: it stands there from the press on,
//! comes in once whatever is still read, and says why if it does not open.
use view::methods::{HostBefore, HostNavigate, HostRoute, Navigation, Query as Ask};

use super::desktop::{answers_held_reads, holds_reads, holds_the_rows_of_shared};
use super::*;
use crate::finding::FIELD;

fn a_link_opens(cx: &mut TestAppContext, net: &Network, path: &str, touch: bool) {
    cx.host()
        .refuse::<HostRandom>("unsupported", "this host draws no keys");
    let sessions = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Files>();
    cx.simulate_touch(touch);
    sessions.send(net.session());
    routes.send(path.into());
    cx.run_until_parked();
}

fn drawn(cx: &TestAppContext) -> (&'static str, Option<u32>) {
    let screens = ["files-places", "files-folder", "files-file", "files-linked"];
    let mut drawn = screens.into_iter().filter(|key| cx.find(key).is_some());
    let screen = drawn.next().expect("a screen");
    assert_eq!(drawn.next(), None, "one screen at a time");
    (screen, cx.interactivity(screen).page)
}

fn steps(cx: &TestAppContext) -> Vec<Navigation> {
    cx.host().requests::<HostNavigate>()
}

#[test]
fn a_path_a_link_opens_comes_in_once_and_is_read_where_it_stands() {
    for (path, screen, holds) in [
        ("shared/readme.txt", "files-file", "read me"),
        ("shared", "files-folder", "readme.txt"),
    ] {
        let net = seeded();
        let mut cx = TestAppContext::new();
        net.back(&cx.host());
        holds_reads(&cx);
        a_link_opens(&mut cx, &net, path, true);
        assert_eq!(drawn(&cx), ("files-linked", Some(1)), "{:?}", cx.texts());
        assert_eq!(cx.back_handler(), None, "Back is the window's");
        holds_the_rows_of_shared(&cx, &net, true);
        cx.host().answer_held::<Ask<files::Files>>();
        cx.run_until_parked();
        assert_eq!(drawn(&cx), ("files-linked", Some(1)), "its rows are read");
        answers_held_reads(&mut cx, &net);
        assert_eq!(drawn(&cx), (screen, Some(1)));
        assert!(cx.has_text(holds), "{:?}", cx.texts());
        let press = Navigation::Visit(path.as_bytes().to_vec());
        assert_eq!(steps(&cx), [press], "one press is one visit");
    }
}

#[test]
fn back_from_a_path_still_read_with_no_visit_before_leads_to_the_places() {
    let net = seeded();
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    holds_reads(&cx);
    a_link_opens(&mut cx, &net, "shared/readme.txt", true);
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("files-places", Some(0)));
    assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(Vec::new())));
    answers_held_reads(&mut cx, &net);
    assert_eq!(drawn(&cx).0, "files-places", "the read is let go");
}

#[test]
fn a_file_a_link_opened_shows_the_way_to_the_places_and_one_opened_from_there_does_not() {
    let net = seeded();
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    a_link_opens(&mut cx, &net, "shared/readme.txt", true);
    assert_eq!(drawn(&cx), ("files-file", Some(1)));
    cx.simulate_click("files-file-list");
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("files-places", Some(0)));
    let file = Navigation::Visit(b"shared/readme.txt".to_vec());
    assert_eq!(steps(&cx), [file, Navigation::Replace(Vec::new())]);
    cx.simulate_click("files/place/shared");
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("files-folder", Some(1)));
    assert!(cx.find("files-folder-list").is_none(), "Back leads there");
}

#[test]
fn a_path_that_could_not_be_read_says_why_and_is_read_again_where_it_stands() {
    const WHY: &str = "the node is away";
    let net = seeded();
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    cx.host().refuse::<Ask<files::Files>>("unavailable", WHY);
    (cx.host()).refuse::<Ask<files_trait::Asked>>("unavailable", WHY);
    a_link_opens(&mut cx, &net, "shared/readme.txt", true);
    assert_eq!(drawn(&cx), ("files-linked", Some(1)));
    assert!(
        cx.find("files-linked-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("files-note").is_none());
    holds_reads(&cx);
    cx.simulate_click("files-linked-retry");
    cx.run_until_parked();
    assert!(
        cx.find("files-linked-refused").is_none(),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.find("files-linked-reading").is_some(),
        "it is read again"
    );
    answers_held_reads(&mut cx, &net);
    assert_eq!(drawn(&cx), ("files-file", Some(1)));
    assert!(cx.has_text("read me"), "{:?}", cx.texts());
}

#[test]
fn the_places_a_reader_stands_at_stay_until_the_path_a_link_opens_is_read() {
    let net = seeded();
    let mut cx = phone(&net);
    let routes = cx.host().stream::<HostRoute>();
    holds_reads(&cx);
    routes.send("shared/readme.txt".into());
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("files-places", Some(0)));
    answers_held_reads(&mut cx, &net);
    assert_eq!(drawn(&cx), ("files-file", Some(1)));
}

#[test]
fn a_path_still_read_offers_no_search_since_it_may_be_sealed() {
    let net = seeded();
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    holds_reads(&cx);
    a_link_opens(&mut cx, &net, "shared", false);
    assert!(cx.find("files-linked-reading").is_some());
    assert!(cx.find(FIELD).is_none(), "{:?}", cx.texts());
    answers_held_reads(&mut cx, &net);
    assert!(cx.find(FIELD).is_some(), "{:?}", cx.texts());
}
