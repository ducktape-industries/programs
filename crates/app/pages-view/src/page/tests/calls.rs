//! A call at the page shown: what starts one, who is said to be in it, and the window that joins them.
use abi::open::Open;
use calls_trait::{Address, Held};
use view::methods::{LinkPlace, LinkVisit, Query as Asks};

use super::left::{CHAIN, PLANS, at_plans, seated};
use super::*;
use crate::more;

const CALLS: &str = "acme/calls";
const ME: u64 = 15;
/// She is at no page yet, so her name is read first as she talks.
const MAYA: u64 = 77;

fn plans() -> Address {
    Address::of(pages::discussed::resource(PLANS))
}

/// `joined` talk at Plans from now on, and a call can be held at no other page.
fn talk(cx: &mut TestAppContext, joined: &[u64]) {
    let joined = joined.to_vec();
    cx.host().handle::<Asks<calls_trait::Asked>>(move |asked| {
        let calls_trait::Query::At { places } = asked;
        let held = |at: Address| {
            let path = vec!["at".to_owned(), PLANS.to_string()];
            let joined = joined.clone();
            (at == plans()).then(|| Open::of(&Held { joined, path }))
        };
        let held = places.into_iter().map(held).collect();
        Ok(calls_trait::Reply::At(held))
    });
    cx.host().stand::<calls_trait::Asked>().moved();
    cx.run_until_parked();
}

/// Plans open for account 15 where a program keeps calls and nobody talks.
fn opened(touch: bool) -> TestAppContext {
    let (mut cx, _, _) = at_plans();
    let host = cx.host();
    host.handle::<LinkVisit>(|_| Ok(()));
    host.handle::<Asks<identity_role::Contract>>(|asked| {
        let name = |account| match account {
            MAYA => "Maya".to_owned(),
            account => format!("Guest {account}"),
        };
        Ok(identity_role::mock::people(name, &asked).expect("who an account is"))
    });
    host.stream::<HostSession>().send(seated(ME));
    talk(&mut cx, &[]);
    host.fills(calls_trait::NAME, Some(CALLS));
    cx.simulate_touch(touch);
    cx.simulate_resize(if touch { 390. } else { 1600. }, 844.);
    cx
}

fn opens(cx: &mut TestAppContext, control: &str) {
    let before = cx.host().visited(LinkPlace::Window).len();
    cx.simulate_click(control);
    cx.run_until_parked();
    let windows = cx.host().visited(LinkPlace::Window);
    let way = ducklink::mint(CHAIN, CALLS, &["at", &PLANS.to_string()]);
    assert_eq!(windows.get(before), way.as_ref(), "{control}");
}

#[test]
fn a_call_starts_from_the_head_of_a_page_on_a_computer() {
    let mut cx = opened(false);
    let label = cx.interactivity("call-here").aria.label.as_deref();
    assert_eq!(label, Some("Start a huddle"));
    opens(&mut cx, "call-here");
}

#[test]
fn a_call_starts_from_a_pages_menu_on_a_phone() {
    let mut cx = opened(true);
    cx.simulate_click("pages-page-open");
    cx.run_until_parked();
    assert!(cx.has_text("Start a huddle"), "{:?}", cx.texts());
    opens(&mut cx, more::CALL_ITEM);
    assert!(cx.find(more::SHEET).is_none(), "the menu went away");
}

#[test]
fn whoever_opens_a_page_sees_who_talks_there_and_joins() {
    for (touch, says) in [(false, "Maya is in a huddle here"), (true, "Maya")] {
        let mut cx = opened(touch);
        assert!(cx.find("call-line").is_none(), "{:?}", cx.texts());
        talk(&mut cx, &[MAYA]);
        assert!(cx.has_text(says), "{:?}", cx.texts());
        opens(&mut cx, "call-enter");
    }
}

#[test]
fn a_page_that_takes_no_call_shows_nothing_of_one() {
    let mut cx = opened(false);
    let host = cx.host();
    host.handle::<Asks<calls_trait::Asked>>(|asked| {
        let calls_trait::Query::At { places } = asked;
        let none = places.iter().map(|_| None).collect();
        Ok(calls_trait::Reply::At(none))
    });
    host.stand::<calls_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(cx.find("call-here").is_none());
    assert!(cx.find("call-line").is_none());
}
