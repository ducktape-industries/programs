//! A long message draws shut to ten lines with Show more, opens to Show less and shuts again,
//! in both chat shells; a short one has no toggle, and only its text folds.
use super::*;

const FOLD: &str = "chat-message-m1-fold-0";
const TOGGLE: &str = "chat-message-m1-fold-toggle";

#[test]
fn a_long_message_draws_shut_until_show_more() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        cx.update(&view, |chat, _, cx| {
            let long = row(1, 7, &"a line of a crash log ".repeat(120));
            let short = row(2, 7, "short");
            chat.room.as_mut().unwrap().messages = super::ready(vec![long, short]);
            cx.notify();
        });
        cx.run_until_parked();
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
        let long = "a line of a crash log ".repeat(120);
        let mut message = parsed_row(1, 7, &format!("{long}\n\n{long}"));
        let picture = chat::message::Attachment {
            path: "/chat/general/m1/shot.png".into(),
            snapshot: [5; 32],
            name: "shot.png".into(),
            size: 3,
            content_type: "image/png".into(),
        };
        message.blocks.insert(1, chat::Block::Attachment(picture));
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
        let (cx, _view) = super::gallery::gallery_room(touch, 3);
        assert!(
            cx.find("chat-message-m3-fold-0").is_none(),
            "no text, no fold, touch {touch}"
        );
        assert!(cx.find("chat-message-m3-fold-toggle").is_none());
    }
}
