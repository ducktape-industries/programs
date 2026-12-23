//! Back in an open room: chat names its place to the host, the page a route landed on is left by
//! the window's Back, a room picked from the list pops in chat, a place returned to opens where the
//! route had put the reader, and a page over the room covers it on the phone.
use super::*;
use view::methods::Navigation;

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

fn returned(cx: &mut TestAppContext, place: Vec<u8>) {
    cx.host().stream::<view::methods::HostReturn>().send(place);
    cx.run_until_parked();
}

fn steps(cx: &TestAppContext) -> Vec<Navigation> {
    cx.host().requests::<view::methods::HostNavigate>()
}

fn last_step(cx: &TestAppContext) -> Option<Navigation> {
    steps(cx).pop()
}

fn room_shown(view: &Entity<Chat>) -> Option<String> {
    view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()))
}

fn room_frame_link(cx: &TestAppContext) -> Option<String> {
    drawn_frame_link(cx, "chat-room-frame")
}

fn drawn_frame_link(cx: &TestAppContext, key: &str) -> Option<String> {
    match cx.find(key)? {
        wire::Node::Embed { link, .. } => Some(link.clone()),
        _ => None,
    }
}

fn told_hidden(cx: &TestAppContext, key: &str) -> Option<bool> {
    let wire::Node::Embed { given, .. } = cx.find(key)? else {
        return None;
    };
    conversations::frame::decode::<conversations::frame::Given>(given).map(|given| given.hidden)
}

fn top(view: &Entity<Chat>) -> Page {
    view.read(|chat| *chat.pages().top())
}

#[test]
fn a_route_names_the_room_it_opens_and_where_it_lands_there() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/250");
        let general = crate::history::place_of("general", Some(250), None);
        assert_eq!(last_step(&cx), Some(Navigation::Visit(general)));
        route(&mut cx, "design/260");
        assert_eq!(room_shown(&view).as_deref(), Some("design"));
        let design = crate::history::place_of("design", Some(260), None);
        assert_eq!(last_step(&cx), Some(Navigation::Visit(design)));
    }
}

#[test]
fn on_the_phone_the_room_a_route_landed_on_is_left_by_the_window_s_back() {
    let (mut cx, view) = boot(true);
    route(&mut cx, "general/250");
    assert_eq!(cx.back_handler(), None, "Back there is the host's");
    cx.simulate_click("chat-room-page-back");
    cx.run_until_parked();
    assert_eq!(last_step(&cx), Some(Navigation::Back));
    assert_eq!(
        room_shown(&view).as_deref(),
        Some("general"),
        "the room stands until the host says where Back leads"
    );
}

#[test]
fn under_a_pointer_an_open_room_has_no_back_of_its_own() {
    let (mut cx, _view) = boot(false);
    route(&mut cx, "general/250");
    assert!(cx.find("chat-room-back").is_none());
}

#[test]
fn a_place_returned_to_opens_where_the_route_had_put_the_reader() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/250");
        route(&mut cx, "design/260");
        let general = crate::history::place_of("general", Some(250), None);
        returned(&mut cx, general.clone());
        assert_eq!(room_shown(&view).as_deref(), Some("general"));
        let left = view.read(|chat| chat.frame_link("general", None, Some(250)));
        assert_eq!(
            room_frame_link(&cx),
            left,
            "Back lands where the route had put the reader"
        );
        assert_eq!(
            last_step(&cx),
            Some(Navigation::Replace(general)),
            "the place shown stands in the visit returned to"
        );
        if touch {
            assert_eq!(cx.back_handler(), None, "Back from it is the host's too");
        }
    }
}

#[test]
fn on_the_phone_a_thread_the_window_returned_to_is_left_for_its_room() {
    for swiped in [false, true] {
        let (mut cx, view) = boot(true);
        route(&mut cx, "general/150");
        super::frame::thread_beside(&mut cx, 10);
        route(&mut cx, "design/260");
        let room = crate::history::place_of("general", Some(150), None);
        let thread = crate::history::place_of("general", Some(150), Some(10));
        returned(&mut cx, thread.clone());
        assert_eq!(top(&view), Page::Thread);
        assert_eq!(last_step(&cx), Some(Navigation::Replace(thread)));
        match swiped {
            true => cx.simulate_back(),
            false => cx.simulate_click("chat-thread-page-back"),
        }
        cx.run_until_parked();
        assert_eq!(top(&view), Page::Room);
        assert_eq!(room_shown(&view).as_deref(), Some("general"));
        assert_eq!(last_step(&cx), Some(Navigation::Replace(room)));
        assert_eq!(cx.back_handler(), None, "Back from the room is the host's");
    }
}

#[test]
fn a_route_to_a_room_shows_it_on_the_phone_and_leaves_what_stands_beside_it_elsewhere() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/150");
        super::frame::thread_beside(&mut cx, 10);
        route_untaken(&mut cx, "general");
        let beside = view.read(|chat| chat.thread_beside());
        assert_eq!(beside, (!touch).then_some(10));
        cx.simulate_click("chat-room-details");
        cx.run_until_parked();
        assert!(view.read(|chat| chat.details.is_some()));
        route_untaken(&mut cx, "general");
        assert_eq!(view.read(|chat| chat.details.is_some()), !touch);
        if touch {
            assert_eq!(top(&view), Page::Room);
            assert_eq!(cx.back_handler(), None, "the page a route landed on");
        }
    }
}

#[test]
fn the_root_returned_to_closes_the_room() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/250");
        returned(&mut cx, Vec::new());
        assert_eq!(room_shown(&view), None);
        assert_eq!(last_step(&cx), Some(Navigation::Replace(Vec::new())));
    }
}

