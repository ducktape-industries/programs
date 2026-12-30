//! A turn the model refuses is asked once more, told to its conversation alone. Refused again, its
//! conversation compacts and the input is asked once from there; refused there too, it is given up,
//! no later request holds what the model refused, and the conversation is at rest until its next input,
//! which is answered. What is heard once the model refused waits until that input is over. Whoever waits
//! for the refused answer reads both where they asked, else the room the conversation lives in; whoever
//! waits for another one is told nothing and is still owed it.
use super::compaction_progress::{asks_its_summary_again, cut_with_no_event, errors};
use super::*;
use crate::refusals::{KEPT_FROM_AGENTS, LEFT_OUT, NOT_ANSWERED, REFUSED, SHORTENED};
use crate::state::{ACTIVITY_CHANNELS, FINAL_ERRORS};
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

pub(super) fn line(chain: &MockChain, message_id: String) -> Option<::conversations::MsgRow> {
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

fn told_who_waits(chain: &MockChain, thread: u64, height: u64) -> Vec<::conversations::MsgRow> {
    let owed = 1..10;
    owed.filter_map(|owed| line(chain, format!("harness-refused-{thread}-{height}-{owed}")))
        .collect()
}

fn told_where_asked(world: &World, thread: u64, height: u64) -> (Status, String) {
    let chain = &world.chain;
    let told = told_who_waits(chain, thread, height);
    let [told] = &told[..] else {
        panic!("who waits is told where they asked, and nobody else: {told:?}")
    };
    let asked = line(chain, "m2".into()).unwrap();
    assert_eq!(told.thread, Some(asked.seq), "in the thread of the message");
    assert_eq!(told.author, Principal::Account(world.agent));
    assert_eq!(room_notice(chain, thread, height), None, "it is told once");
    let notice = told.notice().unwrap().clone();
    assert_eq!(notice.concerns, [world.ada]);
    (notice.status, notice.detail)
}

fn gave_up_and_rests(world: &World, thread: u64) {
    let chain = &world.chain;
    let told = notices(chain, thread);
    assert_eq!(told.last().map(String::as_str), Some(NOT_ANSWERED));
    assert!(errors(world).is_empty(), "nobody has anything to press");
    assert!(thread_row(chain, thread).rests());
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let shown_at = ACTIVITY_CHANNELS.scan(&ctx, ACTIVITY_CHANNELS.prefix_of(&thread));
    assert!(shown_at.unwrap().is_empty(), "no place shows it stopped");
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
    gave_up_and_rests(&world, thread);
    world.post(ADA, "general", "m2", &format!("<@{}> next", world.agent));
    chain.at(7, 0);
    let sent = sent(chain);
    assert!(sent.contains("next"), "{sent}");
    assert!(sent.contains(LEFT_OUT), "{sent}");
    assert!(!sent.contains("hello"), "{sent}");
}

fn sent(chain: &MockChain) -> String {
    serde_json::to_string(&sent_messages(chain)).unwrap()
}

/// Every turn asked from height on is refused, until harness asks no more. Answers the next height.
pub(super) fn refused_for_good(chain: &MockChain, mut height: u64) -> u64 {
    let far_too_long = height + 40;
    loop {
        assert!(height < far_too_long, "harness asks the model without end");
        chain.at(height, 0);
        height += 1;
        if called(chain).is_empty() {
            return height;
        }
        refuses_what_is_asked(chain);
    }
}

fn refuses_what_is_asked(chain: &MockChain) {
    let (_, head) = open_request(chain);
    match path(&head) {
        model_wire::SUMMARY => summarized(chain, "Ada set out the plan."),
        _ => refused(chain),
    }
}

/// Every turn asked from height on is refused, until the input is given up. Answers the block of it.
fn given_up_from(chain: &MockChain, thread: u64, height: u64) -> u64 {
    let gives_up = |height: &u64| {
        chain.at(*height, 0);
        refuses_what_is_asked(chain);
        notices(chain, thread)
            .last()
            .is_some_and(|text| text == NOT_ANSWERED)
    };
    let given_up = (height..height + 6).find(gives_up);
    given_up.expect("a refused input is given up")
}

fn answers(chain: &MockChain, text: &str) {
    model_says(chain, json!([{ "type": "text", "text": text }]), "end_turn");
}

#[test]
fn what_says_that_an_input_was_refused_for_good_never_changes() {
    assert_eq!(
        NOT_ANSWERED,
        "the model would not answer the last message, so no answer to it is coming; the next message is answered as usual",
        "conversations on every network hold these words, and what to leave out of them is found by the words"
    );
}

// nothing of it marked, and listed among the failures someone may pick up
fn as_an_older_harness_left_it(world: &World, thread: u64) {
    let chain = &world.chain;
    let row = thread_row(chain, thread);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for seq in 1..=row.frames {
        REFUSED.remove(&ctx, &(thread, seq));
    }
    let listed = crate::FinalError {
        thread,
        text: NOT_ANSWERED.to_owned(),
        frame: row.frames,
        height: row.last_height,
        time: row.last_time,
        since: row.last_height,
        count: 1,
    };
    FINAL_ERRORS.put(&ctx, &(world.agent, thread), &listed);
}

const REFUSED_AFTER_IT: [&str; 6] = [
    "are you there?",
    "the board is up",
    "still nothing?",
    "say something",
    "so are you stuck?",
    "image.png",
];

// duckpond's conversation 7998 on 28 December 2026: one input refused, and then every one after it
fn a_conversation_with_seven_refused_inputs_answers_the_eighth(left_by_an_older_harness: bool) {
    let world = world();
    let chain = &world.chain;
    let thread = noted(&world);
    super::rules::set_rules(&world, "Write in French.");
    world.mention("m2", "and now?");
    let mut height = refused_for_good(chain, 4);
    for (n, words) in REFUSED_AFTER_IT.iter().enumerate() {
        world.mention(&format!("r{n}"), words);
        height = refused_for_good(chain, height);
    }
    gave_up_and_rests(&world, thread);
    if left_by_an_older_harness {
        as_an_older_harness_left_it(&world, thread);
    }
    world.mention("last", "what is for lunch?");
    chain.at(height, 0);
    let sent = sent(chain);
    assert!(sent.contains("what is for lunch?"), "{sent}");
    assert_eq!(sent.matches(LEFT_OUT).count(), 7, "{sent}");
    for words in REFUSED_AFTER_IT.iter().chain(&["and now?"]) {
        assert!(!sent.contains(words), "{words} is sent: {sent}");
        let is_kept = |body: &Body| body.text().contains(words);
        assert!(frames(chain, thread).iter().any(is_kept), "{words} is gone");
    }
    assert!(
        sent.contains("Write in French."),
        "the rules it works by stay: {sent}"
    );
    answers(chain, "Soup.");
    assert_eq!(turns(chain, thread), 2);
    assert!(errors(&world).is_empty());
}

#[test]
fn a_conversation_that_refused_seven_inputs_answers_the_next() {
    a_conversation_with_seven_refused_inputs_answers_the_eighth(false);
}

#[test]
fn a_conversation_left_stuck_by_an_older_harness_comes_free_with_its_next_input() {
    a_conversation_with_seven_refused_inputs_answers_the_eighth(true);
}

#[test]
fn the_note_says_who_wrote_and_where_and_asks_for_no_answer() {
    let world = world();
    let chain = &world.chain;
    noted(&world);
    let asked = format!("<@{}> and now?", world.agent);
    world.post_owing(ADA, "general", "m2", &asked);
    let height = refused_for_good(chain, 4);
    world.mention("m3", "something else");
    chain.at(height, 0);
    let sent = sent(chain);
    let (before, _) = sent.split_once(LEFT_OUT).expect("the note is sent");
    let (_, line) = before.rsplit_once("heard ").expect("under the line");
    assert!(line.contains("from=\\\"Ada (account "), "{line}");
    assert!(line.contains(" seq="), "{line}");
    assert!(!line.contains("owed="), "{line}");
}

#[test]
fn every_input_heard_with_the_refused_one_is_left_out_with_it() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "remember the plan", Some(WINDOW));
    world.mention("m2", "and now?");
    world.mention("m3", "one more thing");
    chain.at(3, 0);
    answers(chain, "Noted.");
    let height = refused_for_good(chain, 4);
    world.mention("m4", "something else");
    chain.at(height, 0);
    let sent = sent(chain);
    assert!(sent.contains("something else"), "{sent}");
    assert_eq!(sent.matches(LEFT_OUT).count(), 2, "{sent}");
    for words in ["and now?", "one more thing"] {
        assert!(!sent.contains(words), "{words} is sent: {sent}");
    }
}

