//! The way from Approvals to the app's own page of how this device checks who is there.
use super::own::{goes_to, opened, shown_to, tap};
use super::*;
use view::methods::{HostPage, HostPages, HostShow, Place, WatchHostPages};

const ROW: &str = "approvals/check";

fn lists(cx: &mut TestAppContext, keys: &[&str]) {
    let page = |key: &&str| HostPage {
        key: (*key).into(),
        name: "Check it’s you".into(),
        beside: String::new(),
    };
    let pages = keys.iter().map(page).collect();
    cx.host()
        .stream::<WatchHostPages>()
        .hold(HostPages { pages });
    cx.run_until_parked();
}

#[test]
fn approvals_leads_to_the_apps_own_page_by_the_apps_own_name_for_it() {
    for touch in [false, true] {
        let mut cx = opened("approvals", touch, |_| {});
        assert!(cx.find(ROW).is_none(), "{:?}", cx.texts());
        lists(&mut cx, &["networks", "check"]);
        assert!(cx.has_text("Check it’s you"), "{:?}", cx.texts());
        assert!(cx.has_text(say!(by_what_and_when)));
        tap(&mut cx, ROW);
        assert_eq!(
            cx.host().requests::<HostShow>(),
            [Place::Page("check".into())]
        );
    }
}

#[test]
fn an_app_without_that_page_is_offered_no_way_to_it() {
    let mut cx = opened("approvals", false, |_| {});
    lists(&mut cx, &["networks"]);
    assert!(cx.find(ROW).is_none(), "{:?}", cx.texts());
}

#[test]
fn nobody_without_an_account_is_led_there() {
    let mut cx = shown_to(None, ("approvals", false), |_| {});
    lists(&mut cx, &["check"]);
    goes_to(&mut cx, "approvals");
    assert!(cx.find(ROW).is_none(), "{:?}", cx.texts());
}