#[test]
fn on_the_phone_a_room_picked_from_the_list_pops_to_the_list_and_replaces_its_visit() {
    let (mut cx, view) = boot(true);
    cx.update(&view, |chat, _, cx| {
        chat.choose("general".into(), cx);
        cx.notify();
    });
    cx.run_until_parked();
    let general = crate::history::place_of("general", None, None);
    assert_eq!(last_step(&cx), Some(Navigation::Visit(general)));
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(room_shown(&view), None);
    assert_eq!(
        last_step(&cx),
        Some(Navigation::Replace(Vec::new())),
        "Back never returns to the room chat closed"
    );
}

#[test]
fn a_thread_closed_beside_the_room_replaces_its_visit() {
    let (mut cx, view) = boot(false);
    route(&mut cx, "general/150");
    super::frame::thread_beside(&mut cx, 10);
    let beside = crate::history::place_of("general", Some(150), Some(10));
    assert_eq!(last_step(&cx), Some(Navigation::Visit(beside)));
    cx.update(&view, |chat, _, cx| chat.close_thread_beside(cx));
    cx.run_until_parked();
    let alone = crate::history::place_of("general", Some(150), None);
    assert_eq!(last_step(&cx), Some(Navigation::Replace(alone)));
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
    assert_eq!(
        told_hidden(&cx, "chat-room-frame"),
        Some(false),
        "a page still in the stack is open"
    );
    cx.simulate_back();
    cx.run_until_parked();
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
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(top(&view), Page::Room);
    assert_eq!(room_frame_link(&cx), landed);
}

fn hidden_frame_link(cx: &TestAppContext, key: &str) -> Option<String> {
    fn within(node: &wire::Node, cx: &TestAppContext, key: &str, hidden: bool) -> Option<String> {
        let style = node.style().map(|style| &cx.styles()[style]);
        let gone = style.is_some_and(|style| style.display == Some(wire::gpui::Display::None));
        let hidden = hidden || gone;
        if let wire::Node::Embed { link, id, .. } = node {
            let named = format!("{id:?}").contains(key);
            return (named && hidden).then(|| link.clone());
        }
        (node.children().iter()).find_map(|child| within(child, cx, key, hidden))
    }
    within(cx.root(), cx, key, false)
}

#[test]
fn a_thread_closed_and_a_room_searched_over_or_closed_keep_their_frames_where_they_stood() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route_untaken(&mut cx, "general");
        let room = room_frame_link(&cx);
        super::frame::thread_beside(&mut cx, 10);
        let thread = view.read(|chat| chat.frame_link("general", Some(10), None));
        assert_eq!(hidden_frame_link(&cx, "chat-thread-frame"), None, "drawn");
        assert_eq!(told_hidden(&cx, "chat-thread-frame"), Some(false));
        cx.update(&view, |chat, _, cx| chat.close_thread_beside(cx));
        cx.run_until_parked();
        assert_eq!(hidden_frame_link(&cx, "chat-thread-frame"), thread);
        assert_eq!(told_hidden(&cx, "chat-thread-frame"), Some(true));
        assert_eq!(hidden_frame_link(&cx, "chat-room-frame"), None, "drawn");
        assert_eq!(told_hidden(&cx, "chat-room-frame"), Some(false));
        cx.update(&view, |chat, _, cx| {
            chat.close_room();
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(hidden_frame_link(&cx, "chat-room-frame"), room);
        assert_eq!(told_hidden(&cx, "chat-room-frame"), Some(true));
        assert_eq!(hidden_frame_link(&cx, "chat-thread-frame"), thread);
    }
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

fn tell_thread_landed(cx: &mut TestAppContext, root: u64, seq: u64) {
    let landed = conversations::frame::encode(&conversations::frame::Landed {
        at: crate::place::in_thread("general", Some(root)),
        seq,
    });
    let kind = conversations::frame::LANDED;
    cx.simulate_frame_ask("chat-thread-frame", None, kind, landed);
    cx.run_until_parked();
}

#[test]
fn a_thread_opened_on_a_reply_names_it_until_its_frame_lands_there_and_again_when_asked_again() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route_untaken(&mut cx, "general");
        let link = |seq| view.read(|chat| chat.frame_link("general", Some(10), seq));
        let (on_the_reply, alone) = (link(Some(150)), link(None));
        let thread = |cx: &TestAppContext| drawn_frame_link(cx, "chat-thread-frame");
        for _ in ["pressed", "pressed again"] {
            super::frame::thread_asked(&mut cx, 10, Some(150));
            assert_eq!(thread(&cx), on_the_reply);
            tell_thread_landed(&mut cx, 11, 150);
            tell_thread_landed(&mut cx, 10, 149);
            assert_eq!(thread(&cx), on_the_reply, "neither is the landing it named");
            tell_thread_landed(&mut cx, 10, 150);
            assert_eq!(thread(&cx), alone);
        }
        super::frame::thread_asked(&mut cx, 10, Some(150));
        cx.update(&view, |chat, _, cx| chat.close_thread_beside(cx));
        cx.run_until_parked();
        super::frame::thread_beside(&mut cx, 10);
        assert_eq!(thread(&cx), alone, "opened by its root it names no reply");
    }
}

#[test]
fn a_thread_that_has_not_landed_on_its_reply_still_names_it_once_new_code_takes_the_view_over() {
    let (mut cx, _view) = opened();
    super::frame::thread_asked(&mut cx, 2, Some(3));
    let (_restored, view) = restored(&cx);
    let kept = view.read(|chat| {
        let room = chat.room.as_ref().expect("the room is kept");
        (room.thread, room.thread_landing_untaken)
    });
    assert_eq!(kept, (Some(2), Some(3)));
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
            "the place chat names still says where the route put the reader"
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
