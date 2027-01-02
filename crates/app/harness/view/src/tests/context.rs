use super::*;
use harness::{ContextKind, ContextReport, ContextShare, FrameShare, ToolShare};

pub(super) fn report() -> ContextReport {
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
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    assert!(cx.has_text("Context now · 50.0k"));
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
fn the_context_is_asked_once_a_turn_and_only_while_its_page_is_open() {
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
    opens_the_conversation(&mut cx);
    assert_eq!(asked(&cx), 0);
    for time in ["first", "second"] {
        opens_its_usage(&mut cx);
        assert_eq!(asked(&cx), 1, "no turn before the {time} time");
        presses(&mut cx, &["used-back"]);
    }
    shared.borrow_mut().threads[0].seen += 1;
    changes.moved();
    cx.run_until_parked();
    assert_eq!(asked(&cx), 1, "nobody looks at it");
    opens_its_usage(&mut cx);
    assert_eq!(asked(&cx), 2);
    assert!(cx.has_text("Context now · 50.0k"), "{:?}", cx.texts());
}

/// What a conversation uses, its context refused until now.
fn no_longer_refused() -> TestAppContext {
    let net = Net {
        contexts: vec![(7, report())],
        refuses: Some(|query: &harness::Query| matches!(query, harness::Query::Context { .. })),
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    assert!(!cx.has_text("Context now · 50.0k"), "{:?}", cx.texts());
    shared.borrow_mut().refuses = None;
    cx
}

#[test]
fn a_context_that_was_refused_is_asked_for_as_its_page_opens_again() {
    let mut cx = no_longer_refused();
    presses(&mut cx, &["used-back"]);
    opens_its_usage(&mut cx);
    assert!(cx.has_text("Context now · 50.0k"), "{:?}", cx.texts());
}

#[test]
fn a_context_that_was_refused_is_asked_for_by_a_press() {
    let mut cx = no_longer_refused();
    presses(&mut cx, &["context-retry"]);
    assert!(cx.has_text("Context now · 50.0k"), "{:?}", cx.texts());
}

#[test]
fn a_long_name_and_what_was_opened_beside_it_reflow_with_the_window() {
    use view::{Styled, div};

    let hash = "52696d0c0b2316ee21750e9bd668264c".repeat(2);
    let url = format!("https://example.org/changes/{hash}/{hash}");
    let raw = serde_json::json!({(hash.clone()): url}).to_string();
    let mut context = report();
    context.tools[0].tool = hash.clone();
    context.largest[0].tool = Some(hash.clone());
    let result = Body::Result {
        call: hash.clone(),
        tool: hash.clone(),
        text: raw.clone(),
        failed: false,
    };
    let mut net = Net {
        frames: vec![(7, post(1, &url)), (7, frame(2, result))],
        contexts: vec![(7, context)],
        ..Net::default()
    };
    net.threads[0].frames = 2;
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    let mut wrapping = div().max_w_full();
    let widest = wrapping.style().max_size.width;
    let wraps = div().flex_wrap().style().flex_wrap;
    for width in [1280., 480., 1280.] {
        cx.simulate_resize(width, 900.);
        cx.run_until_parked();
        for key in [format!("context-tool-{hash}"), "payload-context-2".into()] {
            assert!(cx.style(&key).size.height.is_none());
            assert_eq!(cx.style(&key).flex_wrap, wraps);
            for child in cx.node(&key).children() {
                let cell = &cx.styles()[child.style().unwrap()];
                assert_eq!(cell.max_size.width, widest);
                assert!(cell.text.text_overflow.is_none());
            }
        }
    }
    presses(&mut cx, &["payload-context-2", "payload-raw-context-2"]);
    for width in [480., 1280.] {
        cx.simulate_resize(width, 900.);
        cx.run_until_parked();
        assert!(cx.has_text(&raw));
        assert!(cx.has_text(&url));
        assert!(cx.find("conversation-used").is_some());
    }
    presses(&mut cx, &["payload-copy"]);
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [raw]);
}
