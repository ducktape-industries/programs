//! A link that names an app, which opens that app's pane.
use view::methods::{HostBefore, HostNavigate, HostReturn, HostRoute, Navigation};

use super::*;
use crate::Place;

fn led(touch: bool, route: &str) -> TestAppContext {
    let mut cx = network(Network {
        touch,
        ..Network::default()
    });
    let routes = cx.host().stream::<HostRoute>();
    routes.send(route.into());
    cx.run_until_parked();
    cx
}

#[test]
fn a_link_that_names_an_app_opens_its_pane() {
    for touch in [false, true] {
        let mut cx = led(touch, CROSSPOND);
        assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
        press(&mut cx, "apps-update");
        let asks = (vote(vec![to(CROSSPOND, NEW_CROSSPOND, 6)]), String::new());
        assert_eq!(started(&cx), [asks]);
    }
}

#[test]
fn on_a_phone_a_link_to_an_app_the_network_no_longer_has_stands_at_the_list() {
    for route in ["example/gone", ""] {
        let mut cx = led(true, route);
        has_none(&cx, &["apps-detail", "apps-app-page"]);
        press(&mut cx, "app-identity");
        assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
    }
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
fn on_a_phone_back_from_an_app_a_link_opened_is_the_windows_and_the_shelf_is_one_press_away() {
    let mut cx = led(true, CROSSPOND);
    assert_eq!(cx.back_handler(), None, "a swipe is the window's too");
    press(&mut cx, "apps-app-page-back");
    assert_eq!(steps(&cx), [visit(CROSSPOND), Navigation::Back]);
    press(&mut cx, "apps-app-page-list");
    has_none(&cx, &["apps-app-page"]);
    assert_eq!(steps(&cx).last(), Some(&visit("")), "a visit of its own");
    press(&mut cx, "app-identity");
    has_none(&cx, &["apps-app-page-list"]);
    goes_back(&mut cx);
    has_none(&cx, &["apps-app-page"]);
    let shelf = Navigation::Replace(Vec::new());
    assert_eq!(steps(&cx).last(), Some(&shelf));
}

#[test]
fn on_a_phone_with_no_visit_before_it_back_from_an_app_leads_to_the_shelf() {
    let mut cx = led(true, CROSSPOND);
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
    has_none(&cx, &["apps-app-page-list"]);
    goes_back(&mut cx);
    has_none(&cx, &["apps-app-page"]);
}

#[test]
fn every_page_the_window_returns_to_is_shown_again() {
    let mut cx = led(true, "identity");
    let returns = cx.host().stream::<HostReturn>();
    for place in [
        Place::Core,
        Place::Halo,
        Place::All,
        Place::App(CROSSPOND.into()),
    ] {
        returns.send(Vec::new());
        cx.run_until_parked();
        has_none(&cx, &["apps-app-page"]);
        returns.send(place.address().into());
        cx.run_until_parked();
        assert!(cx.find("apps-app-page").is_some(), "{place:?}");
        assert_eq!(cx.back_handler(), None, "{place:?}: the window's to leave");
    }
}
