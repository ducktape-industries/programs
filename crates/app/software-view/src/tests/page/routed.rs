//! A link that names an app, which opens that app's pane.
use view::methods::{HostBefore, HostNavigate, HostReturn, HostRoute, Navigation};

use super::releases::{on_release, two_came};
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

#[test]
fn a_link_to_an_app_the_network_does_not_have_says_so_until_the_reader_goes_on() {
    for touch in [false, true] {
        let mut cx = network(Network {
            touch,
            ..Network::default()
        });
        cx.simulate_link_to_nothing("example/gone");
        press(&mut cx, "app-identity");
        has_none(&cx, &[design::OPENS_NOTHING]);
    }
}

#[test]
fn a_link_is_said_to_open_nothing_only_once_the_apps_are_read() {
    let (mut cx, chain) = on_chain(Network {
        otherwise: |cx| cx.host().never::<Asked<Programs>>(),
        ..Network::default()
    });
    let routes = cx.host().stream::<HostRoute>();
    routes.send("example/gone".into());
    cx.run_until_parked();
    has_none(&cx, &[design::OPENS_NOTHING]);
    programs_answer(&cx, chain);
    cx.host().answer_held::<Asked<Programs>>();
    cx.run_until_parked();
    let is_said = cx.find(design::OPENS_NOTHING).is_some();
    assert!(is_said, "{:?}", cx.texts());
}

#[test]
fn a_list_kept_from_before_does_not_say_that_a_link_opens_nothing() {
    let mut cx = network(Network::default());
    let left = cx.snapshot().unwrap();
    cx.host().never::<Tells<tells::Catalog>>();
    cx.restore::<Software>(&left).unwrap();
    cx.host().stream::<HostRoute>().send("example/gone".into());
    cx.run_until_parked();
    assert!(cx.find("app-identity").is_some(), "{:?}", cx.texts());
    has_none(&cx, &[design::OPENS_NOTHING]);
    catalog(&cx, [NEW_PROGRAMS, NEEDS_NEWER, NEEDS_NEWER], Vec::new());
    cx.host().answer_held::<Tells<tells::Catalog>>();
    cx.run_until_parked();
    let is_said = cx.find(design::OPENS_NOTHING).is_some();
    assert!(is_said, "{:?}", cx.texts());
}

#[test]
fn a_link_is_not_said_to_open_nothing_while_a_part_of_the_list_could_not_be_read() {
    type Refuses = fn(&TestAppContext);
    let parts: [(&str, Refuses); 3] = [
        ("apps-offered-refused", |cx| {
            cx.host()
                .refuse::<Tells<tells::Catalog>>("internal", "the node is busy");
        }),
        ("apps-sent-refused", |cx| {
            cx.host()
                .refuse::<Asked<Release>>("internal", "release is behind");
        }),
        ("apps-planned-refused", |cx| {
            cx.host()
                .refuse::<Asked<Valset>>("internal", "valset is behind");
        }),
    ];
    for (refused, otherwise) in parts {
        let mut cx = network(Network {
            otherwise,
            ..on_release(two_came())
        });
        cx.host().stream::<HostRoute>().send("example/gone".into());
        cx.run_until_parked();
        assert!(cx.find(refused).is_some(), "{refused}: {:?}", cx.texts());
        has_none(&cx, &[design::OPENS_NOTHING]);
    }
}

#[test]
fn a_link_opens_an_app_to_add_as_soon_as_what_the_node_offers_could_be_read() {
    for touch in [false, true] {
        let mut cx = network(Network {
            touch,
            otherwise: |cx| {
                cx.host()
                    .refuse::<Tells<tells::Catalog>>("internal", "the node is busy");
            },
            ..Network::default()
        });
        cx.host()
            .stream::<HostRoute>()
            .send("ducktape-industries/chat".into());
        cx.run_until_parked();
        has_none(&cx, &[design::OPENS_NOTHING, "apps-add"]);
        catalog(&cx, [NEW_PROGRAMS, NEEDS_NEWER, NEEDS_NEWER], Vec::new());
        press(&mut cx, "apps-offered-retry");
        assert!(cx.find("apps-add").is_some(), "{:?}", cx.texts());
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
