//! A page's own conversation framed on a phone, as the page's Discussion sheet embeds it: it fills
//! the frame with its messages and its composer, under no title of its own.
use super::*;
use conversations::frame::Given;
use view::methods::{FrameGiven, Framed};

fn pages_own() -> String {
    let at = Address::of_root_key("ducktape-industries/pages page 7").expect("a page's address");
    conversations::link::path(&at, None).join("/")
}

#[test]
fn a_pages_own_conversation_framed_on_a_phone_draws_its_messages_and_its_composer() {
    let (mut cx, view, _) = opened();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.host().stream::<HostRoute>().send(pages_own());
    cx.host().stream::<FrameGiven>().send(Framed {
        given: conversations::frame::encode(&Given::default()),
        hears: false,
        ..Framed::default()
    });
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.framed);
        assert!(
            !chat.linear(),
            "the page's own conversation fills its frame"
        );
    });
    assert!(cx.has_text("hello"));
    assert!(cx.has_text("a third"));
    assert!(cx.find("send").is_some());
    assert!(cx.find("chat-room-page").is_none());
}

#[test]
fn a_thread_framed_alone_on_a_phone_opens_with_its_root_over_no_replies() {
    let (mut cx, view, _) = opened();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.host().stream::<FrameGiven>().send(Framed {
        given: conversations::frame::encode(&Given::default()),
        hears: false,
        ..Framed::default()
    });
    let thread = crate::place::in_thread(&place(), Some(2));
    let route = conversations::link::path(&thread, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.alone(), Some(2)));
    assert!(cx.has_text("hi there"), "{:?}", cx.texts());
    assert!(cx.find("chat-message-m2-reply-separator").is_some());
    assert!(cx.find("chat-thread-no-replies").is_some());
}
