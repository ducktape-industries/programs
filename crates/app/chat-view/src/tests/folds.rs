//! A long message draws shut to six lines with Show more, opens to Show less and shuts again,
//! in both chat shells; a short one has no toggle.
use super::*;

const FOLD: &str = "chat-message-m1-fold";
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
        cx.simulate_bounds("chat-message-m2-fold-measure", (0., 600.), (360., 20.));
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
