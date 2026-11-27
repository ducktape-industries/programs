//! A spec block in a message draws through json-render, and a press on it redraws the message.
use super::*;

const SPEC: &str = r#"```spec
{"root":"card","elements":{
"card":{"type":"Card","props":{"title":"Counter"},"children":["said","go","send"]},
"said":{"type":"Text","props":{"text":{"$template":"Pressed ${/count} times"}}},
"go":{"type":"Button","props":{"label":"Press"},"on":{"press":{"action":"setState","params":{"statePath":"/count","value":1}}}},
"send":{"type":"Button","props":{"label":"Post"},"on":{"press":{"action":"op","params":{"program":"chat","op":{"ping":{}}}}}}
},"state":{"count":0}}
```"#;

#[test]
fn a_spec_block_draws_and_redraws_on_a_press_in_both_shells() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        let mut message = row(3, 7, SPEC);
        message.blocks = conversations::parse_message(SPEC);
        cx.update(&view, |chat, _, cx| {
            chat.room
                .as_mut()
                .unwrap()
                .messages
                .ready_mut()
                .unwrap()
                .push(message);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.has_text("Counter"), "touch {touch}");
        assert!(cx.has_text("Pressed 0 times"), "touch {touch}");
        cx.simulate_click("chat-message-m3-block-0-go");
        cx.run_until_parked();
        assert!(cx.has_text("Pressed 1 times"), "touch {touch}");
        cx.simulate_click("chat-message-m3-block-0-send");
        cx.run_until_parked();
        assert!(
            cx.has_text("Sends this op to chat as you."),
            "touch {touch}"
        );
        cx.simulate_click("chat-message-m3-block-0-approval-cancel");
        cx.run_until_parked();
        assert!(
            !cx.has_text("Sends this op to chat as you."),
            "touch {touch}"
        );
        assert!(cx.has_text("Cancelled"), "touch {touch}");
    }
}

#[test]
fn the_ops_a_reader_settled_are_kept_approved_or_cancelled() {
    let specs = crate::specs::Specs::default();
    let settled = [("ping".to_owned(), true), ("wave".to_owned(), false)];
    let kept: crate::specs::Kept = [("chat-message-m3-block-0".to_owned(), settled.into())].into();
    specs.keep(kept.clone());
    assert_eq!(specs.kept(), kept);
}
