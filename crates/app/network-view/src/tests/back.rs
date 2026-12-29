//! The page of a vote or a setting in the window's history: whose Back leaves one a link opened, the way
//! from it to its list, and what a return shows.
use valset::{Motion, Setting as Voted};
use view::methods::{HostBefore, HostNavigate, HostReturn, Navigation};
use view::testing::TestAppContext;

use super::host::*;

const PAGE: &str = "network-pane-page";
const BACK: &str = "network-pane-page-back";
const LIST: &str = "network-pane-page-list";
const MOTION: Motion = Motion::Setting(Voted::BlockTime { millis: 2000 });

fn vote() -> String {
    format!("vote/{}", id(&MOTION))
}

fn row() -> String {
    format!("vote-{}", id(&MOTION))
}

fn a_link_opens_the_vote(touch: bool) -> TestAppContext {
    open(Net {
        waiting: vec![waits(&MOTION, vec![node_key(1)])],
        touch,
        route: Some(vote()),
        ..Net::default()
    })
}

fn steps(cx: &TestAppContext) -> Vec<Navigation> {
    cx.host().requests::<HostNavigate>()
}

fn visit(place: &str) -> Navigation {
    Navigation::Visit(place.into())
}

fn goes_back(cx: &mut TestAppContext) {
    cx.simulate_back();
    cx.run_until_parked();
}

#[test]
fn back_from_a_vote_a_link_opened_is_the_windows_and_its_list_is_one_press_away() {
    let mut cx = a_link_opens_the_vote(true);
    assert_eq!(cx.back_handler(), None, "a swipe is the window's too");
    press(&mut cx, BACK);
    assert_eq!(steps(&cx), [visit(&vote()), Navigation::Back]);
    press(&mut cx, LIST);
    has_none(&cx, &[PAGE]);
    assert_eq!(steps(&cx).last(), Some(&visit("")), "a visit of its own");
    press(&mut cx, &row());
    assert!(cx.find(PAGE).is_some(), "{:?}", cx.texts());
    has_none(&cx, &[LIST]);
    goes_back(&mut cx);
    has_none(&cx, &[PAGE]);
    let list = Navigation::Replace(Vec::new());
    assert_eq!(steps(&cx).last(), Some(&list));
}

#[test]
fn with_no_visit_before_it_back_from_a_vote_leads_to_the_votes() {
    let mut cx = a_link_opens_the_vote(true);
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
    has_none(&cx, &[LIST]);
    goes_back(&mut cx);
    has_none(&cx, &[PAGE]);
    assert!(cx.find(&row()).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_vote_picked_on_the_list_the_view_opened_on_is_a_visit_over_that_list() {
    let mut cx = open(Net {
        waiting: vec![waits(&MOTION, vec![node_key(1)])],
        touch: true,
        ..Net::default()
    });
    press(&mut cx, &row());
    assert!(cx.find(PAGE).is_some(), "{:?}", cx.texts());
    assert_eq!(steps(&cx), [visit(&vote())]);
}

#[test]
fn a_setting_the_window_returns_to_is_shown_again_and_so_is_the_list() {
    let mut cx = settings(Net {
        touch: true,
        ..Net::alone()
    });
    press(&mut cx, "block-time");
    assert_eq!(
        steps(&cx),
        [visit("settings"), visit("settings/block-time")]
    );
    let returns = cx.host().stream::<HostReturn>();
    for (place, shown) in [
        ("", false),
        ("settings/block-time", true),
        ("settings", false),
    ] {
        returns.send(place.into());
        cx.run_until_parked();
        assert_eq!(cx.find(PAGE).is_some(), shown, "{place}");
        assert_eq!(cx.back_handler(), None, "{place}: the window's to leave");
    }
    reads(&cx, &["Network settings"]);
}

#[test]
fn beside_the_list_a_picked_row_and_the_other_screen_are_the_visit_that_stands() {
    let mut cx = a_link_opens_the_vote(false);
    press(&mut cx, "network-to-settings");
    press(&mut cx, "block-time");
    let kept = |place: &str| Navigation::Replace(place.into());
    let stood = [
        visit(&vote()),
        kept("settings"),
        kept("settings/block-time"),
    ];
    assert_eq!(steps(&cx), stood);
}
