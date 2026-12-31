//! The page of a vote or a setting in the window's history: whose Back leaves one a link opened, the way
//! from it to its list, and what a return shows.
use valset::{Motion, Setting as Voted};
use view::methods::{
    AnswerItem, HostBefore, HostNavigate, HostReturn, HostShowing, ItemAsk, ItemIs, Navigation,
    WatchItemAsks,
};
use view::testing::TestAppContext;

use super::host::*;
use crate::Operations;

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
    a_link_opens_the_vote_on_chain(touch).0
}

fn a_link_opens_the_vote_on_chain(touch: bool) -> (TestAppContext, Held) {
    on_chain(Net {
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
    assert_eq!(steps(&cx), [visit(""), visit("settings/block-time")]);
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
    reads(&cx, &["wasabi-725bcad1"]);
}

#[test]
fn a_setting_is_a_visit_even_where_operations_shows_a_vote_beside_its_list() {
    let mut cx = a_link_opens_the_vote(false);
    press(&mut cx, "network-to-settings");
    press(&mut cx, "block-time");
    let kept = |place: &str| Navigation::Replace(place.into());
    let stood = [visit(&vote()), kept(""), visit("settings/block-time")];
    assert_eq!(steps(&cx), stood);
    press(&mut cx, BACK);
    reads(&cx, &["wasabi-725bcad1"]);
    assert_eq!(steps(&cx).last(), Some(&kept("")));
}

fn pages_told(cx: &TestAppContext) -> Vec<String> {
    cx.host().requests::<HostShowing>()
}

fn is_redeployed(cx: &mut TestAppContext) {
    let told = pages_told(cx);
    let state = cx.snapshot().expect("the page hands its state over");
    cx.restore::<Operations>(&state).expect("new code takes it");
    reads_again_under_another_key(cx);
    let told_anew = &pages_told(cx)[told.len()..];
    assert_eq!(told_anew, &told[told.len() - 1..]);
}

#[test]
fn the_app_hears_which_page_is_open_and_that_none_is_an_item() {
    let mut cx = open(Net {
        waiting: vec![waits(&MOTION, vec![node_key(1)])],
        touch: true,
        ..Net::default()
    });
    press(&mut cx, &row());
    goes_back(&mut cx);
    press(&mut cx, "network-to-settings");
    press(&mut cx, "block-time");
    let pages = ["", &vote(), "", "settings", "settings/block-time"];
    assert_eq!(pages_told(&cx), pages);
    let route = vote();
    let asks = cx.host().stream::<WatchItemAsks>();
    asks.send(ItemAsk { ask: 4, route });
    cx.run_until_parked();
    let no_item = ItemIs {
        ask: 4,
        item: String::new(),
    };
    assert_eq!(cx.host().requests::<AnswerItem>(), [no_item]);
}

#[test]
fn the_page_a_closed_pane_told_is_a_link_that_opens_it_again() {
    for setting in ["settings/block-time", "settings/logo"] {
        let cx = settings_at(setting);
        assert!(cx.find(PAGE).is_some(), "{setting}: {:?}", cx.texts());
        has_none(&cx, &[view::design::OPENS_NOTHING]);
        assert_eq!(pages_told(&cx), ["", setting]);
    }
}

fn settings_at(route: &str) -> TestAppContext {
    open(Net {
        touch: true,
        route: Some(route.to_owned()),
        ..Net::alone()
    })
}

#[test]
fn new_code_leaves_the_reader_on_the_setting_or_the_vote_they_stood_on() {
    let mut cx = settings(Net {
        touch: true,
        ..Net::alone()
    });
    is_redeployed(&mut cx);
    reads(&cx, &["wasabi-725bcad1"]);
    has_none(&cx, &[PAGE]);
    press(&mut cx, "block-time");
    is_redeployed(&mut cx);
    assert!(cx.find(PAGE).is_some(), "{:?}", cx.texts());
    let kept = Navigation::Replace("settings/block-time".into());
    assert_eq!(steps(&cx).last(), Some(&kept));

    let mut cx = a_link_opens_the_vote(true);
    is_redeployed(&mut cx);
    assert!(cx.find(PAGE).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_vote_that_is_over_as_new_code_comes_stays_on_its_page() {
    let (mut cx, held) = a_link_opens_the_vote_on_chain(true);
    held.borrow_mut().waiting.clear();
    is_redeployed(&mut cx);
    assert!(cx.find(PAGE).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_vote_shown_only_beside_the_list_is_not_what_the_door_opens_on() {
    let (mut cx, held) = a_link_opens_the_vote_on_chain(false);
    press(&mut cx, "network-to-settings");
    press(&mut cx, "network-to-votes");
    let list = Navigation::Replace(Vec::new());
    assert_eq!(steps(&cx).last(), Some(&list));
    held.borrow_mut().waiting.clear();
    is_redeployed(&mut cx);
    reads(&cx, &["Nothing is waiting for approval"]);
}
