//! A gather waits for the ends of the streams its calls open and answers once with all of them. What
//! else comes meanwhile is asked at once, as beside a stream that no gather waits for.
use super::network::{pods_get, served};
use super::service_tools::{asked, event, local, told};
use super::started::{MODES, configured, sent};
use super::*;
use crate::config::ToolContinuation;

const GREEN: &str = "event: ended\ndata: {\"exit_code\": 0, \"stdout\": \"all green\"}";
const RED: &str = "event: ended\ndata: {\"exit_code\": 101, \"stdout\": \"two red\"}";
const REFUSED: &str = "event: refused\ndata: \"no such folder\"";
const NOTE: &str = "event: note\ndata: {\"line\": \"placed\"}";

fn bash(command: &str) -> Value {
    json!({ "tool": "bash", "input": { "command": command } })
}

fn gathers(world: &World, calls: Value) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "lint it and test it", Some(WINDOW));
    chain.at(3, 0);
    let gather = tool_use("g", "gather", json!({ "calls": calls }));
    model_says(chain, json!([gather]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    thread
}

fn run(chain: &MockChain, calls: &[&str]) {
    for call in calls {
        let_call_run(chain, call);
    }
    pass(chain, 2);
}

fn pass(chain: &MockChain, blocks: u64) {
    for _ in 0..blocks {
        let height = chain.env(harness()).height;
        chain.at(height + 1, 0);
    }
}

fn both_run(world: &World) -> u64 {
    let thread = gathers(world, json!([bash("lint"), bash("test")]));
    run(&world.chain, &["g-gather-0", "g-gather-1"]);
    thread
}

fn says(chain: &MockChain, command: &str, seq: u64, said: &str) {
    let mut streams = asked(chain).into_iter();
    let stream = streams.find(|row| provider_body(chain, row)["command"] == command);
    event(chain, &stream.expect("its stream is open"), seq, said);
}

fn assert_waits(chain: &MockChain, thread: u64) {
    assert_eq!(thread_row(chain, thread).open_calls, 1);
    assert!(is_at_rest(chain, thread));
    assert!(called(chain).is_empty(), "nothing asks the model");
    let marks = super::public_activity::shown(chain);
    assert!(marks.is_empty(), "no room shows it at a turn: {marks:?}");
}

fn answered(chain: &MockChain, thread: u64) -> Vec<(String, bool)> {
    let (text, _) = result_of(chain, thread, "g");
    let answer: Value = serde_json::from_str(&text).expect("a gather's results");
    let results = answer["results"].as_array().expect("one a call").iter();
    let read = |one: &Value| {
        let text = one["text"].as_str().expect("its words").to_owned();
        (text, one["failed"] == true)
    };
    results.map(read).collect()
}

fn rested(chain: &MockChain, words: &str) {
    let said = json!([{ "type": "text", "text": words }]);
    model_says(chain, said, "end_turn");
}

fn wakes(chain: &MockChain, thread: u64) -> Vec<Wake> {
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("Wakes answers Wakes")
    };
    wakes
}

#[test]
fn commands_gathered_ask_once_after_the_last_ended_with_each_in_its_place() {
    for mode in MODES {
        let world = configured(local(super::schedule::schemed()), mode);
        let chain = &world.chain;
        let thread = gathers(&world, json!([bash("lint"), bash("test"), bash("deploy")]));
        run(chain, &["g-gather-0", "g-gather-1", "g-gather-2"]);
        assert_waits(chain, thread);
        says(chain, "test", 0, GREEN);
        assert_waits(chain, thread);
        says(chain, "lint", 0, RED);
        assert_waits(chain, thread);
        says(chain, "deploy", 0, REFUSED);
        assert!(told(chain, thread).is_empty(), "no end is told twice");
        let [lint, test, deploy]: [(String, bool); 3] = answered(chain, thread).try_into().unwrap();
        assert!(lint.0.contains("two red") && !lint.1, "the tool worked");
        assert!(test.0.contains("all green") && !test.1, "{test:?}");
        assert!(deploy.0.contains("no such folder") && deploy.1);
        let messages = sent(chain);
        assert!(messages.contains("all green"), "{messages}");
        assert!(!messages.contains("streaming"), "{messages}");
        assert!(!messages.contains(Body::RECEIPT), "{messages}");
        assert_eq!(thread_row(chain, thread).open_calls, 0);
    }
}

