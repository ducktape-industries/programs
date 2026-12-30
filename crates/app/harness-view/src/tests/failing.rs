//! A conversation whose inputs end in final errors says it is failing, on its row and on the page of
//! what it uses, in a window and on a phone, from harness's `FinalErrors`; a closed one never does, and
//! an answered turn takes it off. Its agent reads Stuck while one does; held input alone never says so.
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

pub(super) fn at_rest(failing: Vec<harness::FinalError>) -> Net {
    let mut net = Net {
        failing,
        ..Net::default()
    };
    net.threads[0].asking = Asking::Idle;
    net
}

#[test]
fn a_conversation_in_final_errors_says_so_on_its_row_and_on_the_page_of_what_it_uses() {
    let net = at_rest(vec![failing(7, 2), failing(3, 1)]);
    let (mut cx, shared) = seated(net, EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    assert_eq!(written(&cx, "thread-7-state"), ["Failing"]);
    presses(&mut cx, &["agent-sessions-closed"]);
    assert_eq!(
        written(&cx, "thread-3-state"),
        ["Closed"],
        "a closed conversation says that alone"
    );
    opens_the_conversation_again(&mut cx);
    opens_its_usage(&mut cx);
    let badge = cx.interactivity("thread-failing");
    assert_eq!(badge.role, Some(view::Role::Image));
    assert_eq!(badge.aria.label.as_deref(), Some("Failing"));
    let why = badge.aria.description.as_deref().unwrap_or_default();
    assert!(why.contains("prompt is too long"), "{why}");

    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.find("thread-failing").is_some(), "{:?}", cx.texts());
    shared.borrow_mut().failing.clear();
    changes.moved();
    cx.run_until_parked();
    assert!(cx.find("thread-failing").is_none(), "{:?}", cx.texts());
    for _ in ["its page", "its agent"] {
        cx.simulate_back();
        cx.run_until_parked();
    }
    assert_eq!(written(&cx, "thread-7-state"), ["At rest"]);
}

fn opens_the_conversation_again(cx: &mut TestAppContext) {
    presses(cx, &["agent-sessions-open", "thread-7"]);
}

#[test]
fn a_row_says_it_fails_as_a_final_error_is_written() {
    let (mut cx, shared) = seated(at_rest(Vec::new()), EDDY);
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    assert_eq!(written(&cx, "thread-7-state"), ["At rest"]);
    shared.borrow_mut().failing.push(failing(7, 1));
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert_eq!(written(&cx, "thread-7-state"), ["Failing"]);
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
