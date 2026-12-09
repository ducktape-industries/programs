//! Threads open beside the room unless the device says below; below, two stay open at once, each
//! under its root with no pane beside the room, and its Replies control folds it again; beside the
//! room one thread replaces the other; the switch is kept on the device; the phone draws it inline.
use super::*;
use view::methods::{self, StoreGet, StoreSet};

pub(super) fn beside_the_room(cx: &mut TestAppContext) {
    cx.host().keep("threads-below", &false);
}

fn below() -> (TestAppContext, Entity<Chat>) {
    opened_with(|cx| cx.host().keep("threads-below", &true))
}

fn nothing_kept() -> (TestAppContext, Entity<Chat>) {
    opened_with(|cx| {
        cx.host().handle::<StoreGet>(|_| Ok(None));
    })
}

fn kept(cx: &TestAppContext) -> Option<bool> {
    let sets = cx.host().requests::<StoreSet>();
    let (_, value) = sets.into_iter().rfind(|(key, _)| key == "threads-below")?;
    Some(methods::decode(&value.expect("a set, not a removal")).unwrap())
}

fn replied(cx: &mut TestAppContext, view: &Entity<Chat>, at: usize, root: u64, reply: u64) {
    cx.update(view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap()[at].reply_count = 1;
        room.threads.insert(
            root,
            Thread {
                root,
                replies: super::ready(vec![MsgRow {
                    thread: Some(root),
                    ..row(reply, 8, &format!("reply {reply}"))
                }]),
                ..Thread::default()
            },
        );
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

fn open_thread(cx: &mut TestAppContext, view: &Entity<Chat>, root: u64) {
    cx.update(view, |chat, _, cx| {
        chat.open_thread(root, cx);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

fn shown(cx: &mut TestAppContext, under: &str, visible: std::ops::Range<usize>) {
    fn list(node: &wire::Node) -> Option<&wire::Node> {
        if matches!(node, wire::Node::List { .. }) {
            return Some(node);
        }
        node.children().iter().find_map(list)
    }
    let wire::Node::List {
        scroll_handler: Some(handler),
        item_count,
        ..
    } = list(cx.find(under).unwrap()).unwrap().clone()
    else {
        panic!("{under} holds a list")
    };
    let end = visible.end.min(item_count);
    cx.simulate_event(wire::Event::ListScroll {
        handler,
        event: wire::ListScroll {
            visible_start: visible.start.min(end),
            visible_end: end,
            count: item_count,
            is_scrolled: false,
            is_following_tail: end >= item_count,
            offset: wire::ListOffset {
                item_ix: visible.start,
                offset_in_item: 0.,
            },
        },
    });
    cx.run_until_parked();
}

fn read_in_thread(view: &Entity<Chat>, root: u64) -> Option<u64> {
    view.read(|chat| {
        let position = chat.reads.places.positions.get("general");
        position.map(|position| position.cursor(Some(root)))
    })
}

fn open_roots(view: &Entity<Chat>) -> Vec<u64> {
    view.read(|chat| {
        chat.room
            .as_ref()
            .unwrap()
            .threads
            .keys()
            .copied()
            .collect()
    })
}

#[test]
fn with_nothing_kept_a_thread_opens_beside_the_room() {
    let (mut cx, view) = nothing_kept();
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().messages.ready_mut().unwrap()[0].reply_count = 1;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-message-m1-replies");
    cx.run_until_parked();
    assert!(
        cx.find("chat-thread-below-1").is_none(),
        "not under its root"
    );
    assert!(
        cx.find("chat-thread-pane").is_some(),
        "in the pane beside the room"
    );
    view.read(|chat| assert!(!chat.threads_open.below(), "the switch reads off"));
}

#[test]
fn a_thread_opens_below_its_message_and_its_replies_control_folds_it() {
    let (mut cx, view) = below();
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().messages.ready_mut().unwrap()[0].reply_count = 1;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-message-m1-replies");
    cx.run_until_parked();
    assert_eq!(open_roots(&view), [1]);
    assert!(cx.find("chat-thread-below-1").is_some(), "under its root");
    assert!(
        cx.find("chat-thread-pane").is_none(),
        "no pane beside the room"
    );
    cx.simulate_click("chat-message-m1-replies");
    cx.run_until_parked();
    assert!(open_roots(&view).is_empty(), "its Replies control folds it");
    assert!(cx.find("chat-thread-below-1").is_none());
}

#[test]
fn an_open_thread_shows_hide_thread_on_its_root_even_with_no_replies() {
    let (mut cx, view) = below();
    cx.update(&view, |chat, _, cx| {
        chat.open_thread(1, cx);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(open_roots(&view), [1]);
    assert!(
        cx.texts()
            .iter()
            .any(|text| text == crate::words::HIDE_THREAD),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("chat-message-m1-replies");
    cx.run_until_parked();
    assert!(open_roots(&view).is_empty(), "Hide thread folds it");
    assert!(
        cx.find("chat-message-m1-replies").is_none(),
        "a root with no replies has no control once its thread is shut"
    );
}

#[test]
fn two_threads_stay_open_below_their_messages() {
    let (mut cx, view) = below();
    replied(&mut cx, &view, 0, 1, 3);
    replied(&mut cx, &view, 1, 2, 4);
    assert_eq!(open_roots(&view), [1, 2]);
    assert!(cx.find("chat-thread-below-1").is_some());
    assert!(cx.find("chat-thread-below-2").is_some());
    assert!(cx.has_text("reply 3"));
    assert!(cx.has_text("reply 4"));
    assert!(cx.find("chat-thread-pane").is_none());
    let edge = cx.interactivity("chat-thread-below-1-edge");
    assert_eq!(edge.role, Some(view::Role::Splitter));
    assert!(edge.focusable, "its height moves by keys too");
}

#[test]
fn a_thread_below_is_read_only_while_its_replies_are_on_screen() {
    let (mut cx, view) = below();
    replied(&mut cx, &view, 0, 1, 900);
    let root_at = view.read(|chat| {
        let drawn = chat.drawn(Pane::Timeline).borrow();
        drawn.keys.iter().position(|key| key == "m1").unwrap()
    });
    shown(&mut cx, "chat-thread-below-1", 0..1);
    shown(&mut cx, "chat-timeline", root_at + 1..root_at + 2);
    let unseen = read_in_thread(&view, 1);
    assert_ne!(
        unseen,
        Some(900),
        "its root scrolled away, its reply stays unread"
    );
    shown(&mut cx, "chat-timeline", root_at..root_at + 1);
    assert_eq!(read_in_thread(&view, 1), Some(900), "on screen, it is read");
}

#[test]
fn a_root_scrolled_back_on_screen_is_read_while_the_tail_stays_followed() {
    let (mut cx, view) = below();
    replied(&mut cx, &view, 0, 1, 900);
    let (rows, root_at) = view.read(|chat| {
        let drawn = chat.drawn(Pane::Timeline).borrow();
        let root_at = drawn.keys.iter().position(|key| key == "m1").unwrap();
        (drawn.keys.len(), root_at)
    });
    shown(&mut cx, "chat-thread-below-1", 0..1);
    shown(&mut cx, "chat-timeline", root_at + 1..rows);
    assert_ne!(read_in_thread(&view, 1), Some(900));
    shown(&mut cx, "chat-timeline", root_at..rows);
    assert_eq!(read_in_thread(&view, 1), Some(900));
}

#[test]
fn a_thread_opened_on_screen_is_read_with_no_new_report_of_the_room() {
    let (mut cx, view) = below();
    let rows = view.read(|chat| chat.drawn(Pane::Timeline).borrow().keys.len());
    shown(&mut cx, "chat-timeline", 0..rows);
    replied(&mut cx, &view, 0, 1, 900);
    shown(&mut cx, "chat-thread-below-1", 0..1);
    assert_eq!(read_in_thread(&view, 1), Some(900));
}

#[test]
fn a_thread_whose_replies_are_dragged_shut_is_not_read() {
    let (mut cx, view) = below();
    let rows = view.read(|chat| chat.drawn(Pane::Timeline).borrow().keys.len());
    shown(&mut cx, "chat-timeline", 0..rows);
    cx.update(&view, |chat, _, cx| {
        chat.threads_open.drag("general", 1, -5000., 1000.);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    replied(&mut cx, &view, 0, 1, 900);
    shown(&mut cx, "chat-thread-below-1", 0..1);
    assert_ne!(read_in_thread(&view, 1), Some(900));
}

#[test]
fn beside_the_room_one_thread_replaces_the_other() {
    let (mut cx, view) = opened();
    open_thread(&mut cx, &view, 1);
    open_thread(&mut cx, &view, 2);
    assert_eq!(open_roots(&view), [2]);
    assert!(cx.find("chat-thread-pane").is_some());
    assert!(cx.find("chat-thread-below-2").is_none());
}

#[test]
fn the_switch_is_kept_on_the_device_and_the_next_thread_opens_beside() {
    let (mut cx, view) = below();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-settings");
    cx.run_until_parked();
    let switch = cx.interactivity("chat-settings-threads-switch");
    assert_eq!(switch.role, Some(view::Role::Switch));
    cx.simulate_click("chat-settings-threads-switch");
    cx.run_until_parked();
    assert_eq!(kept(&cx), Some(false), "kept on the device");
    view.read(|chat| assert!(!chat.threads_open.below()));
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    open_thread(&mut cx, &view, 1);
    assert!(cx.find("chat-thread-pane").is_some());
    assert!(cx.find("chat-thread-below-1").is_none());
}

#[test]
fn the_phone_draws_a_thread_below_its_message() {
    let (mut cx, view) = below();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    replied(&mut cx, &view, 0, 1, 3);
    assert!(cx.find("chat-thread-below-1").is_some());
    assert!(cx.has_text("reply 3"));
    assert!(
        cx.find("chat-thread-page").is_none(),
        "no page over the room"
    );
}

#[test]
fn a_thread_below_scrolls_its_replies_inside_its_cap() {
    let (mut cx, view) = below();
    replied(&mut cx, &view, 0, 1, 3);
    let tallest = view.read(|chat| {
        let pane = chat.layout.pane.as_ref().map_or(0., |pane| pane.height);
        chat.threads_open.tallest("general", 1, pane)
    });
    fn list(node: &wire::Node) -> Option<&wire::Node> {
        if matches!(node, wire::Node::List { .. }) {
            return Some(node);
        }
        node.children().iter().find_map(list)
    }
    let replies = list(cx.node("chat-thread-below-1")).expect("its replies list");
    let style = &cx.styles()[replies.style().expect("the list's style")];
    assert_eq!(
        style.max_size.height,
        Some(px(tallest).into()),
        "the list itself is held to the cap, so it scrolls and says what it shows"
    );
    assert!(
        cx.find("chat-thread-below-1-scroll").is_none(),
        "no second scroller"
    );
}

#[test]
fn a_thread_below_is_one_grey_with_its_root_indented_and_without_a_head() {
    let (mut cx, view) = below();
    replied(&mut cx, &view, 0, 1, 3);
    let grey = cx.style("chat-message-m1-unfolded").background.clone();
    assert!(grey.is_some());
    assert_eq!(
        cx.style("chat-message-m1-card").background,
        grey,
        "the root"
    );
    assert_eq!(cx.style("chat-thread-below-1").background, grey, "the box");
    assert_eq!(cx.style("chat-message-m3-card").background, grey, "a reply");
    assert_ne!(
        cx.style("chat-message-m2-card").background,
        grey,
        "a message with no open thread keeps the room's colour"
    );
    assert_eq!(
        cx.style("chat-thread-below-1").padding.left,
        Some(view::design::space::XL.into())
    );
    assert!(cx.find("chat-thread-below-1-head").is_none());
    assert!(cx.find("chat-thread-below-1-close").is_none());
    let lit = (cx.interactivity("chat-message-m3-card").group_hover.clone())
        .expect("the card lights under the pointer");
    assert_eq!(lit.group.to_string(), "chat-message-m3-row");
    let hovered = cx.styles()[lit.style].background.clone();
    assert!(
        hovered.is_some() && hovered != grey,
        "under the pointer, another grey"
    );
}

#[test]
fn a_selected_root_shows_its_actions_only_under_the_pointer() {
    let (mut cx, view) = below();
    replied(&mut cx, &view, 0, 1, 3);
    cx.simulate_click("chat-message-m1");
    cx.run_until_parked();
    let selected = view.read(|chat| chat.pointed((Pane::Timeline, 1)));
    assert!(
        selected == crate::state::Pointed::Clicked,
        "the root stays selected"
    );
    let strip = cx.style("chat-message-m1-actions");
    assert_eq!(
        strip.visibility,
        view::Styled::invisible(view::StyleRefinement::default()).visibility,
        "hidden away from the pointer"
    );
    let shown = (cx
        .interactivity("chat-message-m1-actions")
        .group_hover
        .clone())
    .expect("shown under the pointer");
    assert_eq!(shown.group.to_string(), "chat-message-m1-row");
}

#[test]
fn keys_typed_in_a_thread_below_stay_in_its_composer() {
    let (mut cx, view) = below();
    replied(&mut cx, &view, 0, 1, 7);
    open_thread(&mut cx, &view, 1);
    cx.simulate_hover("chat-message-m1-row", true);
    cx.simulate_focus("draft-general/1/editor");
    for keystroke in ["e", "backspace", "delete", "space", "down"] {
        cx.simulate_key_down("draft-general/1/editor", keystroke);
    }
    cx.run_until_parked();
    assert!(
        view.read(|chat| chat.menu.is_none()),
        "no Edit, Delete or toolbar"
    );
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "e");
    cx.run_until_parked();
    assert!(
        view.read(|chat| chat.editing().is_some()),
        "the room's own e still edits"
    );
}
