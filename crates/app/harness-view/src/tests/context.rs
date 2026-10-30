use super::*;
use harness::{ContextKind, ContextReport, ContextShare, FrameShare, ToolShare};

fn report() -> ContextReport {
    ContextReport {
        from: 1,
        through: 2,
        calls: 1,
        measured: 50_000,
        start: 30_000,
        unsent: 0,
        other: 0,
        kinds: vec![
            ContextShare {
                kind: ContextKind::Post,
                tokens: 5_000,
                frames: 1,
            },
            ContextShare {
                kind: ContextKind::Result,
                tokens: 15_000,
                frames: 1,
            },
        ],
        tools: vec![ToolShare {
            tool: "files_read".into(),
            tokens: 15_000,
            frames: 1,
        }],
        largest: vec![FrameShare {
            seq: 2,
            kind: ContextKind::Result,
            tool: Some("files_read".into()),
            tokens: 15_000,
        }],
    }
}

#[test]
fn a_conversation_shows_what_fills_its_context_and_opens_its_largest_frame() {
    let result = Body::Result {
        call: "c1".into(),
        tool: "files_read".into(),
        text: "the-read-file".into(),
        failed: false,
    };
    let mut net = Net {
        frames: vec![(7, post(1, "hello")), (7, frame(2, result))],
        contexts: vec![(7, report())],
        ..Net::default()
    };
    net.threads[0].frames = 2;
    let (mut cx, _) = seated(net, EDDY);
    for key in [
        "agent-12",
        "agent-tab-conversations",
        "thread-7",
        "thread-context-toggle",
    ] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(cx.has_text("Context · 50.0k"));
    assert!(cx.has_text("System prompt and tools"));
    assert!(cx.has_text("Messages heard"));
    assert!(cx.has_text("Tool results"));
    assert!(cx.has_text("files_read"));
    cx.simulate_click("payload-context-2");
    cx.run_until_parked();
    let detail = serde_json::to_string(cx.find("payload-detail").unwrap()).unwrap();
    assert!(detail.contains("the-read-file"));
}