fn lists_accounts() -> Value {
    tool_use("toolu_l", "network_accounts", json!({}))
}

#[test]
fn a_refused_result_is_left_out_with_the_words_of_the_turn_that_asked_for_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "list the files", Some(WINDOW));
    chain.at(3, 0);
    let listing = json!({ "type": "text", "text": "Listing them." });
    model_says(chain, json!([listing, lists_accounts()]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_l");
    let height = refused_for_good(chain, 5);
    gave_up_and_rests(&world, thread);
    world.mention("m2", "never mind");
    chain.at(height, 0);
    assert_eq!(super::oversize::sent_result(chain, "toolu_l"), LEFT_OUT);
    let sent = sent(chain);
    assert!(
        !sent.contains("Listing them."),
        "the model never took the turn it wrote: {sent}"
    );
    assert!(sent.contains("never mind"), "{sent}");
}

#[test]
fn a_result_asked_from_the_fresh_start_goes_without_the_words_of_its_turn() {
    let world = world();
    let chain = &world.chain;
    noted(&world);
    world.mention("m2", "list the files");
    chain.at(4, 0);
    let listing = json!({ "type": "text", "text": "Listing them." });
    model_says(chain, json!([listing, lists_accounts()]), "tool_use");
    chain.at(5, 0);
    let_call_run(chain, "toolu_l");
    chain.at(6, 0);
    refused(chain);
    chain.at(7, 0);
    refused(chain);
    chain.at(8, 0);
    summarized(chain, "Ada set out the plan.");
    let asked = asks_a_turn(chain);
    assert!(asked.contains("Ada set out the plan."), "{asked}");
    assert!(asked.contains("toolu_l"), "{asked}");
    assert!(!asked.contains("Listing them."), "{asked}");
    assert_ne!(super::oversize::sent_result(chain, "toolu_l"), LEFT_OUT);
}

#[test]
fn what_is_asked_from_the_fresh_start_goes_with_the_answer_it_may_speak_of() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "when is lunch?", Some(WINDOW));
    chain.at(3, 0);
    let post = json!({ "at": room_at("general"), "text": "Lunch is at noon." });
    let post = tool_use("toolu_p", "post", post);
    model_says(chain, json!([post]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    chain.at(6, 0);
    assert!(called(chain).is_empty(), "it ended on its post");
    world.mention("m2", "make it one");
    chain.at(7, 0);
    refused(chain);
    chain.at(8, 0);
    refused(chain);
    chain.at(9, 0);
    summarized(chain, "Ada asked about lunch.");
    let asked = asks_a_turn(chain);
    assert!(asked.contains("make it one"), "{asked}");
    assert!(asked.contains("Lunch is at noon."), "{asked}");
}

#[test]
fn a_turn_refused_once_its_calls_had_started_goes_with_the_input_and_keeps_its_calls() {
    let world = world();
    let chain = &world.chain;
    let thread = noted(&world);
    world.mention("m2", "and now?");
    chain.at(4, 0);
    let begun = json!({ "type": "text", "text": "Here is how to brea" });
    model_says(chain, json!([begun, lists_accounts()]), "refusal");
    chain.at(5, 0);
    let_call_run(chain, "toolu_l");
    let height = refused_for_good(chain, 6);
    gave_up_and_rests(&world, thread);
    world.mention("m3", "something else");
    chain.at(height, 0);
    assert_eq!(super::oversize::sent_result(chain, "toolu_l"), LEFT_OUT);
    let sent = sent(chain);
    assert!(sent.contains("something else"), "{sent}");
    for words in ["and now?", "how to brea"] {
        assert!(!sent.contains(words), "{words} is sent: {sent}");
    }
}

#[test]
fn a_paused_turn_whose_continuation_is_refused_is_left_out() {
    use super::server_tools::{said_on_one_account, searched_and_fetched, searcher};
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "search and fetch it", Some(WINDOW));
    chain.at(3, 0);
    let all = searched_and_fetched();
    let paused = json!(all.as_array().unwrap()[..4].to_vec());
    said_on_one_account(chain, paused, "pause_turn", 10);
    let height = refused_for_good(chain, 4);
    gave_up_and_rests(&world, thread);
    world.mention("m2", "something else");
    chain.at(height, 0);
    let sent = sent(chain);
    assert!(sent.contains("something else"), "{sent}");
    for words in ["Looking it up.", "srvtoolu_"] {
        assert!(!sent.contains(words), "{words} is sent: {sent}");
    }
}

