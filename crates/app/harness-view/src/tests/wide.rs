//! A wide window: the agents listed on the left and the chosen agent or the stats beside them;
//! the list alone fills the window, and a narrower one keeps its one column.
use super::*;

const WIDE: (f32, f32) = (2400., 900.);
const NARROW: (f32, f32) = (800., 900.);
const USAGE: &str = "Metrics";
const TWELVE_HUNDRED: (f32, f32) = (1200., 900.);

fn sized((width, height): (f32, f32)) -> TestAppContext {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    cx
}

#[test]
fn a_wide_window_lists_the_agents_and_draws_no_model_budget() {
    let cx = sized(WIDE);
    for text in ["Scout", "Atlas"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("Model budget"), "{:?}", cx.texts());
    assert!(!cx.has_text(USAGE), "{:?}", cx.texts());
}

#[test]
fn a_chosen_agent_opens_beside_the_list_and_pressed_again_closes() {
    let mut cx = sized(WIDE);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.has_text(USAGE), "{:?}", cx.texts());
    assert!(cx.has_text("Atlas"), "the list stays: {:?}", cx.texts());
    assert!(
        !cx.has_text("‹ Agents"),
        "no back beside the list: {:?}",
        cx.texts()
    );
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(!cx.has_text(USAGE), "{:?}", cx.texts());
    assert!(cx.has_text("Atlas"), "{:?}", cx.texts());
}

#[test]
fn the_stats_open_beside_the_list() {
    let mut cx = sized(WIDE);
    cx.simulate_click("agents-stats");
    cx.run_until_parked();
    assert!(cx.has_text("Failing now · 0"), "{:?}", cx.texts());
    assert!(cx.has_text("Atlas"), "the list stays: {:?}", cx.texts());
}

#[test]
fn a_narrower_window_keeps_one_column() {
    let mut cx = sized(NARROW);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.has_text("‹ Agents"), "{:?}", cx.texts());
}

#[test]
fn a_twelve_hundred_point_window_docks_the_agent_beside_the_list() {
    let mut cx = sized(TWELVE_HUNDRED);
    for text in ["Scout", "Atlas"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.has_text(USAGE), "{:?}", cx.texts());
    assert!(cx.has_text("Atlas"), "the list stays: {:?}", cx.texts());
    assert!(!cx.has_text("‹ Agents"), "{:?}", cx.texts());
}
