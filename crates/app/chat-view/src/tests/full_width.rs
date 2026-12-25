//! Full-width messages is off until the reader turns it on in Chat settings, is kept in the settings
//! the account's devices share, one for its phones and one for its desktops, and reaches the room
//! conversations-view draws as `Given::full_width`.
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