#[test]
fn a_refused_picture_is_shown_no_more() {
    use super::pictures::{attached, grained_jpeg, last_content, mentioned, put_with};
    let world = world();
    let chain = &world.chain;
    let bytes = grained_jpeg(64, 64, 80);
    let path = "/shared/qa/shot.jpg";
    let shot = put_with(chain, path, &bytes, Default::default());
    mentioned(
        &world,
        vec![attached(path, shot, "image/jpeg", bytes.len())],
    );
    let is_image = |block: &Value| block["type"] == "image";
    assert!(last_content(chain).iter().any(is_image));
    let height = refused_for_good(chain, 3);
    world.mention("m2", "something else");
    chain.at(height, 0);
    let content = last_content(chain);
    assert!(!content.iter().any(is_image), "{content:?}");
    let sent = sent(chain);
    assert!(sent.contains(LEFT_OUT), "{sent}");
    assert!(!sent.contains("look at this"), "{sent}");
}

#[test]
fn neither_retry_nor_resume_asks_a_refused_input_again() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    let height = refused_for_good(chain, 6);
    let retried = chain.submit(signed(ADA), PROGRAM, &Op::Retry { thread });
    assert_eq!(retried.unwrap_err().code, code::WRONG_STATE);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    chain.at(height, 0);
    assert!(called(chain).is_empty());
    gave_up_and_rests(&world, thread);
}

