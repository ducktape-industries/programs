//! Back in an open room: chat names its place to the host, a link is one visit wherever it leads and
//! the window's to leave while a visit is before it, a picked room pops in chat, and a place
//! returned to opens as it was left.
use super::*;
use view::methods::Navigation;

fn boot(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    let view = booted(&mut cx, touch);
    (cx, view)
}

fn booted(cx: &mut TestAppContext, touch: bool) -> Entity<Chat> {
    configure(cx);
    general_alone(cx, 300);
    if touch {
        let below = super::folds::chosen("threads-below", true);
        cx.host().keep("files-settings/values", &below);
    }
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    match touch {
        true => cx.simulate_resize(390., 844.),
        false => cx.simulate_resize(1280., 800.),
    }
    seat(cx);
    view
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

fn thread_shown(view: &Entity<Chat>) -> Option<u64> {
    view.read(|chat| chat.room.as_ref().and_then(|room| room.thread))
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
    conversation::frame::decode::<conversation::frame::Given>(given).map(|given| given.hidden)
}

fn top(cx: &mut TestAppContext, view: &Entity<Chat>) -> Page {
    cx.update(view, |chat, _, cx| *chat.pages(cx).top())
}

fn visits(cx: &TestAppContext) -> usize {
    let steps = steps(cx);
    (steps
        .iter()
        .filter(|step| matches!(step, Navigation::Visit(_))))
    .count()
}

fn a_visit_is_before(cx: &mut TestAppContext, before: bool) {
    cx.host().stream::<view::methods::HostBefore>().send(before);
    cx.run_until_parked();
}

fn place(room: &str, thread: Option<u64>, visit: u64) -> Vec<u8> {
    crate::history::place_of(room, thread, visit)
}

/// How chat names a place to the host: under a finger two visits to it are one page.
fn named(touch: bool, room: &str, thread: Option<u64>, visit: u64) -> Vec<u8> {
    place(room, thread, if touch { 0 } else { visit })
}

/// The step that says where a link led, once the room's frame has told: the visit has that name.
fn led_to(touch: bool, room: &str, thread: Option<u64>, visit: u64) -> Navigation {
    Navigation::Replace(named(touch, room, thread, visit))
}

/// The step a link into a room makes before its frame has told where it leads.
fn led_into(room: &str, visit: u64) -> Navigation {
    Navigation::Visit(place(room, None, visit))
}

#[test]
fn a_route_names_the_room_it_opens_as_a_visit_of_its_own() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        let of_a_link = |room: &str, visit| {
            let told = touch.then(|| led_to(touch, room, None, visit));
            [led_into(room, visit)].into_iter().chain(told)
        };
        route(&mut cx, "general/250");
        let mut general: Vec<_> = of_a_link("general", 1).collect();
        assert_eq!(steps(&cx), general);
        let direct = super::dms::dm_id(8);
        route(&mut cx, &format!("{direct}/260"));
        assert_eq!(room_shown(&view).as_ref(), Some(&direct));
        general.extend(of_a_link(&direct, 2));
        assert_eq!(steps(&cx), general);
    }
}

#[test]
fn a_link_into_a_thread_is_one_visit_named_the_room_and_then_the_thread() {
    for touch in [false, true] {
        for (seq, reply) in [(150, Some(150)), (10, None)] {
            let (mut cx, view) = boot(touch);
            route_untaken(&mut cx, &format!("general/{seq}"));
            assert_eq!(steps(&cx), [led_into("general", 1)]);
            super::frame::landing_in_thread(&mut cx, 10, reply);
            tell_landed(&mut cx, "general", seq);
            assert_eq!(beside(&mut cx, &view), Some(10));
            assert_eq!(visits(&cx), 1, "one link is one step");
            let thread = led_to(touch, "general", Some(10), 1);
            assert_eq!(last_step(&cx), Some(thread));
            if touch {
                assert_eq!(top(&mut cx, &view), Page::Thread);
                assert_eq!(cx.back_handler(), None, "Back there is the window's");
                cx.simulate_click("chat-thread-page-back");
                cx.run_until_parked();
                assert_eq!(last_step(&cx), Some(Navigation::Back));
                assert_eq!(
                    top(&mut cx, &view),
                    Page::Thread,
                    "until the host says where"
                );
            }
        }
    }
}

