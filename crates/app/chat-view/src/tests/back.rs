//! Back in an open room: a route leaves a waypoint, Back returns to it in both shells, and a room
//! picked from the list starts the trail over.
use super::*;

fn boot(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    threaded(&cx, 300, |seq| (11..=200).contains(&seq).then_some(10));
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    match touch {
        true => cx.simulate_resize(390., 844.),
        false => cx.simulate_resize(1280., 800.),
    }
    seat(&mut cx);
    (cx, view)
}

fn route(cx: &mut TestAppContext, route: &str) {
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(route.to_owned());
    cx.run_until_parked();
}

fn press_back(cx: &mut TestAppContext, touch: bool) {
    match touch {
        true => cx.simulate_back(),
        false => cx.simulate_click("chat-room-back"),
    }
    cx.run_until_parked();
}

fn room_shown(view: &Entity<Chat>) -> Option<String> {
    view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()))
}

fn trail_len(view: &Entity<Chat>) -> usize {
    view.read(|chat| chat.trail.len())
}

fn back_to(cx: &TestAppContext, touch: bool) -> Option<String> {
    let key = match touch {
        true => "chat-room-page-back",
        false => "chat-room-back",
    };
    cx.find(key)?;
    let to = cx.interactivity(key).aria.description.as_ref();
    to.map(|to| to.to_string())
}

fn to_list() -> Option<String> {
    Some(crate::words::CHANNELS.to_owned())
}

#[test]
fn a_route_to_another_room_goes_back_to_the_room_it_left() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/250");
        assert_eq!(trail_len(&view), 0, "no room was shown to leave");
        assert_eq!(back_to(&cx, touch), to_list());
        route(&mut cx, "design/260");
        assert_eq!(room_shown(&view).as_deref(), Some("design"));
        assert_eq!(trail_len(&view), 1);
        let general = view.read(|chat| chat.room_name("general"));
        assert_eq!(back_to(&cx, touch), Some(general));
        press_back(&mut cx, touch);
        assert_eq!(room_shown(&view).as_deref(), Some("general"));
        assert_eq!(trail_len(&view), 0);
        assert_eq!(back_to(&cx, touch), to_list());
        if touch {
            assert_eq!(view.read(|chat| *chat.pages().top()), Page::Room);
        }
        press_back(&mut cx, touch);
        let left = room_shown(&view);
        assert_eq!(left, None, "at the trail's start Back leaves the room");
    }
}

#[test]
fn a_route_in_the_same_room_goes_back_to_the_thread_it_left() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/150");
        assert!(view.read(|chat| chat.room.as_ref().unwrap().threads.contains_key(&10)));
        route(&mut cx, "general/250");
        assert!(view.read(|chat| chat.room.as_ref().unwrap().threads.is_empty()));
        let threads = view.read(|chat| chat.trail.last().map(|left| left.threads.clone()));
        assert_eq!(threads, Some(vec![10]));
        press_back(&mut cx, touch);
        view.read(|chat| {
            let room = chat.room.as_ref().unwrap();
            assert_eq!(room.id, "general");
            assert!(
                room.threads.contains_key(&10),
                "the thread it left opens again"
            );
            assert!(chat.trail.is_empty());
        });
    }
}

#[test]
fn the_desktop_goes_back_to_the_row_atop_the_timeline_it_left() {
    let (mut cx, view) = boot(false);
    route(&mut cx, "general/150");
    route(&mut cx, "general/250");
    let row = view.read(|chat| {
        let left = chat.trail.last().expect("the route left a waypoint");
        left.anchor.as_ref().map(|anchor| anchor.seq)
    });
    let row = row.expect("a drawn timeline has a row atop it");
    press_back(&mut cx, false);
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        let shown = (room.id.as_str(), room.landed, room.target);
        assert_eq!(shown, ("general", true, row));
        assert_eq!(
            room.focused, None,
            "a place gone back to is not a link target"
        );
    });
}

#[test]
fn back_to_a_room_the_trail_names_twice_lands_where_the_earlier_visit_stood() {
    let (mut cx, view) = boot(false);
    route(&mut cx, "general/250");
    route(&mut cx, "design/260");
    route(&mut cx, "general/150");
    let row = view.read(|chat| {
        let first = chat.trail.first().expect("the first route left a waypoint");
        first.anchor.as_ref().map(|anchor| anchor.seq)
    });
    let row = row.expect("a drawn timeline has a row atop it");
    press_back(&mut cx, false);
    assert_eq!(room_shown(&view).as_deref(), Some("design"));
    press_back(&mut cx, false);
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        let shown = (room.id.as_str(), room.landed, room.target);
        assert_eq!(shown, ("general", true, row));
        assert_eq!(room.focused, None);
    });
}

#[test]
fn back_to_the_tail_closes_the_thread_a_reply_link_opened() {
    let (mut cx, view) = boot(false);
    cx.update(&view, |chat, _, cx| {
        chat.choose("general".into(), cx);
        cx.notify();
    });
    cx.run_until_parked();
    route(&mut cx, "general/150");
    assert!(view.read(|chat| chat.room.as_ref().unwrap().threads.contains_key(&10)));
    let tail = view.read(|chat| chat.trail.last().map(|left| left.anchor.is_none()));
    assert_eq!(tail, Some(true), "the room was left at its tail");
    press_back(&mut cx, false);
    view.read(|chat| {
        let room = chat.room.as_ref().unwrap();
        assert_eq!((room.id.as_str(), room.landed), ("general", false));
        assert!(
            room.threads.is_empty(),
            "only the threads the waypoint held open"
        );
        assert_eq!(room.focused, None);
    });
}

#[test]
fn the_same_route_twice_leaves_one_way_back() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/250");
        route(&mut cx, "design/260");
        route(&mut cx, "design/260");
        assert_eq!(trail_len(&view), 1);
        press_back(&mut cx, touch);
        assert_eq!(room_shown(&view).as_deref(), Some("general"));
    }
}

#[test]
fn a_room_picked_from_the_list_starts_the_trail_over() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/250");
        route(&mut cx, "design/260");
        assert_eq!(trail_len(&view), 1);
        cx.update(&view, |chat, _, cx| {
            chat.choose("general".into(), cx);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(trail_len(&view), 0);
        assert_eq!(back_to(&cx, touch), to_list());
    }
}

#[test]
fn back_in_the_same_room_names_where_you_were() {
    for touch in [false, true] {
        let (mut cx, _view) = boot(touch);
        route(&mut cx, "general/150");
        route(&mut cx, "general/250");
        let here = crate::words::BACK_HERE.to_owned();
        assert_eq!(back_to(&cx, touch), Some(here));
    }
}