#[test]
fn a_retry_of_what_an_older_harness_lists_as_stopped_lets_it_rest() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    let height = refused_for_good(chain, 6);
    as_an_older_harness_left_it(&world, thread);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    chain.at(height, 0);
    assert!(called(chain).is_empty());
    gave_up_and_rests(&world, thread);
}

#[test]
fn another_model_is_never_sent_what_the_model_refused() {
    use super::model_change::{change, destination_window};
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    let height = refused_for_good(chain, 6);
    change(&world, thread, false);
    chain.at(height, 0);
    destination_window(chain, WINDOW);
    let (request, _) = open_request(chain);
    let asked = provider_body(chain, &request);
    assert_eq!(asked["model"], "claude-next");
    let sent = asked["messages"].to_string();
    assert!(sent.contains(LEFT_OUT), "{sent}");
    assert!(!sent.contains("and now?"), "{sent}");
}

#[test]
fn a_fork_leaves_out_what_its_source_does() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    let height = refused_for_good(chain, 6);
    world.mention("m3", "something else");
    chain.at(height, 0);
    answers(chain, "Sure.");
    let fork = Op::ForkThread { agent: world.agent };
    let fork = chain.submit(signed(ADA), PROGRAM, &fork).unwrap();
    let fork: u64 = abi::decode(&fork).unwrap();
    let newest = thread_row(chain, fork).frames;
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let left_out = |thread: u64| -> Vec<u64> {
        (1..=newest)
            .filter(|seq| REFUSED.has(&ctx, &(thread, *seq)))
            .collect()
    };
    assert_eq!(
        left_out(thread).len(),
        2,
        "the input, and the turn before it"
    );
    assert_eq!(left_out(fork), left_out(thread));
}

#[test]
fn the_agent_that_looks_a_refused_input_up_reads_the_note() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    let height = refused_for_good(chain, 6);
    let bodies = frames(chain, thread);
    let at = bodies
        .iter()
        .position(|body| body.text().contains("and now?"));
    let refused = at.expect("the conversation keeps it") + 1;
    world.mention("m3", "what did I ask before?");
    chain.at(height, 0);
    let read = tool_use("toolu_r", "thread_read", json!({ "frame": refused }));
    let search = tool_use("toolu_s", "thread_search", json!({ "pattern": "now?" }));
    model_says(chain, json!([read, search]), "tool_use");
    chain.at(height + 1, 0);
    let_call_run(chain, "toolu_r");
    let_call_run(chain, "toolu_s");
    let (read, failed) = result_of(chain, thread, "toolu_r");
    assert!(!failed, "{read}");
    assert!(read.contains(LEFT_OUT), "{read}");
    assert!(!read.contains("and now?"), "{read}");
    let (found, failed) = result_of(chain, thread, "toolu_s");
    assert!(!failed, "{found}");
    let found: Value = serde_json::from_str(&found).unwrap();
    let hits = found["hits"].as_array().unwrap();
    assert!(hits.iter().all(|hit| hit["frame"] != refused), "{hits:?}");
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

