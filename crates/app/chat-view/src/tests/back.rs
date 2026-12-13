//! Back in an open room: a route leaves a waypoint, Back returns to it in both shells, a room
//! picked from the list starts the trail over, a page over the room covers it on the phone, and a
//! landing the frame took leaves the room's address.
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

fn route_untaken(cx: &mut TestAppContext, route: &str) {
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(route.to_owned());
    cx.run_until_parked();
}

fn route(cx: &mut TestAppContext, route: &str) {
    route_untaken(cx, route);
    let (room, seq) = route
        .split_once('/')
        .expect("a route names its room and seq");
    tell_landed(cx, room, seq.parse().expect("a route's seq is a number"));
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
    None
}

fn room_frame_link(cx: &TestAppContext) -> Option<String> {
    match cx.find("chat-room-frame")? {
        wire::Node::Embed { link, .. } => Some(link.clone()),
        _ => None,
    }
}

fn top(view: &Entity<Chat>) -> Page {
    view.read(|chat| *chat.pages().top())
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
        let left = view.read(|chat| chat.frame_link("general", None, Some(250)));
        assert_eq!(
            room_frame_link(&cx),
            left,
            "Back lands where the route had put the reader"
        );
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

#[test]
fn on_the_phone_the_thread_and_details_pages_cover_the_rooms_frame_and_back_uncovers_it() {
    let (mut cx, view) = boot(true);
    route(&mut cx, "general/150");
    let landed = room_frame_link(&cx);
    assert!(landed.is_some(), "the room is conversations-view's frame");
    super::frame::thread_beside(&mut cx, 10);
    assert_eq!(top(&view), Page::Thread);
    assert!(cx.find("chat-thread-frame").is_some());
    assert_eq!(
        room_frame_link(&cx),
        landed,
        "the thread page covers the room's frame"
    );
    press_back(&mut cx, true);
    assert_eq!(top(&view), Page::Room);
    assert_eq!(room_frame_link(&cx), landed);
    cx.simulate_click("Channel details");
    cx.run_until_parked();
    assert_eq!(top(&view), Page::Details);
    assert_eq!(
        room_frame_link(&cx),
        landed,
        "the details page covers the room's frame"
    );
    press_back(&mut cx, true);
    assert_eq!(top(&view), Page::Room);
    assert_eq!(room_frame_link(&cx), landed);
}

fn tell_landed(cx: &mut TestAppContext, room: &str, seq: u64) {
    let landed = conversations::frame::encode(&conversations::frame::Landed {
        at: crate::place::in_thread(room, None),
        seq,
    });
    let kind = conversations::frame::LANDED;
    cx.simulate_frame_ask("chat-room-frame", None, kind, landed);
    cx.run_until_parked();
}

#[test]
fn a_landing_the_frame_took_leaves_the_rooms_address_so_no_new_frame_lands_there_again() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route_untaken(&mut cx, "general/150");
        let landed = view.read(|chat| chat.frame_link("general", None, Some(150)));
        let alone = view.read(|chat| chat.frame_link("general", None, None));
        assert_eq!(room_frame_link(&cx), landed);
        tell_landed(&mut cx, "general", 149);
        assert_eq!(
            room_frame_link(&cx),
            landed,
            "a landing the frame did not take stands"
        );
        tell_landed(&mut cx, "general", 150);
        assert_eq!(room_frame_link(&cx), alone);
        let place = view.read(|chat| chat.room.as_ref().map(|room| room.landing));
        assert_eq!(
            place,
            Some(Some(150)),
            "the trail still knows where the route put the reader"
        );
        let (_restored, view) = restored(&cx);
        let landing = view.read(|chat| chat.room.as_ref().map(|room| room.landing_untaken));
        assert_eq!(
            landing,
            Some(None),
            "a relaunch keeps no landing to land on again"
        );
    }
}
