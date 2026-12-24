//! Full-width messages is off until the reader turns it on in a phone's Chat settings, is kept in
//! the settings the account's devices share, and reaches the room conversations-view draws as
//! `Given::full_width` on a phone alone.
use super::folds::kept;
use super::phone::phone;
use super::*;

const SWITCH: &str = "chat-settings-full-width-switch";
const KEPT: &str = "full-width";

fn drawn_full_width(cx: &mut TestAppContext) -> bool {
    cx.simulate_click("chat-rooms-channel-general");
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
        assert_eq!(kept(&cx, KEPT), Some(on), "kept where the devices share it");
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
fn a_desktop_neither_offers_it_nor_draws_it_where_a_phone_turned_it_on() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        chat.full_width.on = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!super::frame::given(&cx).full_width);
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-settings");
    cx.run_until_parked();
    assert!(cx.find("chat-settings-fold-switch").is_some());
    assert!(cx.find(SWITCH).is_none());
}
