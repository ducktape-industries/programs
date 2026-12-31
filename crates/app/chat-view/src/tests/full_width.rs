//! Full-width messages is off until the reader turns it on in Chat settings, is kept in the settings
//! the account's devices share, one for its phones and one for its desktops, and reaches what
//! conversations-view draws as `Given::full_width`: on a phone every room and thread, on a desktop a
//! thread, which then has the greater half of the window, and a room that is one talk.
use view::methods::{self, HostReturn, HostRoute, StoreGet};

use super::folds::{chosen, kept};
use super::frame::{given_to, thread_beside};
use super::phone::phone;
use super::*;
use crate::threads_open::ThreadsOpen;

const ROOM: &str = "chat-room-frame";
const THREAD: &str = "chat-thread-frame";
const DIVIDER: &str = "chat-thread-resize";
const SWITCH: &str = "chat-settings-full-width-switch";
const ON_PHONES: &str = "full-width";
const ON_DESKTOPS: &str = "full-width-on-desktops";

fn drawn_full_width(cx: &mut TestAppContext) -> bool {
    in_the_room_opened_from("chat-rooms-channel-general", cx)
}

fn in_the_room_opened_from(row: &str, cx: &mut TestAppContext) -> bool {
    cx.simulate_click(row);
    cx.run_until_parked();
    super::frame::given(cx).full_width
}

fn turn_it_over(cx: &mut TestAppContext) {
    if cx.find(SWITCH).is_none() {
        cx.simulate_click("chat-rooms-settings");
        cx.run_until_parked();
    }
    cx.simulate_click(SWITCH);
    cx.run_until_parked();
}

#[test]
fn a_phones_room_is_given_it_once_the_reader_turns_it_on_and_no_more_once_off() {
    let (mut cx, view) = phone();
    assert!(!drawn_full_width(&mut cx), "off by default");
    for on in [true, false] {
        home(&mut cx, &view);
        turn_it_over(&mut cx);
        assert!(cx.has_text("Full-width messages (Beta)"));
        assert_eq!(kept(&cx, ON_PHONES), Some(on), "where the devices share it");
        assert_eq!(kept(&cx, ON_DESKTOPS), None, "a desktop's own is untouched");
        let role = cx.interactivity(SWITCH).role;
        assert_eq!(role, Some(view::Role::Switch));
        cx.update(&view, |chat, _, cx| {
            chat.back(cx);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(drawn_full_width(&mut cx), on);
    }
}

fn is_framed(cx: &TestAppContext) -> bool {
    matches!(cx.find(ROOM), Some(wire::Node::Embed { .. }))
}

/// A desktop's room says so by its name, which drops the reader's rooms.
fn is_drawn_as_chosen(cx: &TestAppContext, is_touch: bool) -> bool {
    match is_touch {
        true => given_to(cx, ROOM).full_width,
        false => cx.find("chat-room-name").is_some(),
    }
}

#[test]
fn a_room_opened_first_waits_for_what_the_reader_chose_and_is_drawn_as_that_from_the_start() {
    for (is_touch, key) in [(false, ON_DESKTOPS), (true, ON_PHONES)] {
        let values = methods::encode(&chosen(key, true));
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        cx.host().never::<StoreGet>();
        cx.open::<Chat>();
        cx.simulate_touch(is_touch);
        cx.host().stream::<HostRoute>().send("general".to_owned());
        cx.run_until_parked();
        assert!(!is_framed(&cx), "who reads is not said yet");
        assert!(!cx.has_text("Channels"), "nor is the list drawn on the way");
        seat(&mut cx);
        assert!(!is_framed(&cx), "what they chose is still being read");
        assert!(cx.is_reading(&words::LOADING_CHANNEL), "{:?}", cx.texts());
        assert!(cx.has_text(&words::LOADING_CHANNEL));
        assert!(cx.find("chat-room-header").is_none());
        assert_eq!(
            cx.find("chat-room-page").is_some(),
            is_touch,
            "a phone's way back"
        );
        cx.host().handle::<StoreGet>(move |key| {
            Ok((key == "files-settings/values").then(|| values.clone()))
        });
        cx.host().answer_held::<StoreGet>();
        cx.run_until_parked();
        assert!(is_drawn_as_chosen(&cx, is_touch));
        assert!(!cx.is_reading(&words::LOADING_CHANNEL));
        assert!(!cx.has_text(&words::LOADING_CHANNEL));

        let stood = cx.snapshot().unwrap();
        let mut newer = TestAppContext::new();
        configure(&mut newer);
        newer.host().never::<StoreGet>();
        newer.restore::<Chat>(&stood).unwrap();
        newer.simulate_touch(is_touch);
        newer.run_until_parked();
        assert!(
            is_drawn_as_chosen(&newer, is_touch),
            "a newer view goes on with the room as it was"
        );
    }
}

#[test]
fn a_room_is_drawn_where_nothing_the_reader_chose_can_be_read() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host()
        .refuse::<StoreGet>("unavailable", "The store is shut.");
    cx.open::<Chat>();
    cx.host().stream::<HostRoute>().send("general".to_owned());
    seat(&mut cx);
    assert!(!super::frame::given(&cx).full_width);
}

#[test]
fn a_desktop_offers_its_own_and_is_not_moved_by_a_phones() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.full_width.on_phones = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!super::frame::given(&cx).full_width);
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-settings");
    cx.run_until_parked();
    assert!(cx.has_text("Full-width messages (Beta)"));
    cx.simulate_click(SWITCH);
    cx.run_until_parked();
    assert_eq!(kept(&cx, ON_DESKTOPS), Some(true));
    assert_eq!(kept(&cx, ON_PHONES), None);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    thread_beside(&mut cx, 2);
    assert!(given_to(&cx, THREAD).full_width);
}

