//! A desktop's room at its whole width: the list of its topics beside the open one's thread, where both
//! fit, and the whole width again once the reader closes that thread.
use super::frame::{given, holds_the_keys, landing_in_thread, thread_beside, topic_offered};
use super::korean::{is_korean, read_in};
use super::*;
use conversations::frame::Topics;
use view::methods::{HostNavigate, HostReturn, Navigation};

const LIST: &str = "chat-room";
const THREAD: &str = "chat-thread-pane";
const BETWEEN: &str = "chat-topics-resize";
const CLOSE: &str = "chat-thread-close";

fn at_its_whole_width(width: f32) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    cx.simulate_resize(width, 900.);
    cx.update(&view, |chat, _, cx| {
        chat.full_width.on_desktops = true;
        cx.notify();
    });
    cx.run_until_parked();
    (cx, view)
}

fn topics(open: Option<u64>) -> Option<Topics> {
    Some(Topics { open })
}

fn change(cx: &mut TestAppContext, view: &Entity<Chat>, how: impl FnOnce(&mut Chat)) {
    cx.update(view, |chat, _, cx| {
        how(chat);
        cx.notify();
    });
    cx.run_until_parked();
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn returned(cx: &mut TestAppContext, place: Vec<u8>) {
    cx.host().stream::<HostReturn>().send(place);
    cx.run_until_parked();
}

fn stand(cx: &TestAppContext, panes: &[&str]) -> bool {
    panes.iter().all(|pane| cx.find(pane).is_some())
}

#[test]
fn a_room_at_its_whole_width_is_its_topics_beside_a_thread_wherever_both_fit() {
    let (mut cx, view) = at_its_whole_width(1388.);
    assert_eq!(given(&cx).topics, topics(None), "before one stands there");
    assert!(stand(&cx, &[LIST, BETWEEN, THREAD]));
    topic_offered(&mut cx, 2);
    assert_eq!(given(&cx).topics, topics(Some(2)));
    assert!(stand(&cx, &[LIST, BETWEEN, THREAD, "chat-thread-frame"]));
    read_in(&mut cx, "ko-KR");
    is_korean(&cx);
    read_in(&mut cx, "en-GB");
    assert!(cx.find("chat-thread-resize").is_none());
    cx.simulate_resize(779., 900.);
    assert_eq!(given(&cx).topics, None, "too narrow for both");
    assert!(cx.find(BETWEEN).is_none());
    cx.simulate_resize(780., 900.);
    assert_eq!(given(&cx).topics, topics(Some(2)));
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert_eq!(given(&cx).topics, None, "a phone shows one at a time");
    cx.simulate_touch(false);
    change(&mut cx, &view, |chat| chat.full_width.on_desktops = false);
    assert_eq!(given(&cx).topics, None);
    assert!(stand(&cx, &["chat-thread-resize", THREAD]), "as it was");
}

#[test]
fn a_reader_whose_threads_open_below_their_message_has_no_list_of_topics() {
    let (mut cx, view) = at_its_whole_width(1388.);
    change(&mut cx, &view, |chat| {
        chat.threads_open.open = crate::threads_open::ThreadsOpen::BelowTheirMessage;
    });
    assert_eq!(given(&cx).topics, None);
    assert!(cx.find(BETWEEN).is_none());
}

#[test]
fn a_topic_the_list_opens_by_itself_is_no_step_back_and_takes_no_keys_as_a_press_does() {
    let (mut cx, view) = at_its_whole_width(1388.);
    let step = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    let place = |view: &Entity<Chat>, thread: u64| {
        let visit = view.read(|chat| chat.visit.shown());
        crate::history::place_of("general", Some(thread), visit)
    };
    topic_offered(&mut cx, 2);
    assert_eq!(step(&cx), Some(Navigation::Replace(place(&view, 2))));
    assert_ne!(holds_the_keys(&cx), Some(THREAD));
    thread_beside(&mut cx, 3);
    assert_eq!(step(&cx), Some(Navigation::Visit(place(&view, 3))));
    assert_eq!(holds_the_keys(&cx), Some(THREAD));
    topic_offered(&mut cx, 3);
    assert_eq!(step(&cx), Some(Navigation::Visit(place(&view, 3))), "there");
    topic_offered(&mut cx, 4);
    let stands = view.read(|chat| chat.thread_beside());
    assert_eq!(stands, Some(4), "the reader's own, once it is listed");
    assert_eq!(step(&cx), Some(Navigation::Visit(place(&view, 4))));
}

#[test]
fn a_closed_thread_gives_the_room_its_whole_width_until_the_reader_opens_one_or_leaves() {
    let (mut cx, view) = at_its_whole_width(1388.);
    topic_offered(&mut cx, 2);
    press(&mut cx, CLOSE);
    assert_eq!(given(&cx).topics, None);
    assert!(cx.find(BETWEEN).is_none());
    topic_offered(&mut cx, 2);
    assert_eq!(
        view.read(|chat| chat.thread_beside()),
        None,
        "it asked late"
    );
    let visit = view.read(|chat| chat.visit.shown());
    let whole = crate::history::whole_place_of("general", visit);
    let step = cx.host().requests::<HostNavigate>().pop();
    assert_eq!(step, Some(Navigation::Replace(whole.clone())));
    thread_beside(&mut cx, 3);
    assert_eq!(given(&cx).topics, topics(Some(3)));
    returned(&mut cx, whole);
    assert_eq!(given(&cx).topics, None, "a place is as it was left");
}

#[test]
fn a_room_whose_reader_shut_no_thread_beside_its_topics_lists_them() {
    let (mut cx, view) = at_its_whole_width(1388.);
    for _ in 0..2 {
        cx.update(&view, |chat, _, cx| chat.flip_threads_open(cx));
        cx.run_until_parked();
    }
    assert_eq!(given(&cx).topics, topics(None), "a setting turned back");
    change(&mut cx, &view, |chat| chat.full_width.on_desktops = false);
    thread_beside(&mut cx, 3);
    press(&mut cx, CLOSE);
    let step = cx.host().requests::<HostNavigate>().pop();
    let place = crate::history::place_of("general", None, view.read(|chat| chat.visit.shown()));
    assert_eq!(step, Some(Navigation::Replace(place.clone())));
    change(&mut cx, &view, |chat| chat.full_width.on_desktops = true);
    assert_eq!(given(&cx).topics, topics(None));
    topic_offered(&mut cx, 2);
    returned(&mut cx, place);
    assert_eq!(given(&cx).topics, topics(None), "nor in a place from then");
}

#[test]
fn a_landing_on_a_reply_opens_its_thread_beside_the_topics() {
    let (mut cx, view) = at_its_whole_width(1388.);
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("general/12".to_owned());
    cx.run_until_parked();
    landing_in_thread(&mut cx, 10, Some(12));
    assert_eq!(view.read(|chat| chat.thread_beside()), Some(10));
    assert_eq!(given(&cx).topics, topics(Some(10)));
}

#[test]
fn the_details_stand_past_the_thread_and_leave_it_open() {
    let (mut cx, view) = at_its_whole_width(1388.);
    topic_offered(&mut cx, 2);
    press(&mut cx, "chat-room-details");
    let all = [
        LIST,
        BETWEEN,
        THREAD,
        "chat-details-resize",
        "chat-details-pane",
    ];
    assert!(stand(&cx, &all));
    thread_beside(&mut cx, 3);
    assert!(stand(&cx, &all), "another topic leaves them open");
    cx.simulate_resize(1039., 900.);
    assert!(
        cx.find("chat-details-resize").is_none(),
        "they go over both"
    );
    assert!(stand(&cx, &[LIST, BETWEEN, THREAD, "chat-details-pane"]));
    press(&mut cx, "chat-details-close");
    assert_eq!(view.read(|chat| chat.thread_beside()), Some(3));
}

#[test]
fn the_list_is_as_wide_as_the_reader_drags_it_and_leaves_the_thread_its_width() {
    let (mut cx, view) = at_its_whole_width(1388.);
    let hold = |cx: &TestAppContext| {
        let hold = cx.hold(BETWEEN).expect("the divider holds the list");
        (hold.size, hold.min, hold.max)
    };
    assert_eq!(hold(&cx), (360., 300., 480.));
    cx.simulate_drag(BETWEEN, 60., 0.);
    assert_eq!(hold(&cx), (420., 300., 480.));
    view.read(|chat| assert_eq!(chat.layout.topics, 420.));
    cx.simulate_resize(880., 900.);
    assert_eq!(hold(&cx), (400., 300., 400.));
}
