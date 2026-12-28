//! Full-width messages is off until the reader turns it on in Chat settings, is kept in the settings
//! the account's devices share, one for its phones and one for its desktops, and reaches the room
//! conversations-view draws as `Given::full_width`.
use files_sealed::settings::{self, Declared, Kind, Values, Write};
use view::methods::{self, HostRoute, StoreGet};

use super::folds::kept;
use super::phone::phone;
use super::*;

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
    matches!(cx.find("chat-room-frame"), Some(wire::Node::Embed { .. }))
}

#[test]
fn a_room_opened_first_waits_for_what_the_reader_chose_and_is_drawn_as_that_from_the_start() {
    for (is_touch, key) in [(false, ON_DESKTOPS), (true, ON_PHONES)] {
        let declared = Declared::new(vec![settings::field(key, Kind::Flag)]).unwrap();
        let mut values = Values::default();
        let on = (key.to_owned(), Some(settings::encode(&true)));
        values.keep(&declared, Write::Edit, [on]).unwrap();
        let values = methods::encode(&values);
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
        assert!(!cx.has_text(&words::LOADING_CHANNEL), "its rows say so");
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
        assert!(super::frame::given(&cx).full_width);
        assert!(!cx.is_reading(&words::LOADING_CHANNEL));

        let stood = cx.snapshot().unwrap();
        let mut newer = TestAppContext::new();
        configure(&mut newer);
        newer.host().never::<StoreGet>();
        newer.restore::<Chat>(&stood).unwrap();
        newer.simulate_touch(is_touch);
        newer.run_until_parked();
        let is_full_width = super::frame::given(&newer).full_width;
        assert!(
            is_full_width,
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
    assert!(in_the_room_opened_from(
        "chat-sidebar-channel-general",
        &mut cx
    ));
}
