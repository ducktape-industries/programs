use super::final_errors::final_errors;
use super::schedule::schemed;
use super::*;

const BLOCK_MS: u64 = 30_000;
const MINUTE: u64 = 60_000;

fn waiting_with(world: &World, context: u64) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me much later", Some(WINDOW));
    chain.at(3, 3 * BLOCK_MS);
    let wait = tool_use("w1", "wait_for", json!({ "event": { "height": 100_000 } }));
    model_says_after(chain, json!([wait]), "tool_use", context);
    chain.at(4, 4 * BLOCK_MS);
    let_call_run(chain, "w1");
    chain.at(5, 5 * BLOCK_MS);
    let rest = json!([{ "type": "text", "text": "Waiting." }]);
    model_says_after(chain, rest, "end_turn", context);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(called(chain).is_empty());
    thread
}

fn first_ask(chain: &MockChain, from: u64, to: u64) -> Option<u64> {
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
    let thread = waiting_with(&world, 150_000);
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
    let thread = waiting_with(&world, 50_000);
    assert_eq!(first_ask(chain, 5, 400), None);
    assert!(!compacted(chain, thread));
}

#[test]
fn input_before_the_cache_expires_moves_the_compaction_to_the_new_expiry() {
    let world = schemed();
    let chain = &world.chain;
    let thread = waiting_with(&world, 150_000);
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
    let thread = waiting_with(&world, 150_000);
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
fn an_idle_current_conversation_with_no_wait_compacts_then_sends_the_prompt_as_it_reads_now() {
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
    let chain = &world.chain;
    let thread = waiting_with(&world, 150_000);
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
    assert_eq!(final_errors(&world).len(), 1);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (again, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(again.made + 1, (asked + 2) * BLOCK_MS);
    summarized(chain, "Waiting for block 100000.");
    assert!(compacted(chain, thread));
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(
        final_errors(&world).is_empty(),
        "the summary that lands resolves the compaction that gave up"
    );
}
