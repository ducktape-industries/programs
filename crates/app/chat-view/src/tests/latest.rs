use super::*;

fn scrolled(cx: &mut TestAppContext, tail: bool, top: usize) {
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
    } = list(cx.find("chat-thread-messages").unwrap())
        .unwrap()
        .clone()
    else {
        panic!("thread scroll route")
    };
    cx.simulate_event(wire::Event::ListScroll {
        handler,
        event: wire::ListScroll {
            visible_start: top.min(item_count - 1),
            visible_end: item_count - usize::from(!tail),
            count: item_count,
            is_scrolled: !tail,
            is_following_tail: tail && top == item_count,
            offset: wire::ListOffset {
                item_ix: top,
                offset_in_item: 0.,
            },
        },
    });
}

#[test]
fn thread_latest_is_local_on_desktop_and_phone() {
    for phone in [false, true] {
        let (mut cx, view) = opened();
        threaded(&cx, 80, |seq| (seq > 1).then_some(1));
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        thread(&mut cx, &view, 1);
        scrolled(&mut cx, true, 80);
        assert!(cx.find("chat-thread-jump-latest-button").is_none());
        scrolled(&mut cx, false, 0);
        assert!(cx.find("chat-thread-jump-latest-button").is_some());
        cx.update(&view, |chat, _, cx| {
            let room = chat.room.as_mut().unwrap();
            room.landed = true;
            room.at_tail = false;
            room.focused = Some((Pane::Thread(1), 2));
            room.threads.get_mut(&1).unwrap().target = 2;
            cx.notify();
        });
        cx.run_until_parked();
        let timeline = scrolled_to(&view, Pane::Timeline);
        cx.simulate_click("chat-thread-jump-latest-button");
        cx.run_until_parked();
        assert!(cx.find("chat-thread-jump-latest-button").is_none());
        assert_eq!(scrolled_to(&view, Pane::Timeline), timeline);
        view.read(|chat| {
            let room = chat.room.as_ref().unwrap();
            assert!(room.landed);
            assert!(!room.at_tail);
            assert!(room.focused.is_none());
            assert_eq!(room.threads.get(&1).unwrap().target, 0);
            let drawn = chat.drawn(Pane::Thread(1)).borrow();
            let (_, state) = drawn.list.as_ref().unwrap();
            assert_eq!(state.logical_scroll_top().item_ix, state.item_count());
            assert_eq!(chat.room.as_ref().unwrap().threads.get(&1).unwrap().root, 1);
        });
    }
}

#[test]
fn thread_paging_follows_only_an_explicit_latest() {
    for latest in [false, true] {
        let (mut cx, view) = opened();
        threaded(&cx, 40, |seq| (seq > 1).then_some(1));
        thread(&mut cx, &view, 1);
        scrolled(&mut cx, false, 0);
        threaded(&cx, 80, |seq| (seq > 1).then_some(1));
        cx.update(&view, |chat, _, cx| {
            let thread = chat.room.as_mut().unwrap().threads.get_mut(&1).unwrap();
            thread.has_more = true;
            thread.next = Some(conversations::replies_after(&room_key("general"), 1, 40));
            cx.notify();
        });
        if latest {
            cx.simulate_click("chat-thread-jump-latest-button");
        } else {
            scrolled(&mut cx, true, 20);
        }
        cx.run_until_parked();
        assert!(cx.find("chat-thread-jump-latest-button").is_none());
        view.read(|chat| {
            let thread = chat.room.as_ref().unwrap().threads.get(&1).unwrap();
            assert_eq!(thread.replies.ready().unwrap().last().unwrap().seq, 80);
            assert!(!thread.has_more);
            let drawn = chat.drawn(Pane::Thread(1)).borrow();
            let (_, state) = drawn.list.as_ref().unwrap();
            let expected = if latest { state.item_count() } else { 20 };
            assert_eq!(state.logical_scroll_top().item_ix, expected);
        });
    }
}
