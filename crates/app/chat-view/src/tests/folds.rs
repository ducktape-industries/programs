//! Fold long messages is off until the reader turns it on behind the Chat settings gear, is kept
//! on the device, and reaches the room conversations-view draws as `Given::fold`.
use super::*;
use view::methods::{self, StoreGet, StoreSet};

fn kept(cx: &TestAppContext) -> Option<bool> {
    let sets = cx.host().requests::<StoreSet>();
    let (_, value) = sets.into_iter().rfind(|(key, _)| key == "fold")?;
    Some(methods::decode(&value.expect("a set, not a removal")).unwrap())
}

#[test]
fn folding_is_off_until_the_reader_turns_it_on_and_the_room_is_handed_it() {
    let (mut cx, view) = opened();
    assert!(!super::frame::given(&cx).fold, "off by default");
    assert!(
        cx.find("chat-settings-fold").is_none(),
        "the setting waits behind its gear"
    );
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-settings");
    cx.run_until_parked();
    assert!(
        cx.find("chat-settings").is_some(),
        "a popover under the gear"
    );
    let switch = cx.interactivity("chat-settings-fold-switch");
    assert_eq!(switch.role, Some(view::Role::Switch));
    assert!(cx.has_text("Fold long messages"));
    cx.simulate_click("chat-settings-fold-switch");
    cx.run_until_parked();
    assert_eq!(kept(&cx), Some(true), "kept on the device");
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(super::frame::given(&cx).fold, "on, the room folds");
    home(&mut cx, &view);
    cx.simulate_click("chat-settings-fold-switch");
    cx.run_until_parked();
    assert_eq!(kept(&cx), Some(false));
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(!super::frame::given(&cx).fold, "off again");
}

#[test]
fn the_kept_setting_folds_from_the_start() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().handle::<StoreGet>(|key| {
        Ok(match key.as_str() {
            "fold" => Some(methods::encode(&true)),
            _ => None,
        })
    });
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    assert!(view.read(|chat| chat.folds.on), "read back from the device");
}

#[test]
fn the_phone_has_the_gear_on_its_rooms_page() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    cx.simulate_touch(true);
    cx.simulate_click("chat-rooms-settings");
    cx.run_until_parked();
    assert!(
        cx.find("chat-settings-sheet").is_some(),
        "a sheet on the phone"
    );
    assert!(cx.find("chat-settings-fold-switch").is_some());
    cx.update(&view, |chat, _, cx| {
        chat.back(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.find("chat-settings-sheet").is_none(),
        "Back closes it first"
    );
}