#[test]
fn a_link_in_a_thread_keeps_it_shown_beside_the_room_until_it_is_read_and_is_one_visit_more() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route_untaken(&mut cx, "general/150");
        super::frame::landing_in_thread(&mut cx, 10, Some(150));
        route_untaken(&mut cx, "general/220");
        let shown = beside(&mut cx, &view);
        assert_eq!(shown, (!touch).then_some(10));
        super::frame::landing_in_thread(&mut cx, 210, Some(220));
        assert_eq!(beside(&mut cx, &view), Some(210));
        assert_eq!(visits(&cx), 2);
        let second = led_to(touch, "general", Some(210), 2);
        assert_eq!(last_step(&cx), Some(second));
        route_untaken(&mut cx, "general/260");
        tell_landed(&mut cx, "general", 260);
        let shown = beside(&mut cx, &view);
        assert_eq!(shown, None, "that link led to the room itself");
        assert_eq!(visits(&cx), 3);
        let third = led_to(touch, "general", None, 3);
        assert_eq!(last_step(&cx), Some(third));
        if touch {
            assert_eq!(top(&mut cx, &view), Page::Room);
            assert_eq!(cx.back_handler(), None, "Back there is the window's");
        }
    }
}

/// The host has a frame that a page covers wait until it is seen again, so while one does, a link
/// pressed there leads nowhere.
#[test]
fn on_the_phone_a_link_pressed_over_the_room_shows_the_rooms_frame_which_says_where_it_leads() {
    let (mut cx, view) = boot(true);
    let over_the_room: [fn(&mut TestAppContext); 2] = [
        |cx| super::frame::thread_beside(cx, 10),
        |cx| cx.simulate_click("chat-room-details"),
    ];
    for (covers, page) in over_the_room.into_iter().zip([Page::Thread, Page::Details]) {
        route(&mut cx, "general/250");
        covers(&mut cx);
        cx.run_until_parked();
        assert_eq!(top(&mut cx, &view), page);
        assert!(is_covered(&cx, "chat-room-frame"));
        route_untaken(&mut cx, "general/260");
        assert_eq!(top(&mut cx, &view), Page::Room);
        assert!(!is_covered(&cx, "chat-room-frame"));
        let on_the_message = view.read(|chat| chat.frame_link("general", None, Some(260)));
        assert_eq!(room_frame_link(&cx), on_the_message);
        tell_landed(&mut cx, "general", 260);
        assert_eq!(top(&mut cx, &view), Page::Room);
    }
}

#[test]
fn a_link_back_to_a_thread_seen_before_is_a_place_of_its_own_but_under_a_finger_the_same_page() {
    for touch in [false, true] {
        let (mut cx, _view) = boot(touch);
        for (seq, root, visit) in [(150, 10, 1), (220, 210, 2), (150, 10, 3)] {
            route_untaken(&mut cx, &format!("general/{seq}"));
            super::frame::landing_in_thread(&mut cx, root, Some(seq));
            let thread = led_to(touch, "general", Some(root), visit);
            assert_eq!(last_step(&cx), Some(thread));
        }
    }
}

#[test]
fn a_link_that_leads_where_the_reader_stands_is_no_visit_until_they_moved_on() {
    let (mut cx, view) = boot(false);
    let again = |cx: &mut TestAppContext| {
        route_untaken(cx, "general/260");
        tell_landed(cx, "general", 260);
    };
    let last_visit = |cx: &TestAppContext| {
        let steps = steps(cx).into_iter().rev();
        steps
            .into_iter()
            .find(|step| matches!(step, Navigation::Visit(_)))
    };
    again(&mut cx);
    again(&mut cx);
    route_untaken(&mut cx, "general");
    let first = Navigation::Visit(place("general", None, 1));
    assert!(steps(&cx).iter().all(|step| *step == first));
    super::frame::thread_beside(&mut cx, 210);
    again(&mut cx);
    assert_eq!(beside(&mut cx, &view), None);
    let second = Navigation::Visit(place("general", Some(210), 2));
    assert_eq!(
        last_visit(&cx),
        Some(second),
        "Back shows the thread it was pressed in"
    );
}

