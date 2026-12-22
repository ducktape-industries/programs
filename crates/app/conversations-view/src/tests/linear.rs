//! A framed conversation of an anchored place is a linear comment list: no Jump to latest, its list
//! inside the body the host gives the frame, and a thread's replies drawn as rows in the flow under
//! their root.
use super::*;
use conversations::frame::Given;
use view::methods::{Framing, FramingGiven};

fn framed(cx: &mut TestAppContext) {
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&Given::default()),
        hears: false,
        ..Framing::default()
    });
    cx.run_until_parked();
}

fn reply(seq: u64, root: u64, author: u64, text: &str) -> MsgRow {
    MsgRow {
        thread: Some(root),
        ..row(seq, author, text)
    }
}

fn off_the_tail(cx: &mut TestAppContext, view: &Entity<Conversation>) {
    cx.update(view, |chat, _, cx| {
        if let Some(room) = &mut chat.room {
            room.at_tail = false;
        }
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_framed_block_conversation_offers_no_jump_to_latest() {
    let (mut cx, view, _) = opened();
    framed(&mut cx);
    off_the_tail(&mut cx, &view);
    view.read(|chat| {
        assert!(chat.linear(), "a framed block conversation is linear");
        assert!(!chat.latest_offered(Pane::Timeline));
    });
    assert!(cx.find("chat-jump-latest").is_none());
}

#[test]
fn the_same_conversation_in_a_pane_of_its_own_keeps_jump_to_latest() {
    let (mut cx, view, _) = opened();
    off_the_tail(&mut cx, &view);
    view.read(|chat| {
        assert!(!chat.linear());
        assert!(chat.latest_offered(Pane::Timeline));
    });
}

fn in_the_box_the_layout_gives(cx: &TestAppContext) {
    assert!(
        cx.style("chat-root").size.height.is_some(),
        "the root fills the box its embedder lays out"
    );
    let rows = cx.style("chat-message-list");
    assert_eq!(
        rows.flex_grow,
        Some(1.),
        "the rows take what the layout leaves them"
    );
    assert_eq!(
        rows.max_size.height, None,
        "no cap measured from the content"
    );
    for measured in ["chat-fit", "chat-room-composer", "chat-room-above"] {
        assert!(
            cx.find(measured).is_none(),
            "{measured} is measured no more"
        );
    }
}

#[test]
fn a_long_framed_thread_overflows_the_box_the_layout_gives_and_a_new_comment_measures_nothing() {
    let talk = Talk::new();
    (talk.rows.borrow_mut()).extend((4..=80).map(|seq| row(seq, 7, &format!("comment {seq}"))));
    let (mut cx, view, _) = open_on(talk.clone(), |_| {});
    cx.simulate_resize(800., 440.);
    framed(&mut cx);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    view.read(|chat| assert!(chat.linear()));
    assert!(
        cx.has_text("comment 80"),
        "the thread lands on its newest comment"
    );
    in_the_box_the_layout_gives(&cx);
    (talk.rows.borrow_mut()).push(row(81, 8, "a comment added below"));
    moved(&mut cx);
    assert!(cx.has_text("a comment added below"));
    in_the_box_the_layout_gives(&cx);
}

#[test]
fn a_framed_block_threads_replies_draw_as_rows_in_its_flow_and_read() {
    let talk = Talk::new();
    talk.replies.borrow_mut().extend([
        reply(4, 2, 8, "a reply under hi"),
        reply(5, 2, 7, "and another one"),
    ]);
    let (mut cx, view, _) = open_on(talk, |_| {});
    framed(&mut cx);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    cx.simulate_viewport(10);
    cx.run_until_parked();
    let open =
        view.read(|chat| (chat.room.as_ref()).is_some_and(|room| room.threads.contains_key(&2)));
    assert!(open, "a root with replies opens its thread below it");
    assert!(cx.has_text("a reply under hi"));
    assert!(cx.has_text("and another one"));
    assert!(
        cx.find("chat-thread-messages").is_none(),
        "the replies are rows of the conversation, not a list of their own"
    );
    view.read(|chat| {
        assert!(
            !chat.on_thread_shade(Pane::Thread(2), 4),
            "a reply in the flow rests on the page, with no box to shade"
        );
        assert!(
            !chat.on_thread_shade(Pane::Timeline, 2),
            "and so does its root"
        );
    });
}

#[test]
fn only_the_comments_on_screen_read_their_replies() {
    let talk = Talk::new();
    (talk.rows.borrow_mut()).extend((4..=80).map(|seq| row(seq, 7, &format!("comment {seq}"))));
    let (mut cx, view, talk) = open_on(talk, |_| {});
    cx.simulate_resize(800., 440.);
    framed(&mut cx);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    let held: Vec<u64> = view.read(|chat| {
        let rows = chat.room.iter().flat_map(|room| room.messages.ready());
        rows.flat_map(|rows| rows.iter().map(|row| row.seq))
            .collect()
    });
    let shown = held.len() - 6..held.len();
    let (above, on_screen) = (held[0], held[shown.start + 4]);
    talk.replies.borrow_mut().extend([
        reply(81, above, 8, "a reply far above"),
        reply(82, on_screen, 8, "a reply on screen"),
    ]);
    moved(&mut cx);
    cx.simulate_range("chat-message-list", shown);
    cx.run_until_parked();
    let read: Vec<u64> = view.read(|chat| {
        (chat.room.iter())
            .flat_map(|room| room.threads.keys().copied())
            .collect()
    });
    assert_eq!(
        read,
        vec![on_screen],
        "a comment far above the screen reads no replies"
    );
}
