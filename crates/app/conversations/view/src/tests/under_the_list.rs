//! What a person writes in stands under the messages in a place of its own, so whatever makes it
//! taller moves them in the same drawing, and the wheel over it moves them too.
use super::full_width::{IN_THE_THREAD, at_a_desk, at_work};
use super::menus::holds;
use super::*;
use crate::composer::Target;
use view::design::space;
use view::wire::{ElementIdWire, Node};

fn scroller_moved_over(node: &Node, key: &str) -> Option<ElementIdWire> {
    let within = node.children().iter().find(|child| holds(child, key))?;
    let named = within.interactivity().and_then(|on| on.scrolls.clone());
    scroller_moved_over(within, key).or(named)
}

fn field(view: &Entity<Conversation>, thread: Option<u64>) -> String {
    let target = view.read(|chat| Target::to(chat.room.as_ref().expect("a room"), thread));
    format!("{}/editor", target.key())
}

fn is_a_list(cx: &TestAppContext, key: &str) -> bool {
    matches!(cx.node(key), Node::List { .. })
}

#[test]
fn a_rooms_field_stands_after_its_messages_and_the_wheel_over_it_moves_them() {
    for full_width in [true, false] {
        let (cx, view) = at_a_desk(full_width, Talk::new(), |_| {});
        let field = field(&view, None);
        let standing = cx.node("chat-room").children();
        let foot = standing.iter().position(|part| holds(part, &field));
        let foot = foot.expect("what is written stands in the pane");
        assert_eq!(standing[foot].key(), Some("chat-room-composer"));
        assert!(holds(&standing[foot - 1], "chat-message-rows"));
        assert_eq!(cx.style("chat-room-composer").position, None);
        assert_eq!(
            scroller_moved_over(cx.root(), &field),
            Some(ElementIdWire::Name("chat-message-rows".into()))
        );
        assert!(is_a_list(&cx, "chat-message-rows"));
    }
}

#[test]
fn a_rooms_rows_run_on_to_its_field_and_come_to_rest_over_what_covers_them() {
    let (cx, _view) = at_a_desk(false, Talk::new(), |_| {});
    let covered = space::MD;
    assert_eq!(
        cx.style("chat-room-composer").margin.top,
        Some((-covered).into())
    );
    assert_eq!(
        cx.style("chat-message-rows").padding.bottom,
        Some(covered.into())
    );
    assert_eq!(
        cx.style("chat-room-compose").padding.top,
        Some(covered.into()),
        "nothing is drawn over the rows but what stands clear over the field"
    );
}

#[test]
fn the_wheel_over_what_stands_under_a_thread_alone_moves_its_replies() {
    let (works, talk) = (at_work(), Talk::new());
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "the one reply")
    });
    let (mut cx, view) = at_a_desk(true, talk, |cx| works.serve(cx));
    cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.alone(), Some(2)));
    for under_the_replies in [IN_THE_THREAD, &field(&view, Some(2))] {
        assert_eq!(
            scroller_moved_over(cx.root(), under_the_replies),
            Some(ElementIdWire::Name("chat-thread-rows".into())),
            "{under_the_replies}"
        );
    }
    assert!(is_a_list(&cx, "chat-thread-rows"));
}