pub(super) fn refused_twice(world: &World) -> u64 {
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
    assert!(asked.contains("Noted."), "{asked}");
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
    chain.at(200, 0);
    assert!(called(chain).is_empty(), "harness does not go on trying");
    gave_up_and_rests(&world, thread);
    world.mention("m3", "something else");
    chain.at(201, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Sure." }]),
        "end_turn",
    );
    assert_eq!(turns(chain, thread), 2);
    assert!(!has_a_fresh_start(chain, thread));
}

const HEARD_SINCE: [&str; 2] = ["one more thing", "what is for lunch?"];

fn holds_none_of(asked: &str, words: &[&str]) {
    for words in words {
        assert!(!asked.contains(words), "{words} is asked: {asked}");
    }
}

/// One message is heard once the model refused, and one while the fresh start compacts. The refused one
/// is asked from the summary as it returns.
fn heard_while_the_refused_input_is_asked_again(world: &World) {
    let chain = &world.chain;
    let [first, second] = HEARD_SINCE;
    world.post_owing(ADA, "general", "m2", &world.asks("and now?"));
    chain.at(4, 0);
    refused(chain);
    world.post_owing(ADA, "general", "m3", &world.asks(first));
    holds_none_of(&asks_a_turn(chain), &HEARD_SINCE);
    chain.at(5, 0);
    refused(chain);
    world.post_owing(ADA, "general", "m4", &world.asks(second));
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    let asked = asks_a_turn(chain);
    assert!(asked.contains("and now?"), "{asked}");
    holds_none_of(&asked, &HEARD_SINCE);
}

#[test]
fn what_is_heard_once_the_model_refused_is_answered_though_that_input_is_given_up() {
    let world = world();
    let chain = &world.chain;
    let thread = noted(&world);
    heard_while_the_refused_input_is_asked_again(&world);
    let owed = owed_lines(chain, world.agent);
    let heard_since = &owed[1..];
    assert_eq!(heard_since.len(), HEARD_SINCE.len());
    chain.at(7, 0);
    refused(chain);
    let told = told_where_asked(&world, thread, 7);
    assert_eq!(told, (Status::Failed, NOT_ANSWERED.to_owned()));
    assert_eq!(owed_lines(chain, world.agent), heard_since);
    chain.at(8, 0);
    let asked = asks_a_turn(chain);
    for words in HEARD_SINCE {
        assert!(asked.contains(words), "{words} is not asked: {asked}");
    }
    holds_none_of(&asked, &["and now?"]);
    assert_eq!(thread_row(chain, thread).held, 0);
}

#[test]
fn what_is_heard_once_the_model_refused_is_asked_after_an_answer_from_the_fresh_start() {
    let world = world();
    let chain = &world.chain;
    let thread = noted(&world);
    heard_while_the_refused_input_is_asked_again(&world);
    chain.at(7, 0);
    answers(chain, "Here.");
    chain.at(8, 0);
    let asked = asks_a_turn(chain);
    for words in HEARD_SINCE {
        assert!(asked.contains(words), "{words} is not asked: {asked}");
    }
    assert_eq!(thread_row(chain, thread).held, 0);
}

#[test]
fn a_refused_input_is_asked_from_the_fresh_start_with_what_the_conversation_runs_on() {
    let world = world();
    let chain = &world.chain;
    super::network_context::told_of_a_network(chain);
    refused_twice(&world);
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    let asked = asks_a_turn(chain);
    assert!(asked.contains("A test network."), "{asked}");
    assert!(asked.contains("and now?"), "{asked}");
}

#[test]
fn a_conversation_closed_before_it_asks_a_refused_input_again_keeps_what_it_heard_since() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    let request = asks_a_summary(chain);
    chain.at(6, 0);
    cut_with_no_event(chain, &request);
    world.mention("m3", "one more thing");
    let heard = |body: &Body| body.text().contains("one more thing");
    assert!(!frames(chain, thread).iter().any(heard), "it waits");
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    chain.at(8, 0);
    assert!(frames(chain, thread).iter().any(heard), "its record has it");
    assert_eq!(thread_row(chain, thread).held, 0);
}

