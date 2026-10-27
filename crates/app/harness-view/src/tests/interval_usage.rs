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
fn desktop_expands_recorded_evidence_without_assigning_tokens_to_generated_tools() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.has_text("100 input · 10 output · 5 cache read · 2 cache write"));
    assert!(!cx.has_text("Usage · 39,926 tokens over 1 conversation shown"));
    cx.simulate_click("usage-event-1");
    cx.run_until_parked();
    assert!(cx.has_text("Model reported-model · input 100 · output 10 · cache read 5 · cache write 2. Generated tools: network_call (first), network_query (second)"),"{:?}",cx.texts());
    cx.simulate_click("usage-group-Model");
    cx.run_until_parked();
    cx.simulate_click("usage-filter-reported-model");
    cx.run_until_parked();
    assert!(cx.has_text("Show all activity"));
}

#[test]
fn custom_dates_and_invalid_ranges_use_the_same_query_evidence() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_input("usage-from", "2025-10-08");
    cx.simulate_input("usage-to", "2025-10-10");
    cx.simulate_click("usage-apply");
    cx.run_until_parked();
    assert!(cx.has_text("100 input · 10 output · 5 cache read · 2 cache write"));
    cx.simulate_input("usage-to", "2025-10-07");
    cx.simulate_click("usage-apply");
    cx.run_until_parked();
    assert!(
        cx.has_text("Use YYYY-MM-DD dates, with End after Start. End is excluded; dates are UTC.")
    );
    cx.simulate_click("usage-week");
    cx.run_until_parked();
    assert!(
        !cx.has_text("Use YYYY-MM-DD dates, with End after Start. End is excluded; dates are UTC.")
    );
}
