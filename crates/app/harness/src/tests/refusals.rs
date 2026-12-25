//! A turn the model refuses is asked once more, told to its conversation alone. Refused again, its
//! conversation compacts and the input is asked once from there; refused there too, it is given up.
//! Whoever waits for the answer reads both where they asked, else the room the conversation lives in.
use super::compaction_progress::{asks_its_summary_again, cut_with_no_event, errors};
use super::*;
use crate::refusals::{NOT_ANSWERED, SHORTENED};
use ::conversations::message::Status;

const EXPLANATION: &str = "This request was declined because it could enable cyber harm.";

fn refused(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let body = json!({
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "model": "claude-test",
        "content": [{ "type": "text", "text": "Here is how to brea" }],
        "stop_reason": "refusal",
        "stop_details": { "type": "refusal", "category": "cyber", "explanation": EXPLANATION },
        "usage": { "input_tokens": 10, "output_tokens": 5 },
    });
    answer(chain, &request, Answer::Output(response(200, body)));
}

fn says_what_the_provider_said(detail: &str) {
    assert!(detail.contains("stop reason refusal"), "{detail}");
    assert!(detail.contains("\"category\":\"cyber\""), "{detail}");
    assert!(detail.contains(EXPLANATION), "{detail}");
    assert!(detail.contains("it said: Here is how to brea"), "{detail}");
}

fn line(chain: &MockChain, message_id: String) -> Option<::conversations::MsgRow> {
    let asked = ::conversations::Query::MessageById { message_id };
    let ::conversations::Reply::Message(line) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("MessageById answers a message")
    };
    line
}

fn room_notice(chain: &MockChain, thread: u64, height: u64) -> Option<::conversations::Notice> {
    let line = line(chain, format!("harness-refused-{thread}-{height}"))?;
    line.notice().cloned()
}

fn told_where_asked(world: &World, thread: u64, height: u64) -> (Status, String) {
    let chain = &world.chain;
    let told = line(chain, format!("harness-refused-{thread}-{height}-0"));
    let told = told.expect("who waits is told where they asked");
    let asked = line(chain, "m2".into()).unwrap();
    assert_eq!(told.thread, Some(asked.seq), "in the thread of the message");
    assert_eq!(told.author, Principal::Account(world.agent));
    assert_eq!(room_notice(chain, thread, height), None, "it is told once");
    let notice = told.notice().unwrap().clone();
    assert_eq!(notice.concerns, [world.ada]);
    (notice.status, notice.detail)
}

fn final_error(world: &World, thread: u64) -> String {
    let asked = Query::FinalErrors {
        agent: world.agent,
        page: PageRequest::default(),
    };
    let Reply::FinalErrors(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].thread, thread);
    page.items[0].text.clone()
}

fn turns(chain: &MockChain, thread: u64) -> usize {
    let turn = |body: &Body| matches!(body, Body::Turn { .. });
    frames(chain, thread)
        .iter()
        .filter(|body| turn(body))
        .count()
}

#[test]
fn a_refused_turn_is_asked_again_without_what_it_said_and_told_to_its_conversation_alone() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    refused(chain);
    assert_eq!(
        room_notice(chain, thread, 3),
        None,
        "the turn goes on by itself, so its room is told nothing"
    );
    let told = notices(chain, thread);
    let asked_again = told
        .iter()
        .find(|text| text.ends_with("harness asks it once more"))
        .expect("the conversation is told");
    says_what_the_provider_said(asked_again);
    assert_eq!(turns(chain, thread), 0, "the refused turn is not kept");
    chain.at(4, 0);
    let sent = serde_json::to_string(&sent_messages(chain)).unwrap();
    assert!(sent.contains("hello"), "{sent}");
    assert!(!sent.contains("how to brea"), "{sent}");
    let answered = json!([{ "type": "text", "text": "hello back" }]);
    model_says(chain, answered, "end_turn");
    chain.at(5, 0);
    assert_eq!(turns(chain, thread), 1);
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
    assert!(called(chain).is_empty());
}

#[test]
fn a_second_refusal_with_nothing_to_compact_gives_the_input_up_and_the_room_hears_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    refused(chain);
    chain.at(4, 0);
    refused(chain);
    assert_eq!(
        room_notice(chain, thread, 3),
        None,
        "the first was asked again"
    );
    let notice = room_notice(chain, thread, 4).expect("the room hears it");
    assert_eq!(notice.kind, "turn");
    assert_eq!(notice.group, format!("refused {thread}"));
    assert_eq!(
        (notice.status, notice.detail.as_str()),
        (Status::Failed, NOT_ANSWERED)
    );
    assert!(notice.concerns.is_empty(), "no person is told");
    let told = notices(chain, thread);
    let [.., refusal, given_up] = told.as_slice() else {
        panic!("the transcript keeps both: {told:?}");
    };
    says_what_the_provider_said(refusal);
    assert_eq!(given_up, NOT_ANSWERED);
    chain.at(6, 0);
    assert!(called(chain).is_empty(), "no third ask");
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
    assert_eq!(final_error(&world, thread), NOT_ANSWERED);
    world.post(ADA, "general", "m2", &format!("<@{}> next", world.agent));
    chain.at(7, 0);
    let sent = serde_json::to_string(&sent_messages(chain)).unwrap();
    assert!(sent.contains("next"), "{sent}");
}

fn noted(world: &World) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
    );
    thread
}

