//! Who is at work is harness's to say, and what each does its turn's: an agent whose row asks no model
//! while a call it made still runs, or while a voice is written down for it, is at work wherever it is
//! drawn, and is said to run a tool only where one runs.
use super::conversation::tells;
use super::work::by_work;
use super::*;

fn at_rest() -> Net {
    let mut net = Net::default();
    net.threads[0].asking = Asking::Idle;
    net
}

fn its_turn_is_over_and_a_command_runs() -> Net {
    Net {
        turns: vec![harness::TurnNow {
            conversation: 7,
            tools: 0,
            latest: "running a command".into(),
            kind: Some(harness::ToolKind::Runs),
            icon: Default::default(),
            is_on_its_way: Default::default(),
            computer: Default::default(),
        }],
        ..at_rest()
    }
}

fn a_voice_is_written_down_for_it() -> Net {
    Net {
        between_asks: vec![7],
        ..at_rest()
    }
}

fn shown(net: Net, phone: bool, dress: fn(&mut Agents)) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated_wearing(net, EDDY, dress);
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
    }
    (cx, shared)
}

fn a_block(cx: &mut TestAppContext) {
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
}

fn the_command_ends(cx: &mut TestAppContext, shared: &Shared) {
    shared.borrow_mut().turns.clear();
    a_block(cx);
}

fn says(cx: &TestAppContext, key: &str, texts: &[&str]) {
    let drawn = written(cx, key);
    for text in texts {
        let is_said = drawn.iter().any(|said| said == text);
        assert!(is_said, "{text:?} in {key}: {drawn:?}");
    }
}

#[test]
fn the_list_says_an_agent_works_until_its_command_ends() {
    for phone in [true, false] {
        let (mut cx, shared) = shown(its_turn_is_over_and_a_command_runs(), phone, |_| {});
        says(
            &cx,
            "agent-12",
            &["Working", "in #general · running a command"],
        );
        the_command_ends(&mut cx, &shared);
        says(&cx, "agent-12", &["Idle", "last in #general"]);
    }
}

#[test]
fn its_conversations_say_which_of_them_works_until_its_command_ends() {
    for phone in [true, false] {
        let (mut cx, shared) = shown(its_turn_is_over_and_a_command_runs(), phone, |_| {});
        presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
        says(&cx, "thread-7", &["Working now", "running a command"]);
        the_command_ends(&mut cx, &shared);
        says(&cx, "thread-7", &["At rest"]);
    }
}

#[test]
fn what_a_conversation_uses_says_it_works_until_its_command_ends() {
    let (mut cx, shared) = shown(its_turn_is_over_and_a_command_runs(), false, |_| {});
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    says(&cx, "thread-strip", &["Working", "Running a command"]);
    the_command_ends(&mut cx, &shared);
    says(&cx, "thread-strip", &["Idle"]);
}

#[test]
fn the_days_work_is_at_work_until_its_command_ends() {
    let (mut cx, shared) = shown(its_turn_is_over_and_a_command_runs(), false, by_work);
    presses(&mut cx, &["agent-12"]);
    says(&cx, "work-~7", &["Working now", "running a command"]);
    the_command_ends(&mut cx, &shared);
    assert!(!cx.has_text("Working now"), "{:?}", cx.texts());
}

#[test]
fn one_that_works_and_runs_no_tool_is_said_to_think_wherever_it_is_drawn() {
    let (mut cx, _) = shown(a_voice_is_written_down_for_it(), false, |_| {});
    says(&cx, "agent-12", &["Working", "in #general · thinking"]);
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    says(&cx, "thread-7", &["Working now", "thinking"]);

    let (mut cx, _) = shown(a_voice_is_written_down_for_it(), false, |_| {});
    opens_the_conversation(&mut cx);
    presses(&mut cx, &["conversation-tab-progress"]);
    tells(&cx, "conversation-progress", &["Working now", "thinking"]);
    opens_its_usage(&mut cx);
    says(&cx, "thread-strip", &["Working", "Thinking"]);
}

#[test]
fn a_turn_whose_row_is_heard_before_who_is_at_work_is_still_said_to_work() {
    let (mut cx, shared) = shown(at_rest(), false, |_| {});
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    says(&cx, "thread-7", &["At rest"]);
    shared.borrow_mut().threads[0].asking = Asking::Asked { upto: 4 };
    shared.borrow_mut().holds = Some(|query| matches!(query, harness::Query::AtWork { .. }));
    a_block(&mut cx);
    shared.borrow_mut().holds = None;
    a_block(&mut cx);
    says(&cx, "thread-7", &["Working now"]);
}

#[test]
fn who_is_at_work_is_asked_once_and_the_turns_of_those_whose_rows_ask_no_model() {
    let (mut cx, _) = shown(its_turn_is_over_and_a_command_runs(), false, |_| {});
    let asked = |cx: &TestAppContext| cx.host().requests::<Query<harness::Harness>>();
    let turns = |one: &harness::Query| match one {
        harness::Query::TurnsNow { conversations } => Some(conversations.clone()),
        _ => None,
    };
    let turns: Vec<Vec<u64>> = asked(&cx).iter().filter_map(turns).collect();
    assert_eq!(turns, [[7]]);
    opens_the_conversation(&mut cx);
    let asked = asked(&cx);
    let of_all = |one: &&harness::Query| matches!(one, harness::Query::AtWork { .. });
    assert_eq!(asked.iter().filter(of_all).count(), 1, "{asked:?}");
}
