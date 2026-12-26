//! The view for a person who holds no pointer or does not see the screen: where the keys go, what a
//! row says, and what is told as it happens.
use super::conversation::{ITS_ROW, listed, under_way};
use super::*;

fn holds_the_keys(cx: &TestAppContext) -> Option<&str> {
    cx.focused()?.key()
}

fn is_met(cx: &TestAppContext, key: &str) -> bool {
    cx.interactivity(key).aria.active_descendant
}

fn named(cx: &TestAppContext, key: &str) -> String {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.expect("a name").to_owned()
}

fn described(cx: &TestAppContext, key: &str) -> String {
    let words = cx.interactivity(key).aria.description.as_deref();
    words.unwrap_or_default().to_owned()
}

fn keys(cx: &mut TestAppContext, list: &str, pressed: &[&str]) {
    for key in pressed {
        cx.simulate_key_down(list, key);
        cx.run_until_parked();
    }
}

fn enters(cx: &mut TestAppContext, button: &str) {
    cx.simulate_enter(button);
    cx.run_until_parked();
}

pub(super) fn told(cx: &TestAppContext, place: &str) -> Option<(view::Role, String)> {
    let told = cx.find(place)?.children().first()?.interactivity()?;
    let words = told.aria.label.as_deref()?;
    Some((told.role?, words.to_owned()))
}

pub(super) fn politely(words: &str) -> Option<(view::Role, String)> {
    Some((view::Role::Status, words.to_owned()))
}

fn of_width(width: f32) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    cx.simulate_resize(width, 800.);
    cx.run_until_parked();
    (cx, shared)
}

#[test]
fn a_group_of_agents_is_one_stop_and_its_rows_say_what_they_show() {
    let (mut cx, _) = of_width(1280.);
    cx.simulate_focus("agents-mine-rows");
    assert!(is_met(&cx, "agent-12"));
    let row = named(&cx, "agent-12");
    assert!(row.starts_with("Scout. "), "{row}");
    assert!(row.contains("Last moved "), "{row}");
    cx.simulate_tab(true);
    assert_eq!(holds_the_keys(&cx), Some("agents-others-rows"));
}

#[test]
fn an_agent_opened_beside_the_list_leaves_the_keys_on_it() {
    let (mut cx, _) = of_width(1280.);
    cx.simulate_focus("agents-mine-rows");
    keys(&mut cx, "agents-mine-rows", &["enter"]);
    assert!(cx.find("agent-name").is_some(), "{:?}", cx.texts());
    assert_eq!(holds_the_keys(&cx), Some("agents-mine-rows"));
}

#[test]
fn a_page_opened_from_a_list_takes_the_keys_and_gives_them_back() {
    let (mut cx, _) = of_width(1280.);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_focus("agent-conversations-rows");
    let row = named(&cx, "thread-7");
    assert!(row.starts_with("#general, 7. Working now"), "{row}");
    keys(&mut cx, "agent-conversations-rows", &["enter"]);
    assert_eq!(holds_the_keys(&cx), Some("conversation-back"));
    enters(&mut cx, "conversation-back");
    assert_eq!(holds_the_keys(&cx), Some("agent-conversations-rows"));
    assert!(is_met(&cx, "thread-7"));
}

#[test]
fn what_opens_from_a_conversation_takes_the_keys_and_gives_them_back_to_what_opened_it() {
    const STEPS: &str = "moment-line-1-steps";
    const USAGE: &str = "conversation-usage";
    let (mut cx, _) = listed(under_way(), false);
    presses(&mut cx, &[ITS_ROW, "moment-line-1-press"]);
    for (opens, back) in [(STEPS, "conversation-back"), (USAGE, "used-back")] {
        cx.simulate_focus(opens);
        enters(&mut cx, opens);
        assert_eq!(holds_the_keys(&cx), Some(back));
        enters(&mut cx, back);
        assert_eq!(holds_the_keys(&cx), Some(opens));
    }
    presses(&mut cx, &[STEPS]);
    cx.simulate_focus("record-show-all");
    enters(&mut cx, "record-show-all");
    assert_eq!(holds_the_keys(&cx), Some("record-picks"));
}

