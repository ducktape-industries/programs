use super::*;

const HOUR: u64 = 3_600_000;

fn spent(
    records: &[harness::UsageRecord],
    from: u64,
    to: u64,
) -> impl Iterator<Item = (&harness::UsageRecord, String, Usage)> {
    records
        .iter()
        .filter(move |record| (from / HOUR * HOUR..to).contains(&record.time))
        .filter_map(|record| match &record.kind {
            harness::UsageKind::Model { model, usage, .. } => Some((record, model.clone(), *usage)),
            _ => None,
        })
}

pub(super) fn hours(
    records: &[harness::UsageRecord],
    from: u64,
    to: u64,
) -> Vec<harness::UsageHour> {
    spent(records, from, to)
        .map(|(record, model, usage)| harness::UsageHour {
            hour: record.time / HOUR * HOUR,
            agent: record.agent,
            model,
            provider: Some("anthropic".into()),
            summed: harness::Summed { usage, calls: 1 },
        })
        .collect()
}

pub(super) fn threads(
    records: &[harness::UsageRecord],
    agent: u64,
    from: u64,
    to: u64,
) -> Vec<harness::ThreadHour> {
    spent(records, from, to)
        .filter(|(record, _, _)| record.agent == agent)
        .map(|(record, _, usage)| harness::ThreadHour {
            hour: record.time / HOUR * HOUR,
            conversation: record.conversation,
            summed: harness::Summed { usage, calls: 1 },
        })
        .collect()
}

#[test]
fn stats_charts_token_use_by_agent_by_model_and_one_agents_conversations() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agents-stats");
    cx.run_until_parked();
    for text in [
        "Token use",
        "Tokens per hour",
        "117 in 24 hours",
        "117 · 100%",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_click("tokens-by-model");
    cx.run_until_parked();
    assert!(
        cx.has_text("anthropic · reported-model"),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("tokens-by-agent");
    cx.run_until_parked();
    cx.simulate_click("tokens-12");
    cx.run_until_parked();
    for text in ["Conversation 7", "All agents"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_click("tokens-week");
    cx.run_until_parked();
    assert!(cx.has_text("117 in 7 days"), "{:?}", cx.texts());
    cx.simulate_click("tokens-all");
    cx.run_until_parked();
    assert!(!cx.has_text("Conversation 7"), "{:?}", cx.texts());
}
