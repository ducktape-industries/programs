//! A call at the opened task: what starts one, who is said to be in it, and the window that joins them.
use calls_trait::{Asked as OfCalls, Held};
use view::methods::{LinkPlace, LinkVisit};

use super::*;

const CALLS: &str = "acme/calls";

/// `joined` talk at task 1111 from now on; a call can be held at no other.
fn talk(cx: &mut TestAppContext, joined: &[u64]) {
    let joined = joined.to_vec();
    cx.host().handle::<Asked<OfCalls>>(move |asked| {
        let calls_trait::Query::At { places } = asked;
        let here = messaging_trait::Address::of(::task::resource(1111));
        let held = |at| {
            let path = vec!["at".to_owned(), "1111".to_owned()];
            let joined = joined.clone();
            (at == here).then(|| Open::of(&Held { joined, path }))
        };
        let held = places.into_iter().map(held).collect();
        Ok(calls_trait::Reply::At(held))
    });
    cx.host().stand::<OfCalls>().moved();
    cx.run_until_parked();
}

/// Task 1111 open for account 15 where a program keeps calls and nobody talks.
fn opened(touch: bool) -> TestAppContext {
    let mut cx = routed(touch, "1111");
    let (width, height) = if touch { (390., 844.) } else { (1600., 900.) };
    cx.simulate_resize(width, height);
    seat_as(&mut cx, 15);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    cx.host().fills(calls_trait::NAME, Some(CALLS));
    talk(&mut cx, &[]);
    cx
}

fn opens(cx: &mut TestAppContext, control: &str) {
    let before = cx.host().visited(LinkPlace::Window).len();
    cx.simulate_click(control);
    cx.run_until_parked();
    let windows = cx.host().visited(LinkPlace::Window);
    let way = ducklink::mint("example#0a1b2c3d", CALLS, &["at", "1111"]);
    assert_eq!(windows.get(before), way.as_ref(), "{control}");
}

#[test]
fn a_call_starts_from_the_head_of_a_task() {
    for touch in [false, true] {
        let mut cx = opened(touch);
        let label = cx.interactivity("call-here").aria.label.as_deref();
        assert_eq!(label, Some("Start a huddle"));
        opens(&mut cx, "call-here");
    }
}

#[test]
fn whoever_opens_a_task_sees_who_talks_there_and_joins() {
    let both = "eddy and tech are in a huddle here";
    for (touch, says) in [(false, both), (true, "eddy and tech")] {
        let mut cx = opened(touch);
        assert!(cx.find("call-line").is_none(), "{:?}", cx.texts());
        talk(&mut cx, &[18, 21]);
        assert!(cx.has_text(says), "{:?}", cx.texts());
        opens(&mut cx, "call-enter");
    }
}

#[test]
fn another_task_shows_nothing_of_a_call_held_at_this_one() {
    let mut cx = opened(false);
    talk(&mut cx, &[18]);
    assert!(cx.find("call-line").is_some());
    route(&mut cx, "1188");
    assert!(cx.find("call-line").is_none(), "{:?}", cx.texts());
    assert!(cx.find("call-here").is_none());
}
