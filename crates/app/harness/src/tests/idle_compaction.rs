use super::final_errors::final_errors;
use super::schedule::schemed;
use super::service_tools::local;
use super::*;

pub(super) const BLOCK_MS: u64 = 30_000;
const MINUTE: u64 = 60_000;

fn resting_with(world: &World, context: u64) -> u64 {
    let thread = world.opened("m1", "wake me much later", Some(WINDOW));
    comes_to_rest(&world.chain, thread, 3, context);
    thread
}

fn resting_after_an_answer(world: &World, context: u64) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m0", "hello", Some(WINDOW));
    chain.at(3, 3 * BLOCK_MS);
    let hi = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, hi, "end_turn");
    world.mention("m1", "wake me much later");
    comes_to_rest(chain, thread, 4, context);
    thread
}

pub(super) fn comes_to_rest(chain: &MockChain, thread: u64, at: u64, context: u64) {
    chain.at(at, at * BLOCK_MS);
    let seen = json!([{ "type": "text", "text": "Nothing to do yet." }]);
    model_says_after(chain, seen, "end_turn", context);
    chain.at(at + 2, (at + 2) * BLOCK_MS);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(called(chain).is_empty());
}

pub(super) fn first_ask(chain: &MockChain, from: u64, to: u64) -> Option<u64> {
    (from..=to).find(|&height| {
        chain.at(height, height * BLOCK_MS);
        !called(chain).is_empty()
    })
}

fn compacted(chain: &MockChain, thread: u64) -> bool {
    frames(chain, thread)
        .iter()
        .any(|body| matches!(body, Body::Compaction { .. }))
}

#[test]
fn an_idle_conversation_with_a_large_context_compacts_just_before_its_cache_expires() {
    let world = schemed();
    let chain = &world.chain;
    let place = super::conversations::in_room("general");
    let thread = super::conversations::bind(&world, ADA, place).unwrap();
    assert_eq!(resting_with(&world, 150_000), thread);
    super::rules::set_rules(&world, "Write in French.");
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let asked_at = asked * BLOCK_MS;
    assert!(asked_at >= 55 * MINUTE, "not before 55 minutes: {asked_at}");
    assert!(
        asked_at < 60 * MINUTE,
        "before the cache expires: {asked_at}"
    );
    summarized(chain, "Waiting for block 100000.");
    assert!(compacted(chain, thread));
    let row = thread_row(chain, thread);
    assert_eq!(row.asking, Asking::Idle);
    assert!(
        matches!(row.context, Context::Measured(tokens) if tokens < 100_000),
        "{:?}",
        row.context
    );
    assert_eq!(
        first_ask(chain, asked + 1, 500),
        None,
        "no turn and no second summary follow"
    );
}

#[test]
fn an_idle_conversation_with_a_small_context_is_left_as_it_is() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 50_000);
    assert_eq!(first_ask(chain, 5, 400), None);
    assert!(!compacted(chain, thread));
}

#[test]
fn input_before_the_cache_expires_moves_the_compaction_to_the_new_expiry() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    assert_eq!(first_ask(chain, 5, 80), None);
    let input_at = 80 * BLOCK_MS;
    world.mention("m2", "still there?");
    chain.at(81, 81 * BLOCK_MS);
    let said = json!([{ "type": "text", "text": "Still waiting." }]);
    model_says_after(chain, said, "end_turn", 150_000);
    let asked = first_ask(chain, 82, 300).expect("it compacts within the hour after the input");
    let asked_at = asked * BLOCK_MS;
    assert!(
        asked_at >= input_at + 55 * MINUTE,
        "the input refreshed the cache: {asked_at}"
    );
    assert!(asked_at < input_at + 60 * MINUTE, "{asked_at}");
    summarized(chain, "Still waiting for block 100000.");
    assert!(compacted(chain, thread));
}

#[test]
fn a_due_compaction_its_suspended_agent_cannot_run_books_nothing_more() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    let suspend = identity::Op::Suspend {
        account: world.agent,
    };
    identity_op(chain, ADA, suspend).unwrap();
    assert_eq!(first_ask(chain, 5, 600), None);
    let host = chain.host(&harness());
    let exec = host.exec(::program::MockHost::env(harness()));
    let check = crate::idle_compaction::CHECKS.get(&exec, &thread).unwrap();
    assert_eq!(check, None, "past the window nothing is booked again");
}

