//! What a conversation waits on a model for, on the page of what it uses: which model, when it last
//! moved, and whether an account has taken it, in a window and on a phone.
use super::*;

fn waiting(time: u64) -> String {
    format!(
        "Waiting on claude-sonnet-5-5 · last activity: {}",
        view::design::date(time)
    )
}

fn opened(net: Net) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    (cx, shared)
}

fn on_a_phone(net: Net) -> TestAppContext {
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    cx
}

#[test]
fn a_turn_says_which_model_it_waits_on_and_when_it_last_moved() {
    let (mut cx, shared) = opened(Net::default());
    assert!(cx.has_text(&waiting(LAST_TIME)), "{:?}", cx.texts());
    let later = LAST_TIME + 60_000;
    shared.borrow_mut().threads[0].last_time = later;
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert!(cx.has_text(&waiting(later)), "{:?}", cx.texts());
}

#[test]
fn an_ask_no_account_has_taken_says_so() {
    let net = Net {
        serving: Vec::new(),
        unanswered: vec![7],
        ..Net::default()
    };
    let (cx, _) = opened(net);
    assert!(cx.has_text(&waiting(LAST_TIME)), "{:?}", cx.texts());
    let why = "No computer holds a ready Anthropic account. The model is not asked, and the agent stays silent in chat.";
    assert!(cx.has_text(why), "{:?}", cx.texts());
}

#[test]
fn a_network_without_model_shows_the_conversation() {
    let net = Net {
        runs_no_model: true,
        ..Net::default()
    };
    let (cx, _) = opened(net);
    assert!(cx.has_text(&waiting(LAST_TIME)), "{:?}", cx.texts());
}

#[test]
fn a_later_relay_state_does_not_rewrite_a_recorded_frame() {
    let mut net = Net::default();
    net.calls[0].state = CallState::Relaying;
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    let row = written(&cx, "step-2-1").concat().to_lowercase();
    assert!(row.contains("forge log"), "{row}");
    assert!(!row.contains("relay"), "{row}");
}

#[test]
fn a_phone_says_what_the_turn_waits_on() {
    let cx = on_a_phone(Net::default());
    assert!(cx.has_text(&waiting(LAST_TIME)), "{:?}", cx.texts());
}

#[test]
fn an_idle_conversation_waits_on_no_model() {
    let mut net = Net::default();
    net.threads[0].asking = Asking::Idle;
    let (cx, _) = opened(net);
    assert!(!cx.has_text(&waiting(LAST_TIME)), "{:?}", cx.texts());
    assert!(cx.find("thread-wait").is_none());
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