#[test]
fn a_moment_and_a_step_are_described_by_their_words_which_stand_apart_once_unfolded() {
    let (mut cx, _) = listed(under_way(), false);
    presses(&mut cx, &[ITS_ROW]);
    let opens = named(&cx, "conversation-open");
    assert_eq!(opens, "Open Send invoices");
    const MOMENT: &str = "moment-line-1-press";
    let moment = named(&cx, MOMENT);
    let words = "The runner is written; eddy tries it next";
    assert!(moment.ends_with(". 18 min, 1 step"), "{moment}");
    assert!(!moment.contains(words), "{moment}");
    let says = described(&cx, MOMENT);
    assert!(says.contains(words), "{says}");
    presses(&mut cx, &[MOMENT]);
    let press = written(&cx, MOMENT).join(" ");
    assert_eq!(press, "18 min, 1 step");

    presses(&mut cx, &["conversation-tab-record"]);
    const STEP: &str = "step-1-0-press";
    let step = named(&cx, STEP);
    assert!(step.starts_with("Ada. "), "{step}");
    let words = "Send the invoices on time";
    assert!(!step.contains(words), "{step}");
    let says = described(&cx, STEP);
    assert!(says.contains(words), "{says}");
    presses(&mut cx, &[STEP]);
    assert_eq!(described(&cx, STEP), "", "its words are under it");
    let press = written(&cx, STEP).join(" ");
    assert!(!press.contains("invoices"), "{press}");
    assert!(written(&cx, "step-1-0").join(" ").contains("invoices"));
}

#[test]
fn a_conversation_opened_from_what_an_agent_was_asked_gives_the_keys_back_to_it() {
    const WAYS: &str = "agent-ways-rows";
    let (mut cx, _) = seated_wearing(under_way(), EDDY, work::by_asks);
    presses(&mut cx, &["agent-12"]);
    cx.simulate_focus(WAYS);
    keys(&mut cx, WAYS, &["enter"]);
    assert_eq!(holds_the_keys(&cx), Some("conversation-back"));
    enters(&mut cx, "conversation-back");
    assert_eq!(holds_the_keys(&cx), Some(WAYS));
}

#[test]
fn the_keys_wait_for_the_page_the_person_comes_back_to_and_stay_where_they_went_on() {
    let came_back = |goes_on: fn(&mut TestAppContext)| {
        let (mut cx, net) = of_width(1280.);
        cx.simulate_click("agent-12");
        cx.run_until_parked();
        cx.simulate_click("agent-tab-conversations");
        cx.run_until_parked();
        cx.simulate_focus("agent-conversations-rows");
        keys(&mut cx, "agent-conversations-rows", &["enter"]);
        net.borrow_mut().holds = Some(|query| matches!(query, harness::Query::ToolKinds { .. }));
        enters(&mut cx, "conversation-back");
        assert!(cx.find("agent-conversations-rows").is_none());
        goes_on(&mut cx);
        net.borrow_mut().holds = None;
        cx.host().answer_held::<Query<harness::Harness>>();
        cx.run_until_parked();
        assert!(cx.find("agent-conversations-rows").is_some());
        holds_the_keys(&cx).map(str::to_owned)
    };
    let waited = came_back(|_| {});
    assert_eq!(waited.as_deref(), Some("agent-conversations-rows"));
    let went_on = came_back(|cx| {
        cx.simulate_focus("agents-others-rows");
        keys(cx, "agents-others-rows", &["down"]);
    });
    assert_eq!(went_on.as_deref(), Some("agents-others-rows"));
}