#[test]
fn a_landing_that_comes_after_the_reader_moved_on_opens_nothing_and_closes_nothing() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route_untaken(&mut cx, "general/150");
        returned(&mut cx, Vec::new());
        super::frame::landing_in_thread(&mut cx, 10, Some(150));
        assert_eq!(room_shown(&view), None, "the reader went back meanwhile");

        route_untaken(&mut cx, "general/150");
        super::frame::thread_beside(&mut cx, 210);
        let shown = steps(&cx).len();
        super::frame::landing_in_thread(&mut cx, 10, Some(150));
        tell_landed(&mut cx, "general", 150);
        assert_eq!(beside(&mut cx, &view), Some(210));
        assert_eq!(steps(&cx).len(), shown, "the thread they opened stands");

        route_untaken(&mut cx, "general");
        route_untaken(&mut cx, "general/260");
        cx.simulate_click("chat-room-details");
        cx.run_until_parked();
        tell_landed(&mut cx, "general", 260);
        assert!(view.read(|chat| chat.details.is_some()));
    }
}

#[test]
fn on_the_phone_a_link_in_a_room_to_a_reply_there_is_a_visit_over_that_room() {
    let (mut cx, view) = boot(true);
    route(&mut cx, "general/250");
    route_untaken(&mut cx, "general/150");
    super::frame::landing_in_thread(&mut cx, 10, Some(150));
    assert_eq!(top(&mut cx, &view), Page::Thread);
    let over_it = [
        led_into("general", 1),
        led_to(true, "general", None, 1),
        led_into("general", 2),
        led_to(true, "general", Some(10), 2),
    ];
    assert_eq!(steps(&cx), over_it, "Back leads to the room");
}

#[test]
fn on_the_phone_a_link_is_a_visit_before_it_has_told_where_it_leads_so_back_is_the_window_s() {
    let (mut cx, _view) = boot(true);
    route_untaken(&mut cx, "general/150");
    super::frame::landing_in_thread(&mut cx, 10, Some(150));
    route_untaken(&mut cx, "general/260");
    assert_eq!(last_step(&cx), Some(led_into("general", 2)));
    assert_eq!(cx.back_handler(), None, "a swipe is the window's");
    cx.simulate_click("chat-room-page-back");
    cx.run_until_parked();
    assert_eq!(last_step(&cx), Some(Navigation::Back));
}

#[test]
fn on_the_phone_a_page_opened_in_a_room_before_its_link_has_told_stands_over_that_room() {
    let opens: [fn(&mut TestAppContext); 2] = [
        |cx| cx.simulate_click("chat-room-details"),
        |cx| super::frame::thread_beside(cx, 210),
    ];
    let over_it = [
        (Page::Details, None),
        (
            Page::Thread,
            Some(Navigation::Visit(place("general", Some(210), 0))),
        ),
    ];
    for (opens, (page, named)) in opens.into_iter().zip(over_it) {
        let (mut cx, view) = boot(true);
        route_untaken(&mut cx, "general/150");
        opens(&mut cx);
        cx.run_until_parked();
        assert_eq!(top(&mut cx, &view), page);
        let room = [led_into("general", 1), led_to(true, "general", None, 1)];
        let taken: Vec<_> = room.into_iter().chain(named).collect();
        assert_eq!(steps(&cx), taken);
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
fn on_the_phone_a_room_a_link_opened_shows_the_way_to_the_rooms_and_comes_back_from_them() {
    let (mut cx, view) = boot(true);
    route(&mut cx, "general/250");
    cx.simulate_click("chat-room-page-list");
    cx.run_until_parked();
    assert_eq!(top(&mut cx, &view), Page::Rooms);
    let rooms = Navigation::Replace(Vec::new());
    assert_eq!(last_step(&cx), Some(rooms), "the room is closed");
    returned(&mut cx, place("general", None, 0));
    assert_eq!(room_shown(&view).as_deref(), Some("general"));
    assert!(cx.find("chat-room-page-list").is_some());
}

#[test]
fn on_the_phone_a_thread_a_link_opened_shows_the_way_to_its_room_and_the_room_to_the_rooms() {
    let (mut cx, view) = boot(true);
    route_untaken(&mut cx, "general/150");
    super::frame::landing_in_thread(&mut cx, 10, Some(150));
    assert_eq!(top(&mut cx, &view), Page::Thread);
    cx.simulate_click("chat-thread-page-list");
    cx.run_until_parked();
    assert_eq!(top(&mut cx, &view), Page::Room);
    let room = Navigation::Replace(place("general", None, 0));
    assert_eq!(last_step(&cx), Some(room), "the thread is closed");
    cx.simulate_click("chat-room-page-list");
    cx.run_until_parked();
    assert_eq!(top(&mut cx, &view), Page::Rooms);
}

#[test]
fn on_the_phone_a_room_back_leaves_for_the_rooms_shows_no_second_way_there() {
    let (mut cx, view) = boot(true);
    a_visit_is_before(&mut cx, false);
    route(&mut cx, "general/250");
    assert_eq!(top(&mut cx, &view), Page::Room);
    assert!(cx.find("chat-room-page-back").is_some());
    assert!(cx.find("chat-room-page-list").is_none());
}

#[test]
fn on_the_phone_a_link_to_a_reply_comes_as_one_page_and_not_a_room_with_a_thread_slid_over_it() {
    let mut cx = TestAppContext::new();
    let before = cx.host().stream::<view::methods::HostBefore>();
    let _view = booted(&mut cx, true);
    let depth = |cx: &TestAppContext, page: &str| cx.interactivity(page).page;
    route_untaken(&mut cx, "general/150");
    assert_eq!(depth(&cx, "chat-room-page"), None, "it is still read");
    before.send(true);
    cx.run_until_parked();
    assert_eq!(depth(&cx, "chat-room-page"), None);
    super::frame::landing_in_thread(&mut cx, 10, Some(150));
    assert_eq!(depth(&cx, "chat-thread-page"), Some(2));
    route(&mut cx, "general/250");
    assert_eq!(depth(&cx, "chat-room-page"), Some(1));
}

#[test]
fn a_link_that_names_its_replys_thread_shows_that_thread_from_the_first_drawing() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route_untaken(&mut cx, "general/message:10/150");
        let on_the_reply = view.read(|chat| chat.frame_link("general", Some(10), Some(150)));
        assert_eq!(drawn_frame_link(&cx, "chat-thread-frame"), on_the_reply);
        let thread = Navigation::Visit(named(touch, "general", Some(10), 1));
        assert_eq!(steps(&cx), [thread], "one link is one step");
        if touch {
            assert_eq!(top(&mut cx, &view), Page::Thread);
            assert_eq!(cx.back_handler(), None, "Back there is the window's");
        }
        tell_thread_landed(&mut cx, 10, 150);
        if !touch {
            super::frame::landing_in_thread(&mut cx, 10, Some(150));
        }
        assert_eq!(thread_shown(&view), Some(10));
        let alone = view.read(|chat| chat.frame_link("general", Some(10), None));
        assert_eq!(drawn_frame_link(&cx, "chat-thread-frame"), alone);
    }
}

