//! The embedder numbers the visits it shows (`Given::visit`). A visit shown again stands the reader
//! at the row they left it at, whatever links took the same place elsewhere meanwhile, and whether
//! the route or the number comes first.
use super::shared_replies::talk_with_roots;
use super::threads::{list_of_shows, list_shows};
use super::*;
use conversations::frame::Given;

const NEWEST: u64 = 40;

fn shows(cx: &mut TestAppContext, visit: u64) {
    let given = conversations::frame::encode(&Given {
        visit,
        ..Given::default()
    });
    cx.host()
        .stream::<view::methods::FramingGiven>()
        .send(view::methods::Framing {
            given,
            hears: true,
            ..Default::default()
        });
    cx.run_until_parked();
}

fn routes(cx: &mut TestAppContext, at: &Address, seq: Option<u64>) {
    let route = conversations::link::path(at, seq).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
}

fn goes(cx: &mut TestAppContext, at: &Address, seq: Option<u64>, visit: u64, route_first: bool) {
    if route_first {
        routes(cx, at, seq);
    }
    shows(cx, visit);
    if !route_first {
        routes(cx, at, seq);
    }
}

fn room() -> Address {
    Address::of(a_page())
}

fn thread(root: u64) -> Address {
    crate::place::in_thread(&room().place_key(), Some(root))
}

const THREAD: &str = "chat-thread-messages";

fn top(view: &Entity<Conversation>, pane: Pane) -> u64 {
    view.read(|chat| {
        let drawn = chat.drawn(pane);
        let drawn = drawn.borrow();
        let (_, list) = drawn.list.as_ref().expect("the pane's list");
        let messages = &drawn.folded.as_ref().expect("its rows").messages;
        let below = &drawn.keys[list.logical_scroll_top().item_ix..];
        let top = below
            .iter()
            .find_map(|key| messages.iter().find(|message| &message.id == key));
        top.expect("a message at the top").seq
    })
}

fn opened_at(at: &Address, talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, &talk);
    let view = cx.open::<Conversation>();
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    goes(&mut cx, at, None, 1, false);
    (cx, view)
}

#[test]
fn a_room_left_by_a_link_within_it_stands_where_it_was_left() {
    let (mut cx, view) = opened_at(&room(), talk_with_roots(NEWEST));
    list_shows(&mut cx, 3..9);
    let left = top(&view, Pane::Timeline);
    goes(&mut cx, &room(), Some(left + 12), 2, true);
    list_shows(&mut cx, 11..17);
    routes(&mut cx, &room(), None);
    assert_ne!(top(&view, Pane::Timeline), left);
    shows(&mut cx, 1);
    assert_eq!(top(&view, Pane::Timeline), left);
    let focused = view.read(|chat| chat.room.as_ref().and_then(|room| room.focused));
    assert_eq!(focused, None, "it lands on nothing again");
}

#[test]
fn a_room_reached_twice_gives_each_visit_back_its_own_row_from_another_place() {
    for route_first in [true, false] {
        let (mut cx, view) = opened_at(&room(), talk_with_roots(NEWEST));
        list_shows(&mut cx, 3..9);
        let first = top(&view, Pane::Timeline);
        goes(&mut cx, &room(), Some(first + 12), 2, route_first);
        list_shows(&mut cx, 11..17);
        let second = top(&view, Pane::Timeline);
        assert_ne!(first, second);
        goes(&mut cx, &at(), None, 3, route_first);
        goes(&mut cx, &room(), None, 2, route_first);
        assert_eq!(top(&view, Pane::Timeline), second);
        shows(&mut cx, 1);
        assert_eq!(top(&view, Pane::Timeline), first);
    }
}

#[test]
fn a_visit_whose_link_moved_no_list_stands_where_the_one_before_it_did() {
    let (mut cx, view) = opened_at(&room(), talk_with_roots(NEWEST));
    list_shows(&mut cx, 3..9);
    let left = top(&view, Pane::Timeline);
    goes(&mut cx, &room(), Some(left + 1), 2, true);
    routes(&mut cx, &room(), None);
    goes(&mut cx, &room(), Some(left + 12), 3, true);
    list_shows(&mut cx, 11..17);
    routes(&mut cx, &room(), None);
    assert_ne!(top(&view, Pane::Timeline), left);
    for visit in [2, 1] {
        shows(&mut cx, visit);
        assert_eq!(top(&view, Pane::Timeline), left, "visit {visit}");
    }
}

fn two_long_threads() -> Talk {
    let talk = Talk::new();
    let reply = |seq: u64| MsgRow {
        thread: Some(1 + seq % 2),
        ..row(seq, 8, "a reply")
    };
    *talk.replies.borrow_mut() = (4..=43).map(reply).collect();
    talk
}

#[test]
fn a_thread_left_by_a_link_to_another_stands_where_it_was_left() {
    for route_first in [true, false] {
        let (mut cx, view) = opened_at(&thread(1), two_long_threads());
        let first = Pane::Thread(1);
        list_of_shows(&mut cx, THREAD, 5..9);
        let left = top(&view, first);
        goes(&mut cx, &thread(2), Some(29), 2, route_first);
        routes(&mut cx, &thread(2), None);
        goes(&mut cx, &thread(1), Some(42), 3, route_first);
        list_of_shows(&mut cx, THREAD, 14..18);
        assert_ne!(top(&view, first), left);
        routes(&mut cx, &thread(1), None);
        goes(&mut cx, &thread(2), None, 2, route_first);
        goes(&mut cx, &thread(1), None, 1, route_first);
        assert_eq!(top(&view, first), left);
    }
}
