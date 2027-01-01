//! An agent that starts light: what it opens with, where the text it writes is posted and which
//! message that answers, what becomes of a text nobody could be given, and what it may not call.
use super::accounts::agent_on;
use super::buried::{heard, opened};
use super::handoff::{handed_to, said_in_thread};
use super::schedule::succeeded;
use super::*;
use crate::config::Light;

const LUNCH: &str = "When is lunch?";
const AT_NOON: &str = "At noon.";

pub(super) fn starts_light(world: &World, tools: &[&str]) {
    commit(&world.chain, ADA, CONFIG, &settings(tools));
}

pub(super) fn settings(tools: &[&str]) -> String {
    let tools = tools.iter().map(|tool| (*tool).to_owned()).collect();
    let pin = Pin {
        light: Some(Light { tools }),
        ..pin_of(PROVIDER)
    };
    one_conversation(&scout(), pin)
}

fn light() -> World {
    let world = world();
    starts_light(&world, &[]);
    world
}

fn writes(chain: &MockChain, at: u64, text: &str) {
    chain.at(at, chain.env(PROGRAM).time);
    let said = json!([{ "type": "text", "text": text }]);
    model_says(chain, said, "end_turn");
}

pub(super) fn last_answer(chain: &MockChain) -> String {
    answer_in(chain, None)
}

fn answer_in(chain: &MockChain, thread: Option<u64>) -> String {
    let host = chain.host(&harness());
    let exec = host.exec(::program::MockHost::env(harness()));
    let calls = crate::state::CALLS.all(&exec).unwrap().into_iter();
    let answers = calls
        .filter(|((id, _), _)| thread.is_none_or(|in_one| *id == in_one))
        .map(|((_, call), _)| call)
        .filter(|call| crate::light::is_answer(call));
    let upto = |call: &String| call.rsplit('-').next().unwrap().parse::<u64>().unwrap();
    answers.max_by_key(upto).expect("its text is a call")
}

// what it wrote last, once the post harness made of it ran
pub(super) fn posted(chain: &MockChain, thread: u64, at: u64) -> ::conversations::MsgRow {
    let call = answer_in(chain, Some(thread));
    chain.at(at, chain.env(PROGRAM).time);
    let_call_run(chain, &call);
    let asked = ::conversations::Query::MessageById {
        message_id: crate::post_input::message_id(thread, &call),
    };
    match chain.query(::conversations::PROGRAM, &asked).unwrap() {
        ::conversations::Reply::Message(Some(row)) => row,
        other => panic!("{call} is not posted: {other:?}"),
    }
}

fn reads(row: &::conversations::MsgRow, text: &str) {
    assert_eq!(row.blocks, ::conversations::parse_message(text));
}

fn times_heard(chain: &MockChain, thread: u64, words: &str) -> usize {
    let told = frames(chain, thread).into_iter().chain(held(chain, thread));
    told.filter(|body| matches!(body, Body::Heard { .. }))
        .filter(|body| body.text().contains(words))
        .count()
}

fn direct_room(world: &World) -> String {
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "scout".into(),
    };
    let chain = &world.chain;
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    chat::dm_channel_id(world.ada, world.agent)
}

fn open_calls(chain: &MockChain) -> usize {
    pictures_looked(chain);
    called(chain).len()
}

