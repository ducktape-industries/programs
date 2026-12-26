//! What chat draws before the host has said what frames it, and in a link's card.
use super::*;
use view::Given;
use view::methods::former::FrameGiven;
use view::methods::{FrameLayout, Framing, FramingGiven, HostRoute};

fn is_as_tall_as_may_be(cx: &TestAppContext) -> bool {
    let root = &cx.styles()[cx.root().style().expect("the root is styled")];
    root.size.height.is_some()
}

fn draws_nothing(cx: &TestAppContext) -> bool {
    cx.root().children().is_empty() && !is_as_tall_as_may_be(cx)
}

/// Chat as its host opens it, each thing the host says heard in a turn of its own.
fn heard_in_turn(touch: bool, inline: bool, mut each: impl FnMut(&TestAppContext, &str)) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().stream::<FramingGiven>().unhold();
    cx.open::<Chat>();
    cx.simulate_touch(touch);
    cx.run_until_parked();
    each(&cx, "opened");
    seat(&mut cx);
    each(&cx, "the session heard");
    cx.host().stream::<HostRoute>().send("general/3".to_owned());
    cx.run_until_parked();
    each(&cx, "the route heard");
    let given = Given {
        inline,
        ..Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        hears: false,
        layout: FrameLayout::Fill,
    });
    cx.run_until_parked();
    each(&cx, "the frame heard");
}

#[test]
fn a_card_is_never_as_tall_as_it_may_be_on_the_way_to_its_message() {
    for touch in [false, true] {
        heard_in_turn(touch, true, |cx, now| {
            assert!(!is_as_tall_as_may_be(cx), "touch {touch}, {now}");
            let shows_the_room = cx.find("chat-room-frame").is_some();
            let is_framed = now == "the frame heard";
            assert_eq!(shows_the_room, is_framed, "touch {touch}, {now}");
            assert!(is_framed || draws_nothing(cx), "touch {touch}, {now}");
        });
    }
}

#[test]
fn a_pane_is_filled_once_the_host_says_that_nothing_frames_it() {
    for touch in [false, true] {
        heard_in_turn(touch, false, |cx, now| {
            let is_told = now == "the frame heard";
            assert_eq!(is_as_tall_as_may_be(cx), is_told, "touch {touch}, {now}");
        });
    }
}

#[test]
fn a_host_that_says_nothing_of_frames_shows_chat_as_a_pane() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host()
        .refuse::<FramingGiven>("unknown_request", "unknown request `host.framing`");
    cx.host()
        .refuse::<FrameGiven>("unknown_request", "unknown request `host.framed`");
    cx.open::<Chat>();
    cx.run_until_parked();
    seat(&mut cx);
    assert!(is_as_tall_as_may_be(&cx) && cx.has_text("General"));
}
