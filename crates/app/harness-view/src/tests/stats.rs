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
    let failed = Written::FinalError {
        agent: SCOUT,
        thread: 7,
    };
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    changes.send(Some(Change {
        height: 9011,
        keys: vec![failed.key()],
    }));
    cx.run_until_parked();
    assert!(cx.find("stats-failing-7").is_some());
}