fn refused_in_a_row(chain: &MockChain) {
    chain.at(4, 0);
    refused(chain);
    chain.at(5, 0);
    refused(chain);
}

fn refused_twice(world: &World) -> u64 {
    let thread = noted(world);
    world.mention("m2", "and now?");
    refused_in_a_row(&world.chain);
    thread
}

fn refused_twice_with_a_person_waiting(world: &World) -> u64 {
    let thread = noted(world);
    let asked = format!("<@{}> and now?", world.agent);
    world.post_owing(ADA, "general", "m2", &asked);
    refused_in_a_row(&world.chain);
    thread
}

fn asks_a_summary(chain: &MockChain) -> Called {
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    request
}

fn asks_a_turn(chain: &MockChain) -> String {
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    body(chain, &request).to_string()
}

fn refuses_the_summary(chain: &MockChain) {
    let request = asks_a_summary(chain);
    let said = "the model did not summarize the thread: it stopped with refusal";
    let failure = model_wire::Failure::new(model_wire::Class::Refused, said);
    let event = model_wire::summary_sse(&model_wire::SummaryEvent::Failed(failure)).unwrap();
    super::adapted::stream_whole(chain, request.id, vec![event.into_bytes()], Vec::new());
}

fn has_a_fresh_start(chain: &MockChain, thread: u64) -> bool {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    crate::refusals::FRESH_STARTS.has(&ctx, &thread)
}

#[test]
fn a_second_refusal_compacts_the_conversation_and_asks_the_same_input_from_the_summary() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    let notice = room_notice(chain, thread, 5).expect("the room hears it is shortened");
    assert_eq!(
        (notice.status, notice.detail.as_str()),
        (Status::Running, SHORTENED)
    );
    asks_a_summary(chain);
    assert!(errors(&world).is_empty(), "nobody has anything to press");
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    let asked = asks_a_turn(chain);
    assert!(asked.contains("Ada set out the plan."), "{asked}");
    assert!(asked.contains("and now?"), "{asked}");
    assert!(!asked.contains("remember the plan"), "{asked}");
    chain.at(7, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Here." }]),
        "end_turn",
    );
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
    assert!(errors(&world).is_empty());
    assert!(!has_a_fresh_start(chain, thread), "an answer ends it");
}

#[test]
fn a_fresh_start_whose_summary_is_refused_goes_on_from_the_note() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    chain.at(6, 0);
    refuses_the_summary(chain);
    let asked = asks_a_turn(chain);
    assert!(
        asked.contains("no summary of them could be made"),
        "{asked}"
    );
    assert!(asked.contains("and now?"), "{asked}");
    chain.at(7, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Here." }]),
        "end_turn",
    );
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(errors(&world).is_empty());
}

#[test]
fn an_input_refused_from_the_fresh_start_too_is_given_up_with_no_further_ask() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    chain.at(7, 0);
    refused(chain);
    let notice = room_notice(chain, thread, 7).expect("the room hears no answer is coming");
    assert_eq!(
        (notice.status, notice.detail.as_str()),
        (Status::Failed, NOT_ANSWERED)
    );
    assert_eq!(final_error(&world, thread), NOT_ANSWERED);
    chain.at(200, 0);
    assert!(called(chain).is_empty(), "harness does not go on trying");
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
    world.mention("m3", "something else");
    chain.at(201, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Sure." }]),
        "end_turn",
    );
    assert!(
        errors(&world).is_empty(),
        "the next answer takes it off the list"
    );
    assert!(!has_a_fresh_start(chain, thread));
}

#[test]
fn input_that_comes_while_a_fresh_start_compacts_is_asked_with_the_refused_one() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    world.mention("m3", "one more thing");
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    let asked = asks_a_turn(chain);
    assert!(asked.contains("and now?"), "{asked}");
    assert!(asked.contains("one more thing"), "{asked}");
    chain.at(7, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Both." }]),
        "end_turn",
    );
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
}

#[test]
fn a_fresh_start_whose_summary_is_cut_asks_it_again() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    let request = asks_a_summary(chain);
    chain.at(6, 0);
    cut_with_no_event(chain, &request);
    asks_its_summary_again(&world, thread, &request);
    assert!(asks_a_turn(chain).contains("and now?"));
}

#[test]
fn a_conversation_closed_while_its_fresh_start_compacts_asks_nothing_and_lists_nothing() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    asks_a_summary(chain);
    chain.at(6, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    chain.at(8, 0);
    assert!(called(chain).is_empty());
    assert!(errors(&world).is_empty());
    assert!(!has_a_fresh_start(chain, thread));
}

#[test]
fn who_waits_reads_where_they_asked_that_the_conversation_is_shortened_and_is_still_owed() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice_with_a_person_waiting(&world);
    assert_eq!(line(chain, format!("harness-refused-{thread}-4-0")), None);
    let told = told_where_asked(&world, thread, 5);
    assert_eq!(told, (Status::Running, SHORTENED.to_owned()));
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    assert!(asks_a_turn(chain).contains("and now?"));
}

#[test]
fn who_waits_reads_where_they_asked_that_no_answer_is_coming_and_is_owed_none() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice_with_a_person_waiting(&world);
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    chain.at(7, 0);
    refused(chain);
    let told = told_where_asked(&world, thread, 7);
    assert_eq!(told, (Status::Failed, NOT_ANSWERED.to_owned()));
    assert!(owed_lines(chain, world.agent).is_empty());
}
