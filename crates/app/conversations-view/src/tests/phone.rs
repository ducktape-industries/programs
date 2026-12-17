//! A page's own conversation framed on a phone, as the page's Discussion sheet embeds it: it fills
//! the frame with its messages and its composer, under no title of its own.
use super::*;
use conversations::frame::Given;
use view::methods::{Framing, FramingGiven};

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
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&Given::default()),
        hears: false,
        ..Framing::default()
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

fn a_thread_framed_alone_on_a_phone() -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = opened();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&Given::default()),
        hears: false,
        ..Framing::default()
    });
    cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
    cx.run_until_parked();
    view.read(|chat| assert!(!chat.flat(), "a whole page's conversation has threads"));
    (cx, view)
}

#[test]
fn a_thread_framed_alone_on_a_phone_opens_with_its_root_over_no_replies() {
    let (cx, view) = a_thread_framed_alone_on_a_phone();
    view.read(|chat| assert_eq!(chat.alone(), Some(2)));
    assert!(cx.has_text("hi there"), "{:?}", cx.texts());
    assert!(cx.find("chat-message-m2-reply-separator").is_some());
    assert!(cx.find("chat-thread-no-replies").is_some());
}

#[test]
fn a_thread_framed_alone_on_a_phone_fills_the_page_over_its_composer() {
    let (cx, view) = a_thread_framed_alone_on_a_phone();
    let fit = view.read(|chat| chat.list_fit(Pane::Thread(2)));
    assert_eq!(fit, crate::threads_open::ListFit::Fill);
    let rows = list_in(cx.node("chat-thread-messages")).expect("the thread's list");
    assert!(
        matches!(
            rows,
            view::wire::Node::List {
                sizing: view::wire::ListSizingBehavior::Auto,
                ..
            }
        ),
        "the list takes the page's height, not its rows'"
    );
    let style = &cx.styles()[rows.style().expect("the list's style")];
    assert_eq!(style.max_size.height, None, "and stops at no cap");
}

#[test]
fn a_thread_framed_alone_on_a_phone_keeps_its_text_and_files_in_the_composers_share() {
    let (mut cx, view) = a_thread_framed_alone_on_a_phone();
    let key = format!("draft-{}/2", super::threads::room_of(&view));
    super::threads::stage_pictures(&mut cx, &view, &key);
    super::threads::text_and_files_scroll_in_the_composers_share(&cx, &view, &key);
}