#[test]
fn an_idle_current_conversation_compacts_then_sends_the_prompt_as_it_reads_now() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 3 * BLOCK_MS);
    let said = json!([{ "type": "text", "text": "Hi." }]);
    model_says_after(chain, said, "end_turn", 150_000);
    let edited = Config {
        system: "Answer in French.".into(),
        ..scout()
    };
    commit(chain, ADA, CONFIG, &md(&edited));
    let asked = first_ask(chain, 4, 200).expect("it compacts within the hour");
    assert!(
        asked * BLOCK_MS >= 55 * MINUTE,
        "not before 55 minutes: {asked}"
    );
    summarized(chain, "Said hi.");
    assert!(compacted(chain, thread));
    world.mention("m2", "again");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(
        sent["system"][0]["text"], "Answer in French.",
        "after its summary the conversation is sent the prompt as it reads now"
    );
}

#[test]
fn a_failed_idle_compaction_waits_for_retry_which_compacts_again() {
    let world = schemed();
    let thread = resting_with(&world, 150_000);
    fails_then_compacts_by_retry(&world, thread);
}

#[test]
fn an_idle_compaction_that_fails_after_a_turn_ended_on_its_post_compacts_again_by_retry_too() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 3 * BLOCK_MS);
    let hi = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, hi, "end_turn");
    world.mention("m2", "tell them");
    chain.at(4, 4 * BLOCK_MS);
    let told = json!({ "at": room_at("general"), "text": "Told." });
    let topic = json!({ "topic": "telling them" });
    let calls = json!([
        tool_use("t1", "thread_topic", topic),
        tool_use("p1", "post", told)
    ]);
    model_says_after(chain, calls, "tool_use", 150_000);
    chain.at(5, 5 * BLOCK_MS);
    let_call_run(chain, "t1");
    let_call_run(chain, "p1");
    assert!(called(chain).is_empty(), "the turn ended on its post");
    fails_then_compacts_by_retry(&world, thread);
}

fn fails_then_compacts_by_retry(world: &World, thread: u64) {
    let chain = &world.chain;
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    let refused = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad summary" } });
    answer(chain, &request, Answer::Output(response(400, refused)));
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(!compacted(chain, thread));
    assert!(
        called(chain).is_empty(),
        "a given-up compaction asks nothing by itself"
    );
    assert_eq!(final_errors(world).len(), 1);
    let retried_at = asked + 200;
    assert_eq!(
        first_ask(chain, asked + 2, retried_at),
        None,
        "it is not compacted again an hour later"
    );
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(retried_at + 1, (retried_at + 1) * BLOCK_MS);
    summarized(chain, "Waiting for block 100000.");
    assert!(compacted(chain, thread));
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(
        final_errors(world).is_empty(),
        "the summary that lands resolves the compaction that gave up"
    );
}

#[test]
fn a_failed_idle_compaction_shows_no_agent_stopped_where_nothing_it_was_asked_waits() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    chain.at(3, 3 * BLOCK_MS);
    let build = tool_use("b1", "bash", json!({ "command": "cargo test" }));
    model_says_after(chain, json!([build]), "tool_use", 150_000);
    chain.at(4, 4 * BLOCK_MS);
    let_call_run(chain, "b1");
    super::started::assert_rests(chain, thread);
    let asked = first_ask(chain, 5, 200).expect("it compacts while the build runs");
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    let refused = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad summary" } });
    answer(chain, &request, Answer::Output(response(400, refused)));
    assert_eq!(final_errors(&world).len(), 1);
    let marks = super::public_activity::shown(chain);
    assert!(marks.is_empty(), "{marks:?}");
}

#[test]
fn a_conversation_whose_gather_waits_for_a_stream_alone_compacts_as_it_does_beside_a_stream() {
    let world = local(schemed());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    chain.at(3, 3 * BLOCK_MS);
    let build = json!({ "tool": "bash", "input": { "command": "cargo test" } });
    let gather = tool_use("g", "gather", json!({ "calls": [build] }));
    model_says_after(chain, json!([gather]), "tool_use", 150_000);
    chain.at(4, 4 * BLOCK_MS);
    let_call_run(chain, "g");
    chain.at(5, 5 * BLOCK_MS);
    let_call_run(chain, "g-gather-0");
    assert!(called(chain).is_empty(), "the gather waits for the build");
    first_ask(chain, 6, 200).expect("it compacts while the build runs");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_eq!(thread_row(chain, thread).open_calls, 1, "it waits still");
}

