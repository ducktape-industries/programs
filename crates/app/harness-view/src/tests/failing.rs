//! A conversation whose inputs end in final errors wears a quiet Failing badge, on its row and in
//! its header, on desktop and phone, from harness's `FinalErrors`; a closed one never does, and an
//! answered turn takes it off. Its agent reads Stuck while one does; held input alone never says so.
use super::*;

pub(super) fn failing(thread: u64, count: u64) -> harness::FinalError {
    harness::FinalError {
        thread,
        text: "invalid_request_error: prompt is too long".into(),
        frame: 4,
        height: 9010,
        time: 0,
        since: 9001,
        count,
    }
}

#[test]
fn a_conversation_in_final_errors_wears_a_failing_badge_on_its_row_and_its_header() {
    let net = Net {
        failing: vec![failing(7, 2), failing(3, 1)],
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    let badge = cx.interactivity("thread-7-failing");
    assert_eq!(badge.role, Some(view::Role::Image));
    assert!(
        cx.find("thread-3-failing").is_none(),
        "a closed conversation wears Closed alone"
    );
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("thread-7");
    cx.run_until_parked();
    assert!(cx.find("thread-failing").is_some(), "{:?}", cx.texts());

    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.find("thread-failing").is_some(), "{:?}", cx.texts());
    shared.borrow_mut().failing.clear();
    changes.moved();
    cx.run_until_parked();
    assert!(cx.find("thread-failing").is_none(), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("thread-7-failing").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_failing_badge_comes_on_when_a_final_error_is_written() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(cx.find("thread-7-failing").is_none(), "{:?}", cx.texts());
    shared.borrow_mut().failing.push(failing(7, 1));
    changes.moved();
    cx.run_until_parked();
    assert!(cx.find("thread-7-failing").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_agent_is_stuck_only_while_harness_lists_one_of_its_conversations_in_final_errors() {
    let net = Net {
        failing: vec![failing(7, 2)],
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    assert!(cx.has_text("Stuck"), "{:?}", cx.texts());
    shared.borrow_mut().failing.clear();
    changes.moved();
    cx.run_until_parked();
    assert!(!cx.has_text("Stuck"), "{:?}", cx.texts());
    assert!(cx.has_text("Working"), "{:?}", cx.texts());
}

#[test]
fn a_stuck_agents_row_says_where_and_why() {
    for (place, called) in [
        ("chat/general", "#general"),
        ("ducktape-industries/task task 1952", "task 1952"),
    ] {
        let mut net = Net {
            failing: vec![failing(7, 2)],
            ..Net::default()
        };
        net.threads[0].place = place.to_owned();
        let cx = places::placed(net, true);
        let row = format!("stuck in {called} · invalid_request_error: prompt is too long");
        assert!(cx.has_text(&row), "{row}: {:?}", cx.texts());
    }
}
