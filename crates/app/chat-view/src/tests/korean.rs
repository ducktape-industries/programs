//! Chat read in Korean: every word of its own that it draws or names a thing by is Korean, beside
//! what people wrote and programs named, and it is English again once its reader is.
use super::room_menus::right_press;
use super::*;

const GIVEN: [&str; 11] = [
    "General",
    "Review web#3",
    "eddy",
    "reviewer",
    "forge",
    "ada",
    "dm",
    "Files",
    "@channel",
    "@here",
    "@all",
];

pub(super) fn read_in(cx: &mut TestAppContext, language: &str) {
    cx.simulate_locale(&[language]);
    cx.run_until_parked();
}

pub(super) fn is_korean(cx: &TestAppContext) {
    assert_eq!(cx.left_in_english(&GIVEN), [""; 0]);
}

#[test]
fn a_room_and_its_details_are_korean_and_english_again_with_their_reader() {
    let (mut cx, _view) = opened();
    seating(&cx, &[7, 10]);
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    let english = cx.texts();
    read_in(&mut cx, "ko-KR");
    is_korean(&cx);
    read_in(&mut cx, "en-GB");
    assert_eq!(cx.texts(), english);
}

#[test]
fn the_rooms_and_a_rooms_menu_are_korean() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    read_in(&mut cx, "ko-KR");
    is_korean(&cx);
    right_press(&mut cx, "chat-sidebar-channel-general");
    assert!(cx.has_text("링크 복사"), "{:?}", cx.texts());
    is_korean(&cx);
}

#[test]
fn a_channel_refused_for_its_name_says_why_in_the_language_read_now() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-channel");
    cx.simulate_submit("chat-create-name");
    cx.run_until_parked();
    assert!(cx.has_text("Enter a channel name"), "{:?}", cx.texts());
    read_in(&mut cx, "ko-KR");
    assert!(cx.has_text("채널 이름을 입력하세요"), "{:?}", cx.texts());
    is_korean(&cx);
}