fn manages_itself(world: &World) {
    let itself = identity::Op::SetManager {
        account: world.agent,
        manager: world.agent,
    };
    identity_op(&world.chain, ADA, itself).unwrap();
}

#[test]
fn a_lost_idle_compaction_of_an_agent_that_manages_itself_asks_its_summary_again_and_no_turn() {
    let world = schemed();
    let chain = &world.chain;
    manages_itself(&world);
    let thread = resting_with(&world, 150_000);
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let (request, _) = open_request(chain);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    let lost = "the halo restarted while this call was answered";
    lost_after_an_event(chain, &request, lost);
    chain.at(asked + 3, (asked + 3) * BLOCK_MS);
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    summarized(chain, "Waiting for block 100000.");
    assert!(compacted(chain, thread));
    assert_eq!(
        first_ask(chain, asked + 4, asked + 200),
        None,
        "the lost call's own report is no input"
    );
}

#[test]
fn a_failed_idle_compaction_of_an_agent_that_manages_itself_wakes_nothing() {
    let world = schemed();
    let chain = &world.chain;
    manages_itself(&world);
    let thread = resting_with(&world, 150_000);
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    let refused = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad summary" } });
    answer(chain, &request, Answer::Output(response(400, refused)));
    assert_eq!(final_errors(&world).len(), 1);
    assert_eq!(
        first_ask(chain, asked + 2, asked + 400),
        None,
        "its own failure is no input: it asks no turn, and so no later compaction"
    );
    assert!(!compacted(chain, thread));
}

fn withdrawals_told(chain: &MockChain, thread: u64) -> usize {
    notices(chain, thread)
        .iter()
        .filter(|text| text.contains("harness withdrew the model call"))
        .count()
}

#[test]
fn a_withdrawn_idle_compaction_is_asked_again_at_once() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let (request, _) = open_request(chain);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (again, head) = open_request(chain);
    assert_ne!(again.id, request.id);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_eq!(withdrawals_told(chain, thread), 1);
    chain.at(asked + 2, (asked + 2) * BLOCK_MS);
    summarized(chain, "Waiting for block 100000.");
    assert!(compacted(chain, thread));
    assert_eq!(
        first_ask(chain, asked + 3, asked + 200),
        None,
        "a landed summary is not asked again"
    );
}

#[test]
fn a_withdrawn_idle_compaction_is_asked_once_more_ahead_of_the_input_held_meanwhile() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    world.mention("m2", "still there?");
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_eq!(withdrawals_told(chain, thread), 1);
    chain.at(asked + 2, (asked + 2) * BLOCK_MS);
    summarized(chain, "Waiting for block 100000.");
    assert!(compacted(chain, thread));
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
}

#[test]
fn a_lost_idle_compaction_is_asked_again_at_the_block_its_notice_names() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let (request, _) = open_request(chain);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    let lost = "the halo restarted while this call was answered";
    lost_after_an_event(chain, &request, lost);
    assert!(called(chain).is_empty());
    let named = format!("harness asks the model again at block {}", asked + 2);
    let told = notices(chain, thread);
    assert!(told.iter().any(|text| text.contains(&named)), "{told:?}");
    chain.at(asked + 3, (asked + 3) * BLOCK_MS);
    let (again, head) = open_request(chain);
    assert_eq!(again.made, asked + 2);
    assert_eq!(path(&head), model_wire::SUMMARY);
    summarized(chain, "Waiting for block 100000.");
    assert!(compacted(chain, thread));
    let nothing_failed = chain.submit(signed(ADA), PROGRAM, &Op::Retry { thread });
    assert_eq!(nothing_failed.unwrap_err().code, code::WRONG_STATE);
}

#[test]
fn a_conversation_whose_turn_gave_up_is_left_uncompacted_and_retry_asks_its_input_again() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    world.mention("m2", "still there?");
    chain.at(6, 6 * BLOCK_MS);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let refused = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "malformed request" } });
    answer(chain, &request, Answer::Output(response(400, refused)));
    assert_eq!(final_errors(&world).len(), 1);
    assert_eq!(
        first_ask(chain, 7, 400),
        None,
        "harness asks nothing more until new input or Retry"
    );
    assert_eq!(final_errors(&world).len(), 1, "the failure stays listed");
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let sent = Value::Array(sent_messages(chain)).to_string();
    assert!(sent.contains("still there?"), "{sent}");
}

