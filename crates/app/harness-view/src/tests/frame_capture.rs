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
fn desktop_and_touch_keep_interleaved_calls_and_human_input_in_order() {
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
        for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
            cx.simulate_click(key);
            cx.run_until_parked();
        }
        let texts = cx.texts();
        let mut previous = None;
        for text in [
            "input-first",
            "System · accepted · first",
            "input-second",
            "question-during-call?",
            "arrival-first",
            "failed-second",
            "refusal-first",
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
        assert!(cx.has_text("User"));
        assert!(cx.has_text("Assistant · asked for tool calls"));
        assert!(cx.has_text("System · arrived · first"));
        cx.simulate_click("payload-call-1-0");
        cx.run_until_parked();
        let detail = serde_json::to_string(cx.find("payload-detail").unwrap()).unwrap();
        assert!(detail.contains("input-first"));
        assert!(!detail.contains("input-second"));
        assert!(!detail.contains("arrival-first"));
        cx.simulate_click("payload-close");
        cx.run_until_parked();
        cx.simulate_click("payload-result-6");
        cx.run_until_parked();
        let detail = serde_json::to_string(cx.find("payload-detail").unwrap()).unwrap();
        assert!(detail.contains("failed-second"));
        assert!(!detail.contains("input-second"));
        assert!(!detail.contains("arrival-first"));
        assert!(cx.has_text("question-during-call?"));
        cx.simulate_click("payload-close");
        cx.run_until_parked();
        for seq in 1..=8 {
            assert!(cx.find(&format!("entry-{seq}")).is_some());
        }
    }
}
