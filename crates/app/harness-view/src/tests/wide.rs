//! Desktop home and details on either side of the docking boundary.
use super::*;

const WIDE: (f32, f32) = (2400., 900.);
const NARROW: (f32, f32) = (800., 900.);
const TWELVE_HUNDRED: (f32, f32) = (1200., 900.);

fn sized((width, height): (f32, f32)) -> TestAppContext {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    cx
}

fn home(cx: &TestAppContext) {
    for text in ["Scout", "Atlas", "Failing now · 0", "Token use"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(cx.find("agents-stats").is_none());
    assert!(cx.find("agents-list-pane").is_some());
    assert!(cx.find("agent-head").is_none());
    assert!(!cx.has_text("Model budget"));
}

#[test]
fn the_chosen_agent_replaces_stats_and_pressing_it_again_returns_home() {
    let mut cx = sized(WIDE);
    home(&cx);
    assert!(cx.find("agents-side").is_some());
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.has_text("Metrics"));
    assert!(cx.has_text("Atlas"));
    assert!(cx.find("stats").is_none());
    assert!(cx.find("agents-stats").is_none());
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    home(&cx);
}

#[test]
fn a_narrow_window_stacks_stats_and_agents_then_opens_one_detail() {
    let mut cx = sized(NARROW);
    home(&cx);
    let column = div().flex_col().style().flex_direction;
    assert_eq!(cx.style("agents-panes").flex_direction, column);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.has_text("‹ Agents"));
    assert!(cx.find("agents-mine").is_none());
    cx.simulate_click("agent-back");
    cx.run_until_parked();
    home(&cx);
    cx.simulate_resize(TWELVE_HUNDRED.0, TWELVE_HUNDRED.1);
    cx.run_until_parked();
    home(&cx);
    assert_ne!(cx.style("agents-panes").flex_direction, column);
}

#[test]
fn restored_home_and_linked_details_keep_their_destinations() {
    let mut cx = sized(TWELVE_HUNDRED);
    let saved = cx.snapshot().unwrap();
    cx.restore::<Agents>(&saved).unwrap();
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    home(&cx);
    let shown = cx.host().requests::<HostShowing>();
    assert_eq!(shown.last().map(String::as_str), Some(""));
    cx.host()
        .stream::<HostRoute>()
        .send(format!("{SCOUT}/metrics/7d"));
    cx.run_until_parked();
    assert!(cx.has_text("Metrics"));
    assert!(cx.find("agents-side").is_some());
    assert!(cx.has_text("Atlas"));
    cx.simulate_click("agent-back");
    cx.run_until_parked();
    home(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    let detail = cx.snapshot().unwrap();
    cx.restore::<Agents>(&detail).unwrap();
    cx.run_until_parked();
    assert!(cx.find("agent-head").is_some());
    assert!(cx.find("stats").is_none());
    cx.host().stream::<HostRoute>().send("stats".to_owned());
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    home(&cx);
    let shown = cx.host().requests::<HostShowing>();
    assert_eq!(shown.last().map(String::as_str), Some("stats"));
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("Stats")
    );
}

#[test]
fn a_dragged_window_builds_nothing_until_its_panes_stack() {
    let mut cx = sized(TWELVE_HUNDRED);
    let renders = cx.renders();
    for width in 900..1200 {
        cx.simulate_resize(width as f32, 900.);
    }
    assert_eq!(cx.renders(), renders, "the list stays beside the stats");
    cx.simulate_resize(NARROW.0, NARROW.1);
    assert_eq!(cx.renders(), renders + 1, "the list goes under them");
}
