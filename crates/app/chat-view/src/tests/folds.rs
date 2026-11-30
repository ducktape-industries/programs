//! Fold long messages is off until the reader turns it on behind the Chat settings gear, and is
//! kept on the device; on, a long message draws shut to ten lines with Show more, opens to Show
//! less and shuts again, in both chat shells; a short one has no toggle, and only its text folds.
use super::*;
use view::methods::{self, StoreGet, StoreSet};

const FOLD: &str = "chat-message-m1-fold-0";
const TOGGLE: &str = "chat-message-m1-fold-toggle";

fn folding(cx: &mut TestAppContext, view: &Entity<Chat>) {
    cx.update(view, |chat, _, cx| {
        chat.folds.on = true;
        cx.notify();
    });
}

fn long_message(cx: &mut TestAppContext, view: &Entity<Chat>) {
    cx.update(view, |chat, _, cx| {
        let long = row(1, 7, &"a line of a crash log ".repeat(120));
        let short = row(2, 7, "short");
        chat.room.as_mut().unwrap().messages = super::ready(vec![long, short]);
        cx.notify();
    });
    cx.run_until_parked();
}

fn kept(cx: &TestAppContext) -> Option<bool> {
    let sets = cx.host().requests::<StoreSet>();
    let (_, value) = sets.into_iter().rfind(|(key, _)| key == "fold")?;
    Some(methods::decode(&value.expect("a set, not a removal")).unwrap())
}

#[test]
fn long_messages_draw_whole_until_the_reader_turns_folding_on() {
    let (mut cx, view) = opened();
    long_message(&mut cx, &view);
    assert!(cx.find(FOLD).is_none(), "off by default, nothing folds");
    assert!(cx.find(TOGGLE).is_none());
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
    assert!(
        cx.style(FOLD).max_size.height.is_some(),
        "on, the long one shuts"
    );
    cx.simulate_bounds(&format!("{FOLD}-measure"), (0., 0.), (360., 600.));
    cx.run_until_parked();
    assert!(cx.has_text("Show more"));
    home(&mut cx, &view);
    cx.simulate_click("chat-settings-fold-switch");
    cx.run_until_parked();
    assert_eq!(kept(&cx), Some(false));
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(cx.find(FOLD).is_none(), "off again, it draws whole");
    assert!(!cx.has_text("Show more"));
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

#[test]
fn a_long_message_draws_shut_until_show_more() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        folding(&mut cx, &view);
        long_message(&mut cx, &view);
        assert!(
            cx.style(FOLD).max_size.height.is_some(),
            "shut before layout, touch {touch}"
        );
        assert!(cx.find(TOGGLE).is_none(), "no toggle before it is measured");
        cx.simulate_bounds(&format!("{FOLD}-measure"), (0., 0.), (360., 600.));
        cx.simulate_bounds("chat-message-m2-fold-0-measure", (0., 600.), (360., 20.));
        cx.run_until_parked();
        assert!(cx.has_text("Show more"), "touch {touch}");
        assert!(
            cx.find("chat-message-m2-fold-toggle").is_none(),
            "a short message has no toggle"
        );
        cx.simulate_click(TOGGLE);
        cx.run_until_parked();
        assert!(cx.has_text("Show less"));
        assert!(
            cx.style(FOLD).max_size.height.is_none(),
            "open, it draws whole"
        );
        cx.simulate_click(TOGGLE);
        cx.run_until_parked();
        assert!(cx.has_text("Show more"));
        assert!(cx.style(FOLD).max_size.height.is_some(), "shut again");
    }
}

#[test]
fn a_picture_between_long_text_draws_whole_and_counts_no_line() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        folding(&mut cx, &view);
        let long = "a line of a crash log ".repeat(120);
        let mut message = parsed_row(1, 7, &format!("{long}\n\n{long}"));
        let picture = conversations::message::Attachment {
            path: "/chat/general/m1/shot.png".into(),
            snapshot: [5; 32],
            name: "shot.png".into(),
            size: 3,
            content_type: "image/png".into(),
        };
        message
            .blocks
            .insert(1, conversations::Block::Attachment(picture));
        cx.update(&view, |chat, _, cx| {
            chat.room.as_mut().unwrap().messages = super::ready(vec![message]);
            cx.notify();
        });
        cx.run_until_parked();
        let after = "chat-message-m1-fold-1";
        assert!(cx.style(FOLD).max_size.height.is_some(), "touch {touch}");
        assert!(cx.style(after).max_size.height.is_some());
        assert!(
            cx.find("chat-message-m1-fold-2").is_none(),
            "the picture is no run of text"
        );
        cx.simulate_bounds(&format!("{FOLD}-measure"), (0., 0.), (360., 100.));
        cx.simulate_bounds(&format!("{after}-measure"), (0., 400.), (360., 600.));
        cx.run_until_parked();
        assert!(cx.has_text("Show more"));
        cx.simulate_click(TOGGLE);
        cx.run_until_parked();
        assert!(cx.style(FOLD).max_size.height.is_none(), "open");
        assert!(cx.style(after).max_size.height.is_none());
    }
}

#[test]
fn a_message_of_pictures_alone_never_folds() {
    for touch in [false, true] {
        let (mut cx, view) = super::gallery::gallery_room(touch, 3);
        folding(&mut cx, &view);
        cx.run_until_parked();
        assert!(
            cx.find("chat-message-m3-fold-0").is_none(),
            "no text, no fold, touch {touch}"
        );
        assert!(cx.find("chat-message-m3-fold-toggle").is_none());
    }
}