#[test]
fn it_opens_with_its_words_who_it_is_and_the_tools_it_names_alone() {
    let world = world();
    let chain = &world.chain;
    starts_light(&world, &["network_accounts", "no_such_tool"]);
    world.opened_owing("m1", LUNCH, Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let asked = provider_body(chain, &request);
    let tools = asked["tools"].as_array().unwrap().iter();
    let names: Vec<&str> = tools.map(|tool| tool["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["network_accounts"]);
    let (here, shared) = asked["system"].as_array().unwrap().split_last().unwrap();
    assert!(
        here["text"]
            .as_str()
            .unwrap()
            .starts_with("Messages from every place")
    );
    let system = serde_json::to_string(shared).unwrap();
    let number = world.agent;
    for told in [
        "Keep notes in /shared.".to_owned(),
        format!("You are Scout, account {number}"),
        "tool no_such_tool: nothing here has that name".to_owned(),
    ] {
        assert!(system.contains(&told), "{told}: {system}");
    }
    for untold in [
        "resource manual",
        "network_schema",
        "ducktape network programs",
    ] {
        assert!(!system.contains(untold), "{untold}: {system}");
    }
    let bytes = asked["system"].to_string().len();
    assert!(bytes < 4_000, "{bytes} bytes: {system}");
}

#[test]
fn its_tools_are_answered_as_the_ones_it_names() {
    let world = world();
    starts_light(&world, &["network_accounts", "no_such_tool"]);
    let asked = Query::AgentTools { agent: world.agent };
    let Reply::AgentTools(tools) = world.chain.query(&harness(), &asked).unwrap() else {
        panic!()
    };
    let names: Vec<&str> = tools.tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, ["network_accounts"]);
    assert_eq!(
        tools.problems,
        ["tool no_such_tool: nothing here has that name"]
    );
}

#[test]
fn the_text_it_writes_is_posted_in_the_messages_thread_and_answers_it() {
    let world = light();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", LUNCH, Some(WINDOW));
    writes(chain, 3, AT_NOON);
    let answer = posted(chain, thread, 4);
    assert_eq!(answer.author, Principal::Account(world.agent));
    assert_eq!(answer.thread, Some(1));
    reads(&answer, AT_NOON);
    assert!(owed_lines(chain, world.agent).is_empty());
    assert_eq!(open_calls(chain), 0, "nothing is left to ask it");
    let calls_a_tool = |body: &Body| match body {
        Body::Turn { said, .. } => said.iter().any(|said| matches!(said, Said::ToolUse { .. })),
        _ => false,
    };
    assert!(
        !frames(chain, thread).iter().any(calls_a_tool),
        "its transcript keeps what it said"
    );
}

/// Ada asked for lunch in her direct room, and for dinner while the first answer was written.
fn asked_twice(world: &World) -> (u64, String) {
    let chain = &world.chain;
    let room = direct_room(world);
    world.post_owing(ADA, &room, "d1", LUNCH);
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    chain.at(3, 0);
    world.post_owing(ADA, &room, "d2", "And dinner?");
    writes(chain, 3, AT_NOON);
    (thread, room)
}

fn answers_made(chain: &MockChain) -> usize {
    let host = chain.host(&harness());
    let exec = host.exec(::program::MockHost::env(harness()));
    let calls = crate::state::CALLS.all(&exec).unwrap().into_iter();
    calls
        .filter(|((_, call), _)| crate::light::is_answer(call))
        .count()
}

#[test]
fn whoever_writes_again_before_the_answer_is_done_reads_one_answer() {
    let world = light();
    let chain = &world.chain;
    let (thread, _) = asked_twice(&world);
    assert_eq!(answers_made(chain), 0, "the first text is posted nowhere");
    assert_eq!(owed_lines(chain, world.agent).len(), 2);
    let is_told = |body: &Body| body.text().starts_with("what you wrote was not posted: ");
    let told = frames(chain, thread)
        .iter()
        .filter(|body| is_told(body))
        .count();
    assert_eq!(told, 1);
    assert_eq!(times_heard(chain, thread, "And dinner?"), 1);
    writes(chain, 5, "At noon and at six.");
    let answer = posted(chain, thread, 6);
    assert_eq!(answer.thread, None, "a talk goes on at its top level");
    reads(&answer, "At noon and at six.");
    assert_eq!(answers_made(chain), 1);
    assert!(owed_lines(chain, world.agent).is_empty());
    assert_eq!(open_calls(chain), 0);
}

#[test]
fn a_text_is_held_back_once_however_long_somebody_keeps_writing() {
    let world = light();
    let chain = &world.chain;
    let (thread, room) = asked_twice(&world);
    assert_eq!(open_calls(chain), 1, "it is asked again at once");
    chain.at(4, 0);
    world.post_owing(ADA, &room, "d3", "And tea?");
    writes(chain, 5, "At noon and at six.");
    let answer = posted(chain, thread, 6);
    reads(&answer, "At noon and at six.");
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    writes(chain, 8, "At four.");
    let answer = posted(chain, thread, 9);
    reads(&answer, "At four.");
    assert!(owed_lines(chain, world.agent).is_empty());
}

fn is_posted_in(answer: &::conversations::MsgRow, room: &str) -> bool {
    let at = ::conversations::Address::in_thread(chat::room(room), None);
    answer.root_key == at.root_key()
}

/// As `asked_twice`, and then the agent was asked in another room while it still wrote.
fn asked_twice_and_elsewhere(world: &World) -> (u64, String) {
    let chain = &world.chain;
    let room = direct_room(world);
    world.post_owing(ADA, &room, "d1", LUNCH);
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    chain.at(3, 0);
    world.post_owing(ADA, &room, "d2", "And dinner?");
    let elsewhere = format!("<@{}> Where is Bo?", world.agent);
    world.post_owing(ADA, "general", "m1", &elsewhere);
    writes(chain, 3, AT_NOON);
    assert_eq!(answers_made(chain), 0);
    (thread, room)
}

#[test]
fn a_cut_text_is_not_posted_and_the_complete_answer_goes_to_its_original_room() {
    let world = light();
    let chain = &world.chain;
    let room = direct_room(&world);
    world.post_owing(ADA, &room, "d1", LUNCH);
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    chain.at(3, 0);
    let elsewhere = format!("<@{}> Where is Bo?", world.agent);
    world.post_owing(ADA, "general", "m1", &elsewhere);
    model_says(
        chain,
        json!([{"type":"text", "text":"At no"}]),
        "max_tokens",
    );
    assert_eq!(answers_made(chain), 0);
    writes(chain, 5, AT_NOON);
    let answer = posted(chain, thread, 6);
    assert!(is_posted_in(&answer, &room));
    reads(&answer, AT_NOON);
    writes(chain, 8, "In the garden.");
    let answer = posted(chain, thread, 9);
    assert!(is_posted_in(&answer, "general"));
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_text_written_again_goes_where_the_first_was_to_go_whatever_is_heard_elsewhere() {
    let world = light();
    let chain = &world.chain;
    let (thread, room) = asked_twice_and_elsewhere(&world);
    writes(chain, 5, "At noon and at six.");
    let answer = posted(chain, thread, 6);
    assert!(is_posted_in(&answer, &room), "{}", answer.root_key);
    reads(&answer, "At noon and at six.");
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    writes(chain, 8, "In the garden.");
    let answer = posted(chain, thread, 9);
    assert!(is_posted_in(&answer, "general"), "{}", answer.root_key);
    reads(&answer, "In the garden.");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_text_written_again_keeps_its_place_through_the_tools_it_takes() {
    let world = world();
    let chain = &world.chain;
    starts_light(&world, &["thread_topic"]);
    let (thread, room) = asked_twice_and_elsewhere(&world);
    chain.at(4, 0);
    let topic = tool_use("t1", "thread_topic", json!({ "topic": "meals" }));
    model_says(chain, json!([topic]), "tool_use");
    chain.at(5, 0);
    let_call_run(chain, "t1");
    writes(chain, 7, "At noon and at six.");
    let answer = posted(chain, thread, 8);
    assert!(is_posted_in(&answer, &room), "{}", answer.root_key);
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
}

#[test]
fn a_text_that_is_given_up_holds_the_next_one_to_no_place() {
    let world = light();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", LUNCH, Some(WINDOW));
    let shut = chat::Op::SetPostPolicy {
        channel_id: "general".into(),
        post_policy: chat::PostPolicy::MembersOnly,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &shut).unwrap();
    writes(chain, 3, AT_NOON);
    let first = last_answer(chain);
    chain.at(4, 0);
    let_call_run(chain, &first);
    let room = direct_room(&world);
    world.post_owing(ADA, &room, "d1", "Where is Bo?");
    writes(chain, 6, "Noon!");
    let second = last_answer(chain);
    chain.at(7, 0);
    let_call_run(chain, &second);
    writes(chain, 9, "In the garden.");
    let answer = posted(chain, thread, 10);
    assert!(is_posted_in(&answer, &room), "{}", answer.root_key);
    reads(&answer, "In the garden.");
}

#[test]
fn what_a_tool_of_its_says_on_the_way_is_no_answer_and_whoever_asked_waits_for_its_text() {
    let world = world();
    let chain = &world.chain;
    starts_light(&world, &["post"]);
    let chief = agent_on(&world, "Chief", MODEL, PROVIDER);
    world.post_owing(ADA, "general", "m1", "the cook is back");
    let in_the_thread = Place::Thread {
        channel: "general".into(),
        root: 1,
    };
    let asking = opened(&world, chief, in_the_thread);
    said_in_thread(&world, &key_of(chief), 1, "m2", &world.asks(LUNCH));
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    chain.at(3, 0);
    let on_the_way = json!({
        "at": room_at("general"),
        "reply_to": 1,
        "text": "I am asking the cook.",
        "ends_turn": false,
    });
    model_says(
        chain,
        json!([tool_use("t1", "post", on_the_way)]),
        "tool_use",
    );
    chain.at(5, 0);
    let_call_run(chain, "t1");
    succeeded(chain, thread, "t1");
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    assert!(!heard(chain, asking, "asking the cook"));
    assert!(handed_to(chain, asking, world.agent), "it waits yet");
    writes(chain, 7, AT_NOON);
    posted(chain, thread, 8);
    assert!(owed_lines(chain, world.agent).is_empty());
    assert!(heard(chain, asking, AT_NOON));
}

#[test]
fn a_message_said_elsewhere_holds_no_text_back() {
    let world = light();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", LUNCH, Some(WINDOW));
    chain.at(3, 0);
    let elsewhere = format!("<@{}> Where is Bo?", world.agent);
    world.post_owing(ADA, "general", "m2", &elsewhere);
    writes(chain, 3, AT_NOON);
    let answer = posted(chain, thread, 4);
    assert_eq!(answer.thread, Some(1));
    reads(&answer, AT_NOON);
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
}

#[test]
fn one_text_answers_all_it_read_in_one_talk() {
    let world = light();
    let chain = &world.chain;
    let room = direct_room(&world);
    world.post_owing(ADA, &room, "d1", LUNCH);
    world.post_owing(ADA, &room, "d2", "And dinner?");
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    writes(chain, 3, "At noon and at six.");
    posted(chain, thread, 4);
    assert!(owed_lines(chain, world.agent).is_empty());
    assert_eq!(open_calls(chain), 0);
}

#[test]
fn messages_of_two_threads_are_answered_one_after_the_other_each_in_its_own() {
    let world = light();
    let chain = &world.chain;
    let to_it = |text: &str| format!("<@{}> {text}", world.agent);
    world.post_owing(ADA, "general", "m1", &to_it(LUNCH));
    world.post_owing(ADA, "general", "m2", &to_it("Where is Bo?"));
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    writes(chain, 3, "In the garden.");
    let answer = posted(chain, thread, 4);
    assert_eq!(answer.thread, Some(2), "the newest is answered first");
    assert_eq!(
        times_heard(chain, thread, LUNCH),
        2,
        "the other is put again"
    );
    writes(chain, 6, AT_NOON);
    let answer = posted(chain, thread, 7);
    assert_eq!(answer.thread, Some(1));
    reads(&answer, AT_NOON);
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_turn_that_ends_on_no_words_is_asked_once_more_and_then_ends_unanswered() {
    let world = light();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", LUNCH, Some(WINDOW));
    writes(chain, 3, " ");
    assert_eq!(times_heard(chain, thread, LUNCH), 2);
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    writes(chain, 5, " ");
    assert_eq!(times_heard(chain, thread, LUNCH), 2);
    assert!(owed_lines(chain, world.agent).is_empty());
    assert_eq!(open_calls(chain), 0);
}

#[test]
fn a_text_that_cannot_be_posted_is_asked_for_once_more_and_then_given_up() {
    let world = light();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", LUNCH, Some(WINDOW));
    let shut = chat::Op::SetPostPolicy {
        channel_id: "general".into(),
        post_policy: chat::PostPolicy::MembersOnly,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &shut).unwrap();
    writes(chain, 3, AT_NOON);
    let first = last_answer(chain);
    chain.at(4, 0);
    let_call_run(chain, &first);
    let (why, failed) = result_of(chain, thread, &first);
    assert!(failed);
    assert!(why.starts_with("what you wrote was not posted: "), "{why}");
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    writes(chain, 6, "Noon!");
    let second = last_answer(chain);
    assert_ne!(first, second);
    chain.at(7, 0);
    let_call_run(chain, &second);
    let told = notices(chain, thread);
    let given_up = |text: &String| text.starts_with("what you wrote was not posted: ");
    assert_eq!(told.iter().filter(|text| given_up(text)).count(), 1);
    assert!(owed_lines(chain, world.agent).is_empty());
    assert_eq!(open_calls(chain), 0, "it is not asked for ever");
}

#[test]
fn a_tool_its_file_does_not_name_is_refused_and_what_it_says_beside_a_call_is_not_posted() {
    let world = world();
    let chain = &world.chain;
    starts_light(&world, &["thread_topic"]);
    let thread = world.opened_owing("m1", LUNCH, Some(WINDOW));
    chain.at(3, 0);
    let other = tool_use("t1", "network_accounts", json!({}));
    model_says(chain, json!([other]), "tool_use");
    let refused = "you have no tool named network_accounts: yours are thread_topic";
    assert_eq!(result_of(chain, thread, "t1"), (refused.to_owned(), true));
    chain.at(4, 0);
    let topic = tool_use("t2", "thread_topic", json!({ "topic": "lunch" }));
    let aside = json!({ "type": "text", "text": "Let me see." });
    model_says(chain, json!([aside, topic]), "tool_use");
    chain.at(5, 0);
    let_call_run(chain, "t2");
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    writes(chain, 7, AT_NOON);
    reads(&posted(chain, thread, 8), AT_NOON);
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn an_answer_whose_thread_is_buried_goes_to_the_top_level_with_the_threads_link() {
    let world = super::buried::linked();
    let chain = &world.chain;
    starts_light(&world, &[]);
    let thread = world.opened_owing("m1", LUNCH, Some(WINDOW));
    super::buried::ten_minutes_later(&world);
    writes(chain, 3, AT_NOON);
    let answer = posted(chain, thread, 4);
    assert_eq!(answer.thread, None);
    let link = super::buried::link_to_the_thread(chain);
    reads(&answer, &format!("{AT_NOON}\n\n{link}"));
    assert!(owed_lines(chain, world.agent).is_empty());
}

fn is_told_the_network(untold: impl Fn(AccountNumber) -> String, is_light: bool) -> bool {
    use super::network_context::{ROOT, told_of_a_network};
    let world = world();
    let chain = &world.chain;
    told_of_a_network(chain);
    let sections = "[[section]]\nname = \"Network\"\nfile = \"network.md\"\n";
    let manifest = format!("{}\n{sections}", untold(world.agent));
    commit(chain, ADA, &format!("{ROOT}/context.toml"), &manifest);
    if is_light {
        starts_light(&world, &[]);
    }
    world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    let system = provider_body(chain, &request)["system"].to_string();
    system.contains("A test network.")
}

#[test]
fn the_networks_words_are_told_to_it_unless_the_context_leaves_it_out() {
    assert!(is_told_the_network(|_| String::new(), true));
    assert!(!is_told_the_network(|it| format!("untold = [{it}]"), true));
    assert!(is_told_the_network(
        |it| format!("untold = [{}]", it + 1),
        true
    ));
    assert!(!is_told_the_network(|_| "untold = \"light\"".into(), true));
    assert!(
        is_told_the_network(|_| "untold = \"everyone\"".into(), true),
        "a value that does not read leaves nobody out"
    );
}

#[test]
fn an_agent_that_does_not_start_light_is_told_the_networks_words_whatever_the_context_says() {
    assert!(is_told_the_network(|it| format!("untold = [{it}]"), false));
    assert!(is_told_the_network(|_| "untold = \"light\"".into(), false));
}