#[test]
fn a_link_that_names_a_thread_and_its_root_shows_the_thread_from_its_start() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route_untaken(&mut cx, "general/message:10/10");
        let alone = view.read(|chat| chat.frame_link("general", Some(10), None));
        assert_eq!(drawn_frame_link(&cx, "chat-thread-frame"), alone);
        if !touch {
            super::frame::landing_in_thread(&mut cx, 10, None);
        }
        assert_eq!(top(&mut cx, &view), Page::Thread);
        assert_eq!(visits(&cx), 1);
    }
}

#[test]
fn a_link_that_names_the_wrong_thread_ends_in_the_one_its_message_is_in() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        let the_room_comes_in_sight = |cx: &mut TestAppContext| {
            assert_eq!(is_covered(cx, "chat-room-frame"), touch);
            if touch {
                cx.simulate_click("chat-thread-page-list");
                cx.run_until_parked();
                assert!(!is_covered(cx, "chat-room-frame"));
            }
        };
        route_untaken(&mut cx, "general/message:10/215");
        the_room_comes_in_sight(&mut cx);
        super::frame::landing_in_thread(&mut cx, 210, Some(215));
        assert_eq!(thread_shown(&view), Some(210));
        route_untaken(&mut cx, "general/message:10/250");
        the_room_comes_in_sight(&mut cx);
        tell_landed(&mut cx, "general", 250);
        assert_eq!(thread_shown(&view), None, "the room holds it");
    }
}

#[test]
fn a_thread_a_link_named_and_its_reader_closed_stays_closed_as_the_room_finds_the_message() {
    let (mut cx, view) = boot(false);
    route_untaken(&mut cx, "general/message:10/150");
    cx.update(&view, |chat, _, cx| chat.close_thread_beside(cx));
    cx.run_until_parked();
    super::frame::landing_in_thread(&mut cx, 10, Some(150));
    assert_eq!(thread_shown(&view), None);
}

