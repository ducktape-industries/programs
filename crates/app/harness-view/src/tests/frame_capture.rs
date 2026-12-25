use super::conversation::{tells, tells_none};
use super::*;

fn capture() -> Vec<Frame> {
    let turn = |id: &str| Body::Turn {
        model: "model".into(),
        config: SNAPSHOT,
        said: vec![Said::ToolUse {
            id: id.into(),
            name: "probe".into(),
            input: format!("input-{id}"),
        }],
        stop: Stop::ToolUse,
        usage: Usage::default(),
    };
    vec![
        frame(1, turn("first")),
        frame(
            2,
            Body::Receipt {
                call: "first".into(),
                tool: "probe".into(),
            },
        ),
        frame(3, turn("second")),
        post(4, "question-during-call?"),
        frame(
            5,
            Body::Arrived {
                call: "first".into(),
                tool: "probe".into(),
                text: "arrival-first".into(),
                failed: false,
            },
        ),
        frame(
            6,
            Body::Result {
                call: "second".into(),
                tool: "probe".into(),
                text: "failed-second".into(),
                failed: true,
            },
        ),
        frame(
            7,
            Body::Refused {
                call: "first".into(),
                tool: "probe".into(),
                problem: "refusal-first".into(),
            },
        ),
        frame(
            8,
            Body::Notice {
                text: "notice-last".into(),
            },
        ),
    ]
}

#[test]
fn a_window_and_a_phone_keep_interleaved_calls_and_human_input_in_order() {
    for touch in [false, true] {
        let mut net = Net {
            frames: capture().into_iter().map(|frame| (7, frame)).collect(),
            ..Net::default()
        };
        net.threads[0].frames = 8;
        let (mut cx, _) = seated(net, EDDY);
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
        }
        opens_the_conversation(&mut cx);
        let texts = cx.texts();
        let mut previous = None;
        for text in [
            "input-first",
            "input-second",
            "question-during-call?",
            "notice-last",
        ] {
            let at = texts
                .iter()
                .position(|word| word == text)
                .unwrap_or_else(|| panic!("{text}: {texts:?}"));
            assert!(
                previous.is_none_or(|before| before < at),
                "{text}: {texts:?}"
            );
            assert_eq!(texts.iter().filter(|word| *word == text).count(), 1);
            previous = Some(at);
        }
        tells(&cx, "step-3-0", &["probe", "Refused"]);
        presses(&mut cx, &["step-1-0-press"]);
        let first = ["Sent", "input-first", "Came back", "arrival-first"];
        tells(&cx, "step-1-0", &first);
        tells_none(&cx, "step-1-0", &["second"]);
        presses(&mut cx, &["step-3-0-press", "payload-step-3-0-back"]);
        tells(&cx, "payload-detail", &["Refused", "failed-second"]);
        tells_none(&cx, "payload-detail", &["first", "input"]);
        presses(&mut cx, &["payload-close"]);
        tells(&cx, "step-1-0", &first);
        for seq in 1..=8 {
            assert!(cx.find(&format!("step-{seq}")).is_some());
        }
    }
}
