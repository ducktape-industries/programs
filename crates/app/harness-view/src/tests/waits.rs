//! What a conversation and its calls wait on at model: the call, its node or the queue, its block on the
//! strip and in a relaying call's box, desktop and phone, and a turn no call is open for.
//! A result shows its first line until a press shows it whole.
use super::*;

const WAITING: &str = "Waiting on model call 41 since block 9,001 at node abababab";
const LOST: &str = "No model call is open for it · it last moved at block 9,003";

fn opened(net: Net) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("thread-7");
    cx.run_until_parked();
    (cx, shared)
}

#[test]
fn a_turn_says_which_model_call_it_waits_on() {
    let (cx, _) = opened(Net::default());
    assert!(cx.has_text(WAITING), "{:?}", cx.texts());
    assert!(!cx.has_text(LOST), "{:?}", cx.texts());
}

#[test]
fn a_call_no_node_took_yet_says_it_waits_in_the_queue() {
    let call = turn_request(41, 7, 9001);
    let net = Net {
        pending: Vec::new(),
        queued: vec![model::Queued {
            id: call.id,
            requester: call.requester,
            ask: call.ask,
            delivery: call.delivery,
            made: call.assigned,
        }],
        ..Net::default()
    };
    let (cx, _) = opened(net);
    let words = "Waiting on model call 41 since block 9,001 in the queue, taken by no node yet";
    assert!(cx.has_text(words), "{:?}", cx.texts());
    assert!(!cx.has_text(LOST), "{:?}", cx.texts());
}

#[test]
fn another_threads_call_is_not_this_ones_wait() {
    let summary = |thread| harness::deliveries(thread)[1].clone();
    let net = Net {
        pending: vec![turn_request(41, 9, 9001), requested(42, summary(9), 9001)],
        ..Net::default()
    };
    let (cx, _) = opened(net);
    assert!(cx.has_text(LOST), "{:?}", cx.texts());
    let net = Net {
        pending: vec![requested(41, summary(7), 9001)],
        ..Net::default()
    };
    let (cx, _) = opened(net);
    assert!(cx.has_text(WAITING), "{:?}", cx.texts());
}

#[test]
fn only_the_conversations_own_calls_are_asked_for() {
    let (cx, _) = opened(Net::default());
    let asked = cx.host().requests::<Query<model::Model>>();
    let lists = |query: &&model::Query| {
        matches!(
            query,
            model::Query::Calls { .. } | model::Query::Queued { .. }
        )
    };
    assert_eq!(asked.iter().filter(lists).count(), 0, "{asked:?}");
}

#[test]
fn a_network_without_model_shows_the_conversation() {
    let net = Net {
        runs_no_model: true,
        ..Net::default()
    };
    let (cx, _) = opened(net);
    assert!(cx.has_text(LOST), "{:?}", cx.texts());
}

#[test]
fn a_turn_no_request_is_open_for_says_so_and_a_write_to_its_row_reads_the_waits_again() {
    let (mut cx, shared) = opened(Net::default());
    let changes = cx.host().stand::<harness::Harness>();
    shared.borrow_mut().pending.clear();
    cx.host().stand::<model::Model>().moved();
    cx.run_until_parked();
    assert!(cx.has_text(WAITING), "{:?}", cx.texts());
    shared.borrow_mut().threads[0].last_time += 1;
    changes.moved();
    cx.run_until_parked();
    assert!(cx.has_text(LOST), "{:?}", cx.texts());
    assert!(!cx.has_text(WAITING), "{:?}", cx.texts());
}

#[test]
fn a_call_asked_under_harnesss_old_or_new_id_is_its_wait_across_the_rename() {
    const RENAMED: &str = "ducktape-industries/harness";
    for requester in [harness::PROGRAM, RENAMED] {
        let mut net = Net {
            harness_runs_as: RENAMED,
            ..Net::default()
        };
        net.pending[0].requester = requester.into();
        let (cx, _) = opened(net);
        assert!(cx.has_text(WAITING), "{requester}: {:?}", cx.texts());
    }
    let mut net = Net {
        harness_runs_as: RENAMED,
        ..Net::default()
    };
    net.pending[0].requester = "ducktape-industries/other".into();
    let (cx, _) = opened(net);
    assert!(cx.has_text(LOST), "{:?}", cx.texts());
}

#[test]
fn learning_the_window_says_its_request() {
    let mut net = Net::default();
    net.threads[0].asking = Asking::Learning;
    net.pending = vec![requested(43, harness::metadata_as(7), 9004)];
    let (cx, _) = opened(net);
    let words = "Waiting on model call 43 since block 9,004 at node abababab";
    assert!(cx.has_text(words), "{:?}", cx.texts());
}

#[test]
fn a_later_relay_state_does_not_rewrite_a_recorded_frame() {
    let mut net = Net::default();
    net.calls[0].state = CallState::Relaying;
    let (cx, _) = opened(net);
    assert!(cx.has_text("Tool call · forge_log · toolu_01"));
    assert!(cx.find("call-toolu_01").is_none());
}

#[test]
fn a_phone_says_what_the_turn_waits_on_and_when_nothing_is_open() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    for key in [
        "agent-12",
        "agent-tab-conversations",
        "thread-7",
        "thread-details",
    ] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(cx.has_text(WAITING), "{:?}", cx.texts());

    let net = Net {
        pending: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(cx.has_text(LOST), "{:?}", cx.texts());
    assert!(cx.find("thread-wait").is_some());
}

#[test]
fn an_idle_conversation_reads_no_waits_and_says_none() {
    let mut net = Net::default();
    net.threads[0].asking = Asking::Idle;
    let (cx, _) = opened(net);
    assert!(!cx.has_text(WAITING), "{:?}", cx.texts());
    assert!(!cx.has_text(LOST), "{:?}", cx.texts());
    assert!(cx.find("thread-wait").is_none());
}

#[test]
fn a_result_opens_separately_and_closes_without_changing_its_preview() {
    let mut net = Net::default();
    let (_, result) = net
        .frames
        .iter_mut()
        .find(|(thread, frame)| *thread == 7 && frame.seq == 3)
        .unwrap();
    result.body = Body::Result {
        call: "toolu_01".into(),
        tool: "forge_log".into(),
        text: "c41a90e2 payments: timeout 3s -> 0.8s\n9b20d1aa payments: retry once".into(),
        failed: false,
    };
    let (mut cx, _) = opened(net);
    let first = "c41a90e2 payments: timeout 3s -> 0.8s";
    assert!(cx.has_text(first), "{:?}", cx.texts());
    assert!(!cx.has_text("Show less"), "{:?}", cx.texts());
    cx.simulate_focus("payload-result-3");
    cx.simulate_click("payload-result-3");
    cx.run_until_parked();
    let whole = "c41a90e2 payments: timeout 3s -> 0.8s\n9b20d1aa payments: retry once";
    assert!(cx.has_text(whole), "{:?}", cx.texts());
    cx.simulate_click("payload-close");
    cx.run_until_parked();
    assert!(cx.has_text(first), "{:?}", cx.texts());
    assert!(!cx.has_text(whole), "{:?}", cx.texts());
}

#[test]
fn a_long_prompt_sentence_is_kept_whole_for_its_row_to_clip() {
    let mut net = Net::default();
    let long = "You are Scout, who reads every deploy log of the payments service before it answers anyone.";
    let Configured::Provided { config, .. } = &mut net.setups[0].configured else {
        panic!()
    };
    config.system = long.into();
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    let words = format!("1 line · “{long}”");
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(cx.has_text(&words), "{:?}", cx.texts());
}
