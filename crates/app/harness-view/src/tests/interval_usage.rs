use super::*;

pub(super) fn sample() -> harness::UsageRecord {
    harness::UsageRecord {
        agent: SCOUT,
        conversation: 7,
        frame: Some(3),
        event: 1,
        height: 9001,
        time: LAST_TIME,
        started: Some(LAST_TIME - 40),
        finished: Some(LAST_TIME),
        execution: Some("model/1".into()),
        attribution_known: true,
        kind: harness::UsageKind::Model {
            model: "reported-model".into(),
            usage: Usage {
                input: 100,
                output: 10,
                cache_read: 5,
                cache_write: 2,
            },
            tools: vec![
                harness::UsageTool {
                    id: "first".into(),
                    name: "network_call".into(),
                    server: false,
                },
                harness::UsageTool {
                    id: "second".into(),
                    name: "network_query".into(),
                    server: false,
                },
            ],
        },
    }
}

#[test]
fn a_call_that_asked_one_tool_says_one() {
    let mut record = sample();
    if let harness::UsageKind::Model { tools, .. } = &mut record.kind {
        tools.truncate(1);
    }
    let net = Net {
        usage: vec![record],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    presses(&mut cx, &["agent-12", "usage-models-0", "usage-call-1"]);
    assert!(
        cx.has_text("100 input · 10 output · 5 cache read · 2 cache write · 1 tool call asked"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_opened_call_says_what_is_known_of_it_and_nothing_of_what_is_not() {
    let failed = harness::UsageRecord {
        event: 719,
        height: 550,
        frame: Some(50),
        started: None,
        finished: None,
        execution: None,
        ..sample()
    };
    let unframed = harness::UsageRecord {
        event: 720,
        frame: None,
        ..failed.clone()
    };
    let net = Net {
        usage: vec![sample(), failed, unframed],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    presses(&mut cx, &["agent-12", "usage-models-0"]);
    for (call, says, took) in [
        (
            1,
            "Event 1 · Explorer 9001 · frame 3 · execution model/1",
            true,
        ),
        (719, "Event 719 · Explorer 550 · frame 50", false),
        (720, "Event 720 · Explorer 550", false),
    ] {
        presses(&mut cx, &[&format!("usage-call-{call}")]);
        assert!(cx.has_text(says), "{:?}", cx.texts());
        assert_eq!(cx.has_text("Took 40 ms"), took, "{:?}", cx.texts());
        presses(&mut cx, &[&format!("usage-call-{call}")]);
    }
}

#[test]
fn a_count_nobody_told_is_not_shown_as_none() {
    let mut record = sample();
    if let harness::UsageKind::Model { usage, .. } = &mut record.kind {
        *usage = Usage::default();
    }
    let net = Net {
        usage: vec![record],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    presses(&mut cx, &["agent-12"]);
    assert!(cx.has_text("tokens not recorded"), "{:?}", cx.texts());
    assert!(!cx.has_text("0 tokens each"), "{:?}", cx.texts());
    presses(&mut cx, &["usage-models-0", "usage-call-1"]);
    assert!(!cx.has_text("0 tokens"), "{:?}", cx.texts());
    let none = "0 input · 0 output · 0 cache read · 0 cache write · 2 tool calls asked";
    assert!(!cx.has_text(none), "{:?}", cx.texts());
    assert!(cx.has_text("2 tool calls asked"), "{:?}", cx.texts());
}

const PROBLEM: &str = "Use YYYY-MM-DD dates, with End after Start. Dates are UTC.";

#[test]
fn the_metrics_show_the_ranges_figures_and_a_row_opens_the_calls_behind_it() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    for text in ["Tokens", "117", "Response time", "Models", "reported-model"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(
        !cx.has_text("0 input · 0 output · 0 cache read · 0 cache write"),
        "no all-zero lines: {:?}",
        cx.texts()
    );
    cx.simulate_click("usage-models-0");
    cx.run_until_parked();
    assert!(
        cx.has_text("Model response · reported-model"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("117 tokens"), "{:?}", cx.texts());
    cx.simulate_click("usage-call-1");
    cx.run_until_parked();
    assert!(
        cx.has_text("100 input · 10 output · 5 cache read · 2 cache write · 2 tool calls asked"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Show every call"), "{:?}", cx.texts());
    cx.simulate_click("usage-clear-filter");
    cx.run_until_parked();
    assert!(
        cx.has_text("Every call in the last 7 days, newest first"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn refresh_says_the_figures_are_up_to_date_or_why_they_were_not_read() {
    let (mut cx, net) = seated(Net::default(), EDDY);
    presses(&mut cx, &["agent-12", "usage-refresh"]);
    assert_eq!(cx.answers(), [(1, "Up to date")]);
    assert!(!cx.interactivity("usage-refresh").aria.busy);
    net.borrow_mut().refuses = Some(|query| matches!(query, harness::Query::UsageSums { .. }));
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    presses(&mut cx, &["usage-refresh"]);
    assert!(cx.find("usage-kept-refused").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("117"), "{:?}", cx.texts());
    net.borrow_mut().refuses = None;
    presses(&mut cx, &["usage-kept-retry"]);
    assert!(cx.find("usage-kept-refused").is_none(), "{:?}", cx.texts());
}

#[test]
fn custom_dates_read_their_range_and_a_wrong_one_says_why() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("usage-span-custom");
    cx.run_until_parked();
    cx.simulate_input("usage-from", "2025-10-08");
    cx.simulate_input("usage-to", "2025-10-10");
    cx.simulate_click("usage-apply");
    cx.run_until_parked();
    assert!(cx.has_text("117"), "{:?}", cx.texts());
    cx.simulate_input("usage-to", "2025-10-07");
    cx.simulate_click("usage-apply");
    cx.run_until_parked();
    assert!(cx.has_text(PROBLEM), "{:?}", cx.texts());
    cx.simulate_click("usage-span-7d");
    cx.run_until_parked();
    assert!(!cx.has_text(PROBLEM), "{:?}", cx.texts());
}