#[test]
fn a_link_that_names_a_thread_lands_in_the_room_where_threads_open_below() {
    let (mut cx, view) = boot(false);
    cx.update(&view, |chat, _, cx| chat.flip_threads_open(cx));
    route_untaken(&mut cx, "general/message:10/150");
    assert_eq!(thread_shown(&view), None);
    let on_the_reply = view.read(|chat| chat.frame_link("general", None, Some(150)));
    assert_eq!(room_frame_link(&cx), on_the_reply);
}

#[test]
fn under_a_pointer_an_open_room_has_no_back_of_its_own() {
    let (mut cx, _view) = boot(false);
    route(&mut cx, "general/250");
    assert!(cx.find("chat-room-back").is_none());
}

#[test]
fn a_place_returned_to_tells_its_frame_which_visit_it_is_and_lands_nowhere_again() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/250");
        route(&mut cx, "general/150");
        assert_eq!(super::frame::given(&cx).visit, 2);
        let first = named(touch, "general", None, 1);
        route(&mut cx, &format!("{}/260", super::dms::dm_id(8)));
        returned(&mut cx, first.clone());
        assert_eq!(room_shown(&view).as_deref(), Some("general"));
        let stood_at = if touch { 2 } else { 1 };
        assert_eq!(super::frame::given(&cx).visit, stood_at);
        let room = view.read(|chat| chat.frame_link("general", None, None));
        assert_eq!(room_frame_link(&cx), room, "the frame knows where it stood");
        assert_eq!(
            last_step(&cx),
            Some(Navigation::Replace(first)),
            "the place shown stands in the visit returned to"
        );
        if touch {
            assert_eq!(cx.back_handler(), None, "Back from it is the host's too");
        }
    }
}

#[test]
fn a_place_named_before_visits_had_numbers_is_the_room_or_the_thread_it_named() {
    let room_a_link_landed_in = (Some(250), None);
    let thread = (None, Some(10));
    let both = (Some(250), Some(10));
    for touch in [false, true] {
        for (landing, thread) in [room_a_link_landed_in, thread, both] {
            let (mut cx, view) = boot(touch);
            let before_numbers: (&str, Option<u64>, Option<u64>) = ("general", landing, thread);
            returned(&mut cx, borsh::to_vec(&before_numbers).unwrap());
            assert_eq!(room_shown(&view).as_deref(), Some("general"));
            assert_eq!(thread_shown(&view), thread);
            let first = Navigation::Replace(place("general", thread, 0));
            assert_eq!(last_step(&cx), Some(first));
            route(&mut cx, "general/150");
            assert_eq!(super::frame::given(&cx).visit, 1);
        }
    }
}

#[test]
fn on_the_phone_a_thread_is_the_window_s_to_leave_and_with_no_visit_before_left_for_its_room() {
    for swiped in [false, true] {
        for before in [true, false] {
            let (mut cx, view) = boot(true);
            a_visit_is_before(&mut cx, before);
            route_untaken(&mut cx, "general/150");
            super::frame::landing_in_thread(&mut cx, 10, Some(150));
            assert_eq!(top(&mut cx, &view), Page::Thread);
            assert_eq!(cx.back_handler().is_none(), before);
            match swiped {
                true if before => continue,
                true => cx.simulate_back(),
                false => cx.simulate_click("chat-thread-page-back"),
            }
            cx.run_until_parked();
            if before {
                assert_eq!(last_step(&cx), Some(Navigation::Back));
                continue;
            }
            assert_eq!(top(&mut cx, &view), Page::Room);
            assert_eq!(room_shown(&view).as_deref(), Some("general"));
            let room = Navigation::Replace(place("general", None, 0));
            assert_eq!(last_step(&cx), Some(room));
            cx.simulate_back();
            cx.run_until_parked();
            assert_eq!(top(&mut cx, &view), Page::Rooms);
            assert_eq!(last_step(&cx), Some(Navigation::Replace(Vec::new())));
            assert_eq!(cx.back_handler(), None, "the list is chat's root");
        }
    }
}

#[test]
fn a_route_to_a_room_shows_it_on_the_phone_and_leaves_what_stands_beside_it_elsewhere() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route(&mut cx, "general/150");
        super::frame::thread_beside(&mut cx, 10);
        route_untaken(&mut cx, "general");
        let beside = beside(&mut cx, &view);
        assert_eq!(beside, (!touch).then_some(10));
        cx.simulate_click("chat-room-details");
        cx.run_until_parked();
        assert!(view.read(|chat| chat.details.is_some()));
        route_untaken(&mut cx, "general");
        assert_eq!(view.read(|chat| chat.details.is_some()), !touch);
        if touch {
            assert_eq!(top(&mut cx, &view), Page::Room);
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
    let general = place("general", None, 0);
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
    let beside = place("general", Some(10), 1);
    assert_eq!(last_step(&cx), Some(Navigation::Visit(beside)));
    cx.update(&view, |chat, _, cx| chat.close_thread_beside(cx));
    cx.run_until_parked();
    let alone = place("general", None, 1);
    assert_eq!(last_step(&cx), Some(Navigation::Replace(alone)));
}