#[test]
fn a_gather_in_a_gather_waits_for_its_streams_too() {
    let world = local(super::schedule::schemed());
    let chain = &world.chain;
    let within = json!({ "tool": "gather", "input": { "calls": [bash("test")] } });
    let thread = gathers(&world, json!([within, bash("lint")]));
    let_call_run(chain, "g-gather-0");
    let_call_run(chain, "g-gather-1");
    pass(chain, 1);
    run(chain, &["g-gather-0-gather-0"]);
    assert!(is_at_rest(chain, thread), "streams alone are waited for");
    says(chain, "lint", 0, GREEN);
    assert!(called(chain).is_empty(), "the one within waits still");
    says(chain, "test", 0, RED);
    let [within, lint]: [(String, bool); 2] = answered(chain, thread).try_into().unwrap();
    assert!(within.0.contains("two red"), "{within:?}");
    assert!(lint.0.contains("all green"), "{lint:?}");
    assert!(sent(chain).contains("two red"));
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_note_and_a_message_are_asked_at_once_while_a_gather_waits() {
    for mode in MODES {
        let world = configured(local(super::schedule::schemed()), mode);
        let chain = &world.chain;
        let thread = both_run(&world);
        says(chain, "lint", 0, NOTE);
        assert!(sent(chain).contains("placed"));
        rested(chain, "It has a computer.");
        assert_waits(chain, thread);
        world.mention("m2", "how is it going?");
        let messages = sent(chain);
        assert!(messages.contains("how is it going?"), "{messages}");
        assert!(messages.contains(Body::RECEIPT), "{messages}");
        rested(chain, "Both run.");
        world.answered();
        says(chain, "lint", 1, GREEN);
        assert!(called(chain).is_empty(), "the test runs still");
        says(chain, "test", 0, RED);
        let messages = sent(chain);
        assert!(messages.contains("all green"), "{messages}");
        assert!(messages.contains("two red"), "{messages}");
    }
}

#[test]
fn what_a_sync_turn_holds_back_is_asked_once_its_gather_waits_for_streams_alone() {
    let world = local(super::schedule::schemed());
    served(&world.chain);
    let world = configured(world, ToolContinuation::Sync);
    let chain = &world.chain;
    let list = json!({ "tool": "network_call", "input": pods_get("/a") });
    let thread = gathers(&world, json!([bash("test"), list]));
    run(chain, &["g-gather-0", "g-gather-1"]);
    says(chain, "test", 0, NOTE);
    pass(chain, 1);
    assert!(called(chain).is_empty(), "the list is on its way");
    let [list]: [RequestRow; 1] = assigned(chain, "pods").try_into().unwrap();
    let pods = response(200, json!({ "pods": [] }));
    answer(chain, &list, Answer::Output(pods));
    assert!(sent(chain).contains("placed"));
    assert_eq!(thread_row(chain, thread).open_calls, 1);
}

#[test]
fn a_detached_command_answers_its_gather_as_it_starts_and_tells_its_end_apart() {
    let world = local(super::schedule::schemed());
    let chain = &world.chain;
    let mut build = bash("build");
    build["input"]["detach"] = json!(true);
    let thread = gathers(&world, json!([build, bash("lint")]));
    run(chain, &["g-gather-0", "g-gather-1"]);
    assert_waits(chain, thread);
    says(chain, "lint", 0, GREEN);
    let [build, lint]: [(String, bool); 2] = answered(chain, thread).try_into().unwrap();
    assert!(build.0.contains("streaming") && !build.1, "{build:?}");
    assert!(lint.0.contains("all green"), "{lint:?}");
    assert!(sent(chain).contains("all green"));
    rested(chain, "The build goes on.");
    says(chain, "build", 0, RED);
    let [ended]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(ended.starts_with("harness call tool=bash call=g-gather-0 "));
    assert!(ended.contains("two red"), "{ended}");
}

#[test]
fn letting_go_of_one_stream_or_of_the_whole_gather_answers_it() {
    let let_go = |chain: &MockChain, of: Waited| {
        chain
            .submit(signed(ADA), PROGRAM, &Op::LetGo { of })
            .unwrap();
    };
    let ended_by_let_go = |one: &(String, bool)| one.0.contains("ended it by LetGo") && one.1;

    let world = local(super::schedule::schemed());
    let chain = &world.chain;
    let thread = both_run(&world);
    let of_the_lint = Wake::Stream { watch: 1 };
    assert!(wakes(chain, thread).contains(&of_the_lint));
    let_go(chain, Waited::Stream { watch: 1 });
    assert_waits(chain, thread);
    says(chain, "test", 0, GREEN);
    let [lint, test]: [(String, bool); 2] = answered(chain, thread).try_into().unwrap();
    assert!(ended_by_let_go(&lint), "{lint:?}");
    assert!(test.0.contains("all green"), "{test:?}");

    let world = local(super::schedule::schemed());
    let chain = &world.chain;
    let thread = both_run(&world);
    let call = "g".to_owned();
    let_go(chain, Waited::Call { thread, call });
    assert!(asked(chain).is_empty(), "both commands are stopped");
    let all = answered(chain, thread);
    assert_eq!(all.iter().filter(|one| ended_by_let_go(one)).count(), 2);
    assert!(
        told(chain, thread).is_empty(),
        "the gather's answer says it"
    );
    assert!(sent(chain).contains("ended it by LetGo"));
}

#[test]
fn letting_go_of_a_gather_leaves_the_command_it_does_not_wait_for() {
    let world = local(super::schedule::schemed());
    let chain = &world.chain;
    let mut build = bash("build");
    build["input"]["detach"] = json!(true);
    let thread = gathers(&world, json!([build, bash("lint")]));
    run(chain, &["g-gather-0", "g-gather-1"]);
    let call = "g".to_owned();
    let of = Waited::Call { thread, call };
    chain
        .submit(signed(ADA), PROGRAM, &Op::LetGo { of })
        .unwrap();
    let [build, lint]: [(String, bool); 2] = answered(chain, thread).try_into().unwrap();
    assert!(build.0.contains("streaming") && !build.1, "{build:?}");
    assert!(lint.0.contains("ended it by LetGo") && lint.1, "{lint:?}");
    assert!(sent(chain).contains("ended it by LetGo"));
    rested(chain, "The build goes on.");
    says(chain, "build", 0, GREEN);
    let [ended]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(ended.contains("all green"), "{ended}");
}

#[test]
fn the_ends_of_a_gather_that_was_taken_back_are_told_by_themselves() {
    let world = local(super::schedule::schemed());
    let chain = &world.chain;
    let thread = both_run(&world);
    let key = (thread, "g".to_owned());
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let mut row = crate::state::CALLS.get(&ctx, &key).unwrap().unwrap();
    row.state = CallState::Voided { height: 7 };
    crate::state::CALLS.put(&ctx, &key, &row);
    says(chain, "lint", 0, GREEN);
    says(chain, "test", 0, RED);
    let told = told(chain, thread);
    let [lint, test]: [String; 2] = told.try_into().unwrap();
    assert!(lint.contains("all green"), "{lint}");
    assert!(test.contains("two red"), "{test}");
    assert_eq!(thread_row(chain, thread).open_calls, 0, "it is let go");
    assert!(sent(chain).contains("all green"), "the first asks at once");
    rested(chain, "It is linted.");
    assert!(sent(chain).contains("two red"));
}

#[test]
fn the_ends_of_a_closed_conversations_gather_are_told_to_the_one_that_goes_on() {
    let world = local(super::schedule::schemed());
    let chain = &world.chain;
    let thread = both_run(&world);
    let agent = world.agent;
    chain
        .submit(signed(ADA), PROGRAM, &Op::NewThread { agent })
        .unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    says(chain, "lint", 0, GREEN);
    says(chain, "test", 0, RED);
    let goes_on = world.threads().into_iter().find(|row| !row.closed);
    let told = told(chain, goes_on.expect("the new one").id);
    assert!(told.iter().any(|said| said.contains("two red")), "{told:?}");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}