fn on_a_desktop(width: f32) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    cx.simulate_resize(width, 900.);
    change(&mut cx, &view, |chat| chat.full_width.on_desktops = true);
    thread_beside(&mut cx, 2);
    (cx, view)
}

fn change(cx: &mut TestAppContext, view: &Entity<Chat>, how: impl FnOnce(&mut Chat)) {
    cx.update(view, |chat, _, cx| {
        how(chat);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn on_a_desktop_a_room_stays_rows_beside_a_thread_at_its_whole_width() {
    let (mut cx, view) = on_a_desktop(1388.);
    let given = |cx: &TestAppContext| [ROOM, THREAD].map(|frame| given_to(cx, frame).full_width);
    assert_eq!(given(&cx), [false, true]);
    change(&mut cx, &view, |chat| chat.full_width.on_desktops = false);
    assert_eq!(given(&cx), [false, false]);
    change(&mut cx, &view, |chat| {
        chat.full_width.on_desktops = true;
        chat.threads_open.open = ThreadsOpen::BelowTheirMessage;
    });
    assert!(
        given_to(&cx, ROOM).full_width,
        "a thread stands in the room"
    );
    change(&mut cx, &view, |chat| {
        chat.threads_open.open = ThreadsOpen::BesideTheRoom;
    });
    cx.update(&view, |chat, _, cx| chat.choose("dm-7-8".to_owned(), cx));
    cx.run_until_parked();
    assert!(given_to(&cx, ROOM).full_width, "a direct room is one talk");
}

#[test]
fn a_thread_at_its_whole_width_has_the_greater_half_until_its_reader_drags_it() {
    let (mut cx, view) = on_a_desktop(1388.);
    let hold = |cx: &TestAppContext| {
        let hold = cx.hold(DIVIDER).expect("the divider holds the thread");
        [hold.size, hold.min, hold.max].map(f32::round)
    };
    assert_eq!(hold(&cx), [791., 280., 1048.]);
    cx.simulate_resize(780., 900.);
    assert_eq!(hold(&cx), [440., 280., 440.], "the room keeps its least");
    cx.simulate_resize(1388., 900.);
    cx.simulate_drag(DIVIDER, 100., 0.);
    assert_eq!(hold(&cx), [691., 280., 1048.]);
    change(&mut cx, &view, |chat| chat.full_width.on_desktops = false);
    assert_eq!(
        hold(&cx),
        [330., 280., 1048.],
        "off, it is as wide as it was"
    );
}

#[test]
fn a_place_from_when_a_room_listed_its_topics_is_that_room_with_no_thread() {
    let (mut cx, view) = on_a_desktop(1388.);
    let place = borsh::to_vec(&("general", 7u64)).unwrap();
    cx.host().stream::<HostReturn>().send(place);
    cx.run_until_parked();
    assert_eq!(beside(&mut cx, &view), None);
    view.read(|chat| {
        assert_eq!(chat.room_id(), "general");
        assert_eq!(chat.visit.shown(), 7);
    });
}
