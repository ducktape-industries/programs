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

#[test]
fn the_context_is_asked_once_a_turn_and_only_while_its_panel_is_open() {
    let net = Net {
        contexts: vec![(7, report())],
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    let asked = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Query<harness::Harness>>();
        let of_context = |query: &&harness::Query| matches!(query, harness::Query::Context { .. });
        asked.iter().filter(of_context).count()
    };
    let toggled = |cx: &mut TestAppContext| {
        cx.simulate_click("thread-context-toggle");
        cx.run_until_parked();
        asked(cx)
    };
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert_eq!(asked(&cx), 0);
    for step in ["opens", "closes", "opens again", "closes again"] {
        assert_eq!(toggled(&mut cx), 1, "it {step} with no turn between");
    }
    shared.borrow_mut().threads[0].seen += 1;
    changes.moved();
    cx.run_until_parked();
    assert_eq!(asked(&cx), 1, "nobody looks at it");
    assert_eq!(toggled(&mut cx), 2);
    assert!(cx.has_text("Context · 50.0k"), "{:?}", cx.texts());
}

#[test]
fn a_context_that_was_refused_is_asked_for_as_its_panel_opens_again() {
    let net = Net {
        contexts: vec![(7, report())],
        refuses: Some(|query: &harness::Query| matches!(query, harness::Query::Context { .. })),
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    for key in [
        "agent-12",
        "agent-tab-conversations",
        "thread-7",
        "thread-context-toggle",
    ] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(!cx.has_text("Context · 50.0k"), "{:?}", cx.texts());
    shared.borrow_mut().refuses = None;
    for _ in ["closes", "opens"] {
        cx.simulate_click("thread-context-toggle");
        cx.run_until_parked();
    }
    assert!(cx.has_text("Context · 50.0k"), "{:?}", cx.texts());
}

#[test]
fn conversation_panes_reflow_with_the_panel_open() {
    use view::{Styled, div};

    let hash = "52696d0c0b2316ee21750e9bd668264c".repeat(2);
    let url = format!("https://example.org/changes/{hash}/{hash}");
    let raw = serde_json::json!({(hash.clone()): url}).to_string();
    let mut context = report();
    context.tools[0].tool = hash.clone();
    context.largest[0].tool = Some(hash.clone());
    let mut partial = streaming();
    partial.said[1] = Said::Text(url.clone());
    let mut net = Net {
        frames: vec![
            (7, post(1, &url)),
            (
                7,
                frame(
                    2,
                    Body::Result {
                        call: hash.clone(),
                        tool: hash.clone(),
                        text: raw.clone(),
                        failed: false,
                    },
                ),
            ),
        ],
        held: vec![(7, post(3, &hash).body)],
        contexts: vec![(7, context)],
        partials: vec![(7, partial)],
        ..Net::default()
    };
    net.threads[0].frames = 2;
    net.threads[0].held = 1;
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
    let mut share = div().flex_1().min_w_0();
    let mut wrapping = div().max_w_full().whitespace_normal();
    let normal = wrapping.style().text.white_space;
    let summary = div().max_h(view::relative(0.5)).style().max_size.height;
    for width in [1280., 480., 1280.] {
        cx.simulate_resize(width, 900.);
        cx.run_until_parked();
        for key in ["thread-column", "payload-panel"] {
            let pane = cx.style(key);
            assert_eq!(pane.flex_basis, share.style().flex_basis);
            assert_eq!(pane.flex_grow, share.style().flex_grow);
            assert_eq!(pane.min_size.width, share.style().min_size.width);
        }
        assert_eq!(cx.style("thread-summary").max_size.height, summary);
        assert!(cx.style("thread-summary").overflow.y.is_some());
        assert_eq!(cx.style("meta-1").text.white_space, normal);
        for (key, text) in [("held-0", &hash), ("entry-1", &url), ("partial-1", &url)] {
            let node = cx.node(key);
            let block = if node.children()[0].text().is_some() {
                node
            } else {
                node.children().last().unwrap()
            };
            assert_eq!(block.children()[0].text(), Some(text.as_str()));
            let style = &cx.styles()[block.style().unwrap()];
            assert_eq!(style.text.white_space, normal);
            assert!(style.text.text_overflow.is_none());
        }
        for key in [format!("context-tool-{hash}"), "payload-context-2".into()] {
            assert!(cx.style(&key).size.height.is_none());
            assert_eq!(
                cx.style(&key).flex_wrap,
                div().flex_wrap().style().flex_wrap
            );
            for child in cx.node(&key).children() {
                let cell = &cx.styles()[child.style().unwrap()];
                assert_eq!(cell.max_size.width, wrapping.style().max_size.width);
                assert!(cell.text.text_overflow.is_none());
            }
        }
    }
    for key in ["payload-result-2", "payload-raw-result-2"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    for width in [480., 1280.] {
        cx.simulate_resize(width, 900.);
        cx.run_until_parked();
        assert!(cx.has_text(&raw));
        assert!(cx.has_text(&url));
        assert!(cx.find("entry-2").is_some());
    }
    cx.simulate_click("payload-copy");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [raw]);
}