#[test]
fn an_agent_that_reads_the_conversation_is_not_shown_what_the_model_refused() {
    use super::sight::asked_as;
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice(&world);
    refused_for_good(chain, 6);
    let ranger = super::accounts::agent_on(&world, "Ranger", MODEL, PROVIDER);
    let whole = Query::FramesFrom {
        thread,
        from: 1,
        page: PageRequest::every(),
    };
    let read_by = |reader: &[u8]| {
        let Reply::Frames(page) = asked_as(&world, reader, &whole) else {
            panic!("harness answers frames")
        };
        let texts = page.items.iter().map(|frame| frame.body.text());
        texts.collect::<Vec<String>>().join("\n")
    };
    let by_a_person = read_by(ADA);
    assert!(by_a_person.contains("and now?"), "{by_a_person}");
    assert!(!by_a_person.contains(KEPT_FROM_AGENTS), "{by_a_person}");
    for agent in [ranger, world.agent] {
        let by_an_agent = read_by(&key_of(agent));
        assert!(!by_an_agent.contains("and now?"), "{by_an_agent}");
        assert!(by_an_agent.contains(KEPT_FROM_AGENTS), "{by_an_agent}");
        assert!(by_an_agent.contains("remember the plan"), "{by_an_agent}");
    }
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
    assert_eq!(told_who_waits(chain, thread, 4), []);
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

#[test]
fn an_agent_that_waits_hears_only_that_no_answer_is_coming_and_is_owed_none() {
    let world = world();
    let chain = &world.chain;
    let thread = noted(&world);
    agent_says(chain, "m2", &format!("<@{}> and now?", world.agent));
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    refused_in_a_row(chain);
    assert_eq!(
        told_who_waits(chain, thread, 5),
        [],
        "it can do nothing about a conversation being shortened"
    );
    assert_eq!(room_notice(chain, thread, 5), None);
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    chain.at(7, 0);
    refused(chain);
    let told = told_who_waits(chain, thread, 7);
    let [told] = &told[..] else {
        panic!("it is told where it asked: {told:?}")
    };
    let asked = line(chain, "m2".into()).unwrap();
    assert_eq!(told.thread, Some(asked.seq));
    let notice = told.notice().unwrap();
    assert_eq!(
        (notice.status, notice.detail.as_str()),
        (Status::Failed, NOT_ANSWERED)
    );
    assert!(notice.concerns.is_empty(), "no person is told");
    assert_eq!(room_notice(chain, thread, 7), None, "it is told once");
    assert!(owed_lines(chain, world.agent).is_empty());
}

fn said_beside_the_refused_one(world: &World, key: &[u8], id: &str, text: &str) {
    let asked = line(&world.chain, "m2".into()).unwrap();
    super::handoff::said_in_thread(world, key, asked.seq, id, text);
}

#[test]
fn a_message_heard_while_the_refused_request_is_out_is_still_owed_and_asked_next() {
    let world = world();
    let chain = &world.chain;
    let thread = refused_twice_with_a_person_waiting(&world);
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    asks_a_turn(chain);
    let asks = format!("<@{}> what is for lunch?", world.agent);
    said_beside_the_refused_one(&world, ADA, "m3", &asks);
    let [_, heard_since] = owed_lines(chain, world.agent)[..] else {
        panic!("both are owed an answer")
    };
    chain.at(7, 0);
    refused(chain);
    let told = told_where_asked(&world, thread, 7);
    assert_eq!(told, (Status::Failed, NOT_ANSWERED.to_owned()));
    assert_eq!(owed_lines(chain, world.agent), [heard_since]);
    chain.at(8, 0);
    let asked = asks_a_turn(chain);
    assert!(asked.contains("what is for lunch?"), "{asked}");
    assert!(!asked.contains("and now?"), "{asked}");
}

#[test]
fn an_agent_that_waits_for_another_answer_there_is_handed_its_turn_by_that_one() {
    let world = world();
    let chain = &world.chain;
    let ranger = super::accounts::agent_on(&world, "Ranger", MODEL, PROVIDER);
    let key = key_of(ranger);
    noted(&world);
    let asks = format!("<@{}> and now?", world.agent);
    world.post_owing(&key, "general", "m2", &asks);
    refused_in_a_row(chain);
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    let asks = format!("<@{}> what is for lunch?", world.agent);
    said_beside_the_refused_one(&world, &key, "m3", &asks);
    chain.at(7, 0);
    refused(chain);
    let waits = || {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        crate::posted::handed_by(&ctx, ranger).unwrap().len()
    };
    let has_a_turn = || {
        let page = PageRequest::every();
        let asked = Query::Threads {
            agent: ranger,
            page,
        };
        let Reply::Threads(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("harness answers threads")
        };
        !page.items.is_empty()
    };
    assert_eq!(owed_lines(chain, world.agent).len(), 1);
    assert_eq!((waits(), has_a_turn()), (1, false));
    said_beside_the_refused_one(&world, &key_of(world.agent), "a1", "Soup.");
    assert!(owed_lines(chain, world.agent).is_empty());
    assert_eq!((waits(), has_a_turn()), (0, true));
}

#[test]
fn an_earlier_question_whose_work_goes_on_is_still_owed_once_a_later_input_is_refused() {
    let world = super::under_way::yard();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "build the Ark", Some(WINDOW));
    let its_answer = owed_lines(chain, world.agent);
    let laid = super::under_way::lay("Ark");
    super::schedule::turn(&world, 3, &[("y1", "network_call", laid)]);
    super::under_way::rests(&world, 5);
    let asks = format!("<@{}> and now?", world.agent);
    world.post_owing(ADA, "general", "m2", &asks);
    assert_eq!(owed_lines(chain, world.agent).len(), 2);
    let given_up_at = given_up_from(chain, thread, 6);
    let told = told_where_asked(&world, thread, given_up_at);
    assert_eq!(told, (Status::Failed, NOT_ANSWERED.to_owned()));
    assert_eq!(owed_lines(chain, world.agent), its_answer);
}