fn refused_until_nothing_is_left_to_cover(chain: &MockChain, thread: u64, from: u64) -> Vec<u64> {
    let mut covered: Vec<u64> = Vec::new();
    let mut height = from;
    while let Asking::Compacting { through } = thread_row(chain, thread).asking {
        assert!(
            covered.last().is_none_or(|before| through < *before),
            "{through} covers no less than {covered:?}"
        );
        covered.push(through);
        height += 1;
        chain.at(height, height * BLOCK_MS);
        refused_as_too_long(chain);
    }
    covered
}

#[test]
fn an_idle_compaction_refused_to_the_end_leaves_no_error_and_waits_for_the_next_input() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_after_an_answer(&world, 150_000);
    let asked = first_ask(chain, 6, 200).expect("it compacts within the hour");
    let covered = refused_until_nothing_is_left_to_cover(chain, thread, asked);
    assert!(covered.len() > 1, "it is asked again: {covered:?}");
    let over = asked + covered.len() as u64;
    assert!(final_errors(&world).is_empty());
    let told = notices(chain, thread);
    assert!(
        told.iter()
            .any(|text| text.contains("no settled prefix fits")),
        "{told:?}"
    );
    assert_eq!(
        first_ask(chain, over + 1, over + 400),
        None,
        "the same words would be refused again, so it is not asked each hour"
    );
    world.mention("m2", "still there?");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
}

#[test]
fn an_idle_compaction_refused_after_a_wait_the_model_named_leaves_no_error() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_after_an_answer(&world, 150_000);
    let asked = first_ask(chain, 6, 200).expect("it compacts within the hour");
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    let reset = (asked + 4) * BLOCK_MS / 1000;
    super::resume::limited_until(chain, &reset.to_string());
    assert_eq!(final_errors(&world).len(), 1, "the wait is listed");
    let again = first_ask(chain, asked + 2, asked + 10).expect("it is asked at the reset");
    refused_until_nothing_is_left_to_cover(chain, thread, again);
    assert!(final_errors(&world).is_empty());
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let row = thread_row(chain, thread);
    assert!(
        !crate::failures::unresolved(&ctx, &row).unwrap(),
        "nothing of the ask that ended still counts as failing"
    );
}

#[test]
fn an_idle_compaction_no_node_reached_is_asked_again_with_nobody_pressing() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let (request, _) = open_request(chain);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    super::compaction_progress::cut_with_no_event(chain, &request);
    super::compaction_progress::asks_its_summary_again(&world, thread, &request);
    assert!(called(chain).is_empty(), "nothing waited behind it");
}

#[test]
fn the_input_held_behind_an_idle_compaction_with_nothing_left_to_cover_is_asked() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_after_an_answer(&world, 150_000);
    let asked = first_ask(chain, 6, 200).expect("it compacts within the hour");
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    world.mention("m2", "still there?");
    let covered = refused_until_nothing_is_left_to_cover(chain, thread, asked + 1);
    assert!(covered.len() > 1, "it is asked again: {covered:?}");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    assert!(final_errors(&world).is_empty());
}

#[test]
fn the_input_held_behind_an_idle_compaction_that_fails_is_asked_uncompacted() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let (request, _) = open_request(chain);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    world.mention("m2", "still there?");
    let refused = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad summary" } });
    answer(chain, &request, Answer::Output(response(400, refused)));
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let sent = Value::Array(sent_messages(chain)).to_string();
    assert!(sent.contains("still there?"), "{sent}");
    let told = notices(chain, thread);
    assert!(
        told.iter()
            .any(|text| text.ends_with(crate::turns::COMPACTION_PASSED_OVER)),
        "{told:?}"
    );
    assert!(final_errors(&world).is_empty());
}

#[test]
fn an_idle_compaction_too_large_for_the_service_is_asked_again_with_its_largest_input_left_out() {
    let world = schemed();
    let chain = &world.chain;
    let thread = resting_with(&world, 150_000);
    let asked = first_ask(chain, 5, 200).expect("it compacts within the hour");
    let (request, _) = open_request(chain);
    chain.at(asked + 1, (asked + 1) * BLOCK_MS);
    let refused = json!({ "type": "error", "error": { "type": "request_too_large", "message": "too many bytes" } });
    answer(chain, &request, Answer::Output(response(413, refused)));
    let (again, head) = open_request(chain);
    assert_ne!(again.id, request.id);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(asked + 2, (asked + 2) * BLOCK_MS);
    summarized(chain, "Waiting for block 100000.");
    assert!(compacted(chain, thread));
    assert!(final_errors(&world).is_empty());
}