#[test]
fn the_agents_of_stats_are_one_stop_and_the_presses_of_one_are_walked_from_its_line() {
    const AGENTS: &str = "stats-agents-rows";
    let (mut cx, _) = of_width(1280.);
    cx.simulate_focus(AGENTS);
    assert!(is_met(&cx, "stats-agent-12"));
    let line = named(&cx, "stats-agent-12");
    assert_eq!(line, "Scout. 117 tokens. 100% of all");
    keys(&mut cx, AGENTS, &["right"]);
    assert!(is_met(&cx, "stats-figures"));
    let figures = named(&cx, "stats-figures");
    assert!(figures.contains("1 request."), "{figures}");
    keys(&mut cx, AGENTS, &["enter"]);
    assert!(cx.find("agent-tab-metrics").is_some(), "{:?}", cx.texts());
    assert_eq!(holds_the_keys(&cx), Some("agent-back"));
    enters(&mut cx, "agent-back");
    assert_eq!(holds_the_keys(&cx), Some(AGENTS));
    assert!(is_met(&cx, "stats-figures"));
    keys(&mut cx, AGENTS, &["left", "enter"]);
    assert!(cx.find("stats-figures").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_press_asked_for_again_says_what_it_does_and_keeps_the_keys() {
    let (mut cx, _) = of_width(1280.);
    cx.host()
        .handle::<Submit<harness::Harness>>(|_| Ok(applied(Vec::new())));
    identity_takes(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert_eq!(told(&cx, "agents-told"), None);
    from_menu(&mut cx, "remove");
    assert_eq!(holds_the_keys(&cx), Some("agent-remove-cancel"));
    let asked = "Take Scout back from harness? Its script is cleared, so harness stops answering for it. Its conversations and its configuration file stay.";
    assert_eq!(told(&cx, "agents-told"), politely(asked));
    cx.simulate_click("agent-remove-cancel");
    cx.run_until_parked();
    assert_eq!(holds_the_keys(&cx), Some("agent-more"));
    assert_eq!(told(&cx, "agents-told"), None);
    from_menu(&mut cx, "remove");
    cx.simulate_click("agent-remove-confirm");
    cx.run_until_parked();
    let done = politely("Taking Scout back: done");
    assert_eq!(told(&cx, "agents-told"), done);
}

#[test]
fn a_refused_write_is_told_at_once() {
    let (mut cx, _) = of_width(1280.);
    cx.host()
        .refuse::<Submit<Identity>>(program::code::UNAUTHORIZED, "account 7 may not");
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-rename");
    cx.run_until_parked();
    assert_eq!(holds_the_keys(&cx), Some("agent-rename-name"));
    cx.simulate_input("agent-rename-name", "");
    cx.simulate_click("agent-rename-save");
    cx.run_until_parked();
    let unnamed = cx.interactivity("agent-rename-problem");
    assert_eq!(unnamed.role, Some(view::Role::Alert));
    assert!(cx.has_text("Name the agent."), "{:?}", cx.texts());
    cx.simulate_input("agent-rename-name", "Scout II");
    cx.simulate_click("agent-rename-save");
    cx.run_until_parked();
    let (role, why) = told(&cx, "agents-told").expect("the refusal is told");
    assert_eq!(role, view::Role::Alert);
    assert!(cx.has_text(&why), "{why}: {:?}", cx.texts());
}

#[test]
fn an_answer_that_lands_on_the_open_conversation_is_told() {
    let (mut cx, shared) = of_width(1280.);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("thread-7");
    cx.run_until_parked();
    const TOLD: &str = "conversation-told-thread-7";
    assert_eq!(told(&cx, TOLD), None);
    {
        let mut net = shared.borrow_mut();
        let said = vec![Said::Text("The timeout went down to 0.8 seconds.".into())];
        let body = Body::Turn {
            model: SONNET.into(),
            config: SNAPSHOT,
            said,
            stop: Stop::EndTurn,
            usage: Usage::default(),
        };
        net.frames.push((7, frame(4, body)));
        net.threads[0].frames = 4;
        net.threads[0].asking = Asking::Idle;
    }
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    let answer = "Scout answered. The timeout went down to 0.8 seconds";
    let said = told(&cx, TOLD).map(|(_, words)| words);
    assert!(said.is_some_and(|said| said.starts_with(answer)));
}

#[test]
fn a_charts_columns_are_walked_and_each_says_its_figures() {
    let (mut cx, _) = of_width(1280.);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-metrics");
    cx.run_until_parked();
    const CHART: &str = "usage-tokens-rows";
    cx.simulate_focus(CHART);
    keys(&mut cx, CHART, &["home", "right"]);
    let columns = cx.find(CHART).expect("the chart").children();
    let columns = columns.iter().filter_map(view::wire::Node::interactivity);
    let columns: Vec<_> = columns.map(|column| column.aria.clone()).collect();
    let met = columns.iter().position(|column| column.active_descendant);
    assert_eq!(met, Some(1), "the second column");
    let named =
        |column: &view::wire::Aria| column.label.as_ref().is_some_and(|name| !name.is_empty());
    assert!(columns.iter().all(named), "each says its figures");
}

#[test]
fn on_a_phone_a_steps_words_open_whole_by_a_press_that_no_finger_made() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let row = named(&cx, "agent-12");
    assert!(row.starts_with("Scout. "), "{row}");
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("thread-7");
    cx.run_until_parked();
    cx.simulate_focus("step-1-0-press");
    enters(&mut cx, "step-1-0-press");
    assert!(cx.find("step-1-0-meta").is_some(), "{:?}", cx.texts());
}