#[test]
fn an_earlier_question_nothing_works_on_is_asked_of_the_agent_once_a_later_input_is_refused() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let its_answer = owed_lines(chain, world.agent);
    chain.at(3, 0);
    let listing = json!({ "type": "text", "text": "Listing the files." });
    model_says(chain, json!([listing, lists_accounts()]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_l");
    let given_up_at = given_up_from(chain, thread, 5);
    let told = room_notice(chain, thread, given_up_at);
    assert_eq!(told, None, "nobody reads that no answer is coming");
    assert_eq!(owed_lines(chain, world.agent), its_answer);
    let asked = |body: &Body| {
        matches!(
            body,
            Body::Harness {
                notice: HarnessNotice::Unanswered { .. }
            }
        )
    };
    assert_eq!(
        frames(chain, thread)
            .iter()
            .filter(|body| asked(body))
            .count(),
        1
    );
    chain.at(given_up_at + 1, 0);
    assert!(sent(chain).contains(LEFT_OUT));
}

#[test]
fn every_place_that_waits_hears_that_no_answer_comes_however_many_there_are() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    let rooms: Vec<String> = (0..store::LISTED + 3)
        .map(|n| format!("room-{n}"))
        .collect();
    for room in &rooms {
        let op = chat::Op::CreateChannel {
            channel_id: room.clone(),
            name: room.clone(),
            post_policy: chat::PostPolicy::Open,
        };
        chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
        let id = format!("asked-{room}");
        world.post_owing(ADA, room, &id, &world.asks("and now?"));
    }
    let owed = owed_lines(chain, world.agent);
    assert_eq!(owed.len(), rooms.len());
    chain.at(3, 0);
    answers(chain, "Noted.");
    refused_in_a_row(chain);
    chain.at(6, 0);
    summarized(chain, "Ada set out the plan.");
    chain.at(7, 0);
    refused(chain);
    assert!(owed_lines(chain, world.agent).is_empty());
    let hears = |height: u64, status: Status| {
        let told = owed.iter().filter(|owed| {
            let told = line(chain, format!("harness-refused-{thread}-{height}-{owed}"));
            told.is_some_and(|told| told.notice().unwrap().status == status)
        });
        told.count()
    };
    assert_eq!(hears(5, Status::Running), rooms.len());
    assert_eq!(hears(7, Status::Failed), rooms.len());
}
