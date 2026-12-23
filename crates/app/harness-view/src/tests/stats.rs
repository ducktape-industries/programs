//! The Stats tab beside the agents: every agent's usage summed into figures and a row each that
//! opens the agent's dashboard on the tab's range, and the conversations failing now.
use super::*;

fn failing(thread: u64) -> harness::FinalError {
    harness::FinalError {
        thread,
        text: "overloaded_error: Overloaded".into(),
        frame: 4,
        height: 9010,
        time: 0,
        since: 9001,
        count: 4,
    }
}

#[test]
fn the_stats_tab_sums_every_agent_and_lists_the_conversations_failing_now() {
    let net = Net {
        failing: vec![failing(7)],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    for text in [
        "Stats",
        "Tokens",
        "in 24 hours",
        "4.7%",
        "117 tokens a turn",
        "1 failing now",
        "summaries written",
        "Token use",
        "Cache hit rate per hour",
        "By agent",
        "117 · 100%",
        "Failing now · 1",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(cx.find("stats-failing-7").is_some(), "{:?}", cx.texts());
    cx.simulate_click("tokens-week");
    cx.run_until_parked();
    assert!(cx.has_text("in 7 days"), "{:?}", cx.texts());
    cx.simulate_click(&format!("tokens-{SCOUT}"));
    cx.run_until_parked();
    assert!(
        cx.has_text("Cache hit rate per hour · Scout"),
        "the rate follows the agent Token use shows: {:?}",
        cx.texts()
    );
    cx.simulate_click("tokens-all");
    cx.run_until_parked();
    assert!(cx.has_text("Cache hit rate per hour"), "{:?}", cx.texts());
    cx.simulate_click(&format!("stats-agent-{SCOUT}"));
    cx.run_until_parked();
    assert!(
        cx.find("agent-tab-metrics").is_some(),
        "a row opens its agent's dashboard: {:?}",
        cx.texts()
    );
    cx.simulate_click("agent-back");
    cx.run_until_parked();
    assert!(cx.has_text("in 7 days"));
    assert!(cx.has_text("My agents"));
}

#[test]
fn the_phone_root_has_agents_and_stats_tabs_and_no_model_budget() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(!cx.has_text("Model budget"), "{:?}", cx.texts());
    assert!(cx.has_text("My agents"));
    assert!(cx.find("stats").is_none());
    cx.simulate_click("agents-tab-stats");
    cx.run_until_parked();
    for text in ["117 tokens a turn", "Failing now · 0"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_click("agents-tab-agents");
    cx.run_until_parked();
    assert!(cx.has_text("My agents"), "{:?}", cx.texts());
}

#[test]
fn the_desktop_home_follows_failures_without_opening_a_tab() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    assert!(cx.has_text("Failing now · 0"));
    shared.borrow_mut().failing.push(failing(7));
    let changes = cx.host().stand::<harness::Harness>();
    changes.moved();
    cx.run_until_parked();
    assert!(cx.find("stats-failing-7").is_some());
}

fn spent(agent: u64, input: u64) -> harness::UsageRecord {
    let mut record = interval_usage::sample();
    record.agent = agent;
    if let harness::UsageKind::Model { usage, .. } = &mut record.kind {
        usage.input = input;
    }
    record
}

fn keys(node: &view::wire::Node) -> Vec<&str> {
    let within = node.children().iter().flat_map(keys);
    node.key().into_iter().chain(within).collect()
}

fn rows(cx: &TestAppContext) -> Vec<u64> {
    let agent = |key: &str| key.strip_prefix("stats-agent-")?.parse().ok();
    keys(cx.root()).into_iter().filter_map(agent).collect()
}

#[test]
fn a_press_on_a_column_orders_the_rows_and_a_second_turns_them() {
    let net = Net {
        usage: vec![spent(SCOUT, 100), spent(ATLAS, 900)],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    assert_eq!(rows(&cx), [ATLAS, SCOUT], "the most tokens first");
    cx.simulate_click("stats-by-tokens");
    assert_eq!(rows(&cx), [SCOUT, ATLAS]);
    cx.simulate_click("stats-by-agent");
    assert_eq!(rows(&cx), [ATLAS, SCOUT], "by name");
    cx.simulate_click("stats-by-agent");
    assert_eq!(rows(&cx), [SCOUT, ATLAS]);
    let slides = cx.interactivity(&format!("stats-agent-{SCOUT}"));
    assert!(
        slides
            .motion
            .as_ref()
            .is_some_and(|slides| slides.layout.is_some())
    );
}

#[test]
fn a_number_is_brushed_when_it_moves_and_not_when_another_range_is_asked() {
    let mut three_days_ago = spent(SCOUT, 70_000);
    three_days_ago.time -= 3 * 24 * 3_600_000;
    let net = Net {
        usage: vec![three_days_ago, spent(SCOUT, 100)],
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    let brushed = |cx: &TestAppContext| {
        let arrows = keys(cx.root()).into_iter().filter(|key| *key == "went");
        arrows.count()
    };
    assert_eq!(brushed(&cx), 0, "first shown");
    shared.borrow_mut().usage.push(spent(SCOUT, 5_000));
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    let moved = brushed(&cx);
    assert!(moved > 0, "{:?}", cx.texts());
    cx.simulate_click("tokens-week");
    cx.run_until_parked();
    assert_eq!(
        brushed(&cx),
        0,
        "a week's numbers did not move, they are others"
    );
}
