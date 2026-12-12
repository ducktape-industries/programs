//! Reply in thread is offered only where the place's program takes thread replies, as its
//! switches say: a program that turned threads off (quickchat) offers none. Where it is offered,
//! a message's strip carries Open thread whether or not the message has replies.
use super::*;
use conversations::Switch;

fn a_whole_page(talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(talk, |_| {});
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_program_with_threads_on_offers_reply_in_thread() {
    let (_cx, view) = a_whole_page(Talk::new());
    view.read(|chat| assert!(chat.offered(Pane::Timeline, 1).thread));
}

#[test]
fn a_program_that_turned_threads_off_offers_no_reply_in_thread() {
    let talk = Talk::new();
    talk.switches.borrow_mut().push((Switch::Threads, false));
    let (cx, view) = a_whole_page(talk);
    view.read(|chat| assert!(!chat.offered(Pane::Timeline, 1).thread));
    assert!(cx.find("chat-menu-reply").is_none());
}

#[test]
fn a_thread_below_its_message_is_as_tall_as_its_replies_up_to_its_cap() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    let (mut cx, view) = a_whole_page(talk);
    cx.simulate_resize(800., 600.);
    cx.update(&view, |chat, _, cx| chat.toggle_thread(2, cx));
    cx.run_until_parked();
    assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
    let tallest = view.read(|chat| {
        let room = (chat.room.as_ref()).map_or(String::new(), |room| room.id.clone());
        chat.threads_open.tallest(&room, 2, chat.room_height())
    });
    let fit = view.read(|chat| chat.list_fit(Pane::Thread(2)));
    assert_eq!(fit, crate::threads_open::ListFit::Capped(px(tallest)));
    fn list(node: &view::wire::Node) -> Option<&view::wire::Node> {
        if matches!(node, view::wire::Node::List { .. }) {
            return Some(node);
        }
        node.children().iter().find_map(list)
    }
    let replies = list(cx.node("chat-thread-below-2")).expect("its replies list");
    assert!(
        matches!(
            replies,
            view::wire::Node::List {
                sizing: view::wire::ListSizingBehavior::Infer,
                ..
            }
        ),
        "the replies list is sized by its rows, not given the cap as its height"
    );
    let style = &cx.styles()[replies.style().expect("the list's style")];
    assert_eq!(
        style.max_size.height,
        Some(px(tallest).into()),
        "and stops at the cap, where it scrolls"
    );
}

#[test]
fn a_message_with_replies_still_offers_open_thread_on_its_strip() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    let (mut cx, view) = a_whole_page(talk);
    assert!(cx.find("chat-message-m2-replies").is_some());
    cx.simulate_click("chat-message-m2-thread");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.thread(2).is_some()));
}