#[test]
fn on_the_phone_the_thread_and_details_pages_cover_the_rooms_frame_and_back_uncovers_it() {
    let (mut cx, view) = boot(true);
    route(&mut cx, "general/150");
    let landed = room_frame_link(&cx);
    assert!(landed.is_some(), "the room is conversations-view's frame");
    super::frame::thread_beside(&mut cx, 10);
    assert_eq!(top(&mut cx, &view), Page::Thread);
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
    assert_eq!(top(&mut cx, &view), Page::Room);
    assert_eq!(room_frame_link(&cx), landed);
    cx.simulate_click("Channel details");
    cx.run_until_parked();
    assert_eq!(top(&mut cx, &view), Page::Details);
    assert_eq!(
        room_frame_link(&cx),
        landed,
        "the details page covers the room's frame"
    );
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(top(&mut cx, &view), Page::Room);
    assert_eq!(room_frame_link(&cx), landed);
}

fn hidden_frame_link(cx: &TestAppContext, key: &str) -> Option<String> {
    frame_link_within(cx, key, |style| {
        style.visibility == Some(wire::gpui::Visibility::Hidden)
    })
}

fn is_covered(cx: &TestAppContext, key: &str) -> bool {
    let is_in_no_place = |style: &StyleRefinement| style.display == Some(wire::gpui::Display::None);
    frame_link_within(cx, key, is_in_no_place).is_some()
}

fn frame_link_within(
    cx: &TestAppContext,
    key: &str,
    sought: fn(&StyleRefinement) -> bool,
) -> Option<String> {
    fn within(
        node: &wire::Node,
        cx: &TestAppContext,
        key: &str,
        (sought, found): (fn(&StyleRefinement) -> bool, bool),
    ) -> Option<String> {
        let style = node.style().map(|style| &cx.styles()[style]);
        let found = found || style.is_some_and(sought);
        if let wire::Node::Embed { link, id, .. } = node {
            let named = format!("{id:?}").contains(key);
            return (named && found).then(|| link.clone());
        }
        (node.children().iter()).find_map(|child| within(child, cx, key, (sought, found)))
    }
    within(cx.root(), cx, key, (sought, false))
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

#[test]
fn a_frame_kept_out_of_sight_lies_past_what_its_box_shows_and_is_as_wide_as_it_was() {
    for touch in [false, true] {
        let (mut cx, view) = boot(touch);
        route_untaken(&mut cx, "general");
        let width = if touch { 390. } else { 1280. };
        let stands = |cx: &TestAppContext| {
            let panes = cx.find("chat-root").expect("the panes are drawn");
            let laid = view::testing::laid::laid(panes, cx.styles(), width);
            let screen = laid.place("chat-root").expect("the screen stands");
            let frame = laid.place("chat-room-frame").expect("the frame is kept");
            (screen, frame)
        };
        let (_, shown) = stands(&cx);
        cx.update(&view, |chat, _, cx| {
            chat.close_room();
            cx.notify();
        });
        cx.run_until_parked();
        let (screen, kept) = stands(&cx);
        assert!(
            kept.top >= screen.bottom,
            "touch {touch}: {kept:?} {screen:?}"
        );
        assert_eq!(kept.width(), shown.width(), "touch {touch}");
    }
}

pub(super) fn tell_landed(cx: &mut TestAppContext, room: &str, seq: u64) {
    let landed = conversation::frame::encode(&conversation::frame::Landed {
        at: crate::place::in_thread(room, None),
        seq,
    });
    let kind = conversation::frame::LANDED;
    cx.simulate_frame_ask("chat-room-frame", None, kind, landed);
    cx.run_until_parked();
}

fn tell_thread_landed(cx: &mut TestAppContext, root: u64, seq: u64) {
    let landed = conversation::frame::encode(&conversation::frame::Landed {
        at: crate::place::in_thread("general", Some(root)),
        seq,
    });
    let kind = conversation::frame::LANDED;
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
            "the read line still stands by where the route put the reader"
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
