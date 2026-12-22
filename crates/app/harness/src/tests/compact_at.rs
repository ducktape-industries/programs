use super::*;

fn configured(chain: &MockChain, compact_at: Option<u64>) {
    let config = Config {
        compact_at,
        ..scout()
    };
    commit(chain, ADA, CONFIG, &md(&config));
}

fn summarizes_next(world: &World) -> bool {
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    assert_eq!(thread_row(chain, thread).context, Context::Measured(1008));
    world.mention("m2", "and now?");
    let (request, _) = open_request(chain);
    provider_body(chain, &request)["compaction"] == json!({ "type": "summarize" })
}

#[test]
fn a_thread_compacts_once_its_context_reaches_the_agents_compact_at() {
    let world = world();
    configured(&world.chain, Some(1000));
    assert!(summarizes_next(&world));
}

#[test]
fn with_no_compact_at_anywhere_a_thread_compacts_only_when_the_window_is_full() {
    let world = world();
    configured(&world.chain, None);
    assert!(!summarizes_next(&world));
}

#[test]
fn a_thread_due_to_compact_summarizes_through_the_reads_its_tools_answered() {
    let world = world();
    let chain = &world.chain;
    configured(chain, Some(1000));
    super::read_tools::stacked(chain, 3);
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "pattern": "needle", "prefix": "/shared/stack/" });
    let grep = tool_use("toolu_g", "files_grep", input);
    model_says(chain, json!([grep]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_g");
    chain.at(5, 0);
    let said = json!([{ "type": "text", "text": "Found it." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m2", "and now?");
    let read = frames(chain, thread)
        .iter()
        .position(|body| matches!(body, Body::Read { .. }))
        .expect("the grep's result is a read") as u64
        + 1;
    let asking = thread_row(chain, thread).asking;
    assert!(
        matches!(asking, Asking::Compacting { through } if through >= read),
        "the summary covers the answered read at frame {read}: {asking:?}"
    );
}

#[test]
fn a_thread_due_to_compact_with_nothing_settled_to_summarize_says_so_once_and_compacts_at_the_next_input()
 {
    let world = world();
    let chain = &world.chain;
    configured(chain, Some(200));
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m2", "and now?");
    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    let deferred = || {
        frames(chain, thread)
            .iter()
            .filter(|body| {
                matches!(body, Body::Notice { text } if text == crate::turns::COMPACTION_DEFERRED)
            })
            .count()
    };
    assert_eq!(
        deferred(),
        1,
        "the summary left nothing settled, so it says so"
    );
    chain.at(5, 0);
    let said = json!([{ "type": "text", "text": "Still on it." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m3", "once more");
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
    assert_eq!(deferred(), 1, "it says so once");
}

fn deferral_notices(chain: &MockChain, thread: u64) -> usize {
    frames(chain, thread)
        .iter()
        .filter(|body| matches!(body, Body::Notice { text } if text == crate::turns::COMPACTION_DEFERRED))
        .count()
}

#[test]
fn a_thread_an_open_call_keeps_from_compacting_says_so_only_once() {
    let world = world();
    let chain = &world.chain;
    configured(chain, Some(200));
    super::read_tools::stacked(chain, 3);
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "pattern": "needle", "prefix": "/shared/stack/" });
    let grep = tool_use("toolu_g", "files_grep", input);
    model_says(chain, json!([grep]), "tool_use");
    chain.at(4, 0);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    world.mention("m2", "and now?");
    chain.at(5, 0);
    let said = json!([{ "type": "text", "text": "Waiting for the read." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m3", "anything yet?");
    chain.at(6, 0);
    summarized(chain, "Ada asked for the needle.");
    assert_eq!(
        deferral_notices(chain, thread),
        1,
        "the open read holds the cut"
    );
    chain.at(7, 0);
    let said = json!([{ "type": "text", "text": "Still waiting." }]);
    model_says_after(chain, said, "end_turn", 1000);
    world.mention("m4", "anything?");
    let asking = thread_row(chain, thread).asking;
    assert!(
        matches!(asking, Asking::Asked { .. }),
        "the read is still open, so nothing is settled to cut at: {asking:?}"
    );
    assert_eq!(
        deferral_notices(chain, thread),
        1,
        "a second deferral in a row says nothing new"
    );
}

fn due_to_compact_after(world: &World, input_tokens: u64) -> u64 {
    let chain = &world.chain;
    configured(chain, Some(1000));
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", input_tokens);
    world.mention("m2", "and now?");
    thread
}

fn unsummarized(chain: &MockChain, request_id: &str) {
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(request.made + 1, 0);
    let failed = model_wire::SummaryEvent::Failed(model_wire::Failure::new(
        model_wire::Class::Provider,
        "the model did not summarize the thread: it stopped with tool_use",
    ));
    let event = model_wire::summary_sse(&failed).unwrap().into_bytes();
    let headers = vec![("request-id".to_owned(), request_id.to_owned())];
    super::adapted::stream_whole(chain, request.id, vec![event], headers);
}

fn answered_after(chain: &MockChain, input_tokens: u64) {
    let (turn, head) = open_request(chain);
    assert_eq!(
        path(&head),
        model_wire::TURN,
        "the turn is asked uncompacted"
    );
    chain.at(turn.made + 1, 0);
    let said = json!([{ "type": "text", "text": "Here it is." }]);
    model_says_after(chain, said, "end_turn", input_tokens);
}

fn could_not_compact(chain: &MockChain, thread: u64) -> Vec<String> {
    let told = notices(chain, thread).into_iter();
    told.filter(|text| text.starts_with("the conversation could not compact"))
        .collect()
}

#[test]
fn a_compaction_at_compact_at_that_fails_inside_the_window_lets_the_turn_go_on() {
    let world = world();
    let chain = &world.chain;
    let thread = due_to_compact_after(&world, 1000);
    unsummarized(chain, "req_optional");
    let errors = super::compaction_progress::errors(&world);
    assert!(
        errors.is_empty(),
        "the turn can still be asked, so nothing is final"
    );
    let told = could_not_compact(chain, thread);
    let [said] = told.as_slice() else {
        panic!("the failure is told once: {told:?}");
    };
    assert!(said.contains("stopped with tool_use"), "{said}");
    assert!(said.contains("request-id: req_optional"), "{said}");
    assert!(
        said.ends_with(crate::turns::COMPACTION_PASSED_OVER),
        "{said}"
    );
    answered_after(chain, 1000);
    let row = thread_row(chain, thread);
    assert_eq!(row.summary, None);
    assert_eq!(row.asking, Asking::Idle);
}

#[test]
fn a_compaction_at_compact_at_too_long_to_ask_at_all_lets_the_turn_go_on() {
    let world = world();
    let chain = &world.chain;
    let thread = due_to_compact_after(&world, 1000);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(request.made + 1, 0);
    refused_as_too_long(chain);
    let told = could_not_compact(chain, thread);
    let [said] = told.as_slice() else {
        panic!("the failure is told once: {told:?}");
    };
    assert!(
        said.ends_with(crate::turns::COMPACTION_PASSED_OVER),
        "{said}"
    );
    answered_after(chain, 1000);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(super::compaction_progress::errors(&world).is_empty());
}

#[test]
fn after_a_failed_compaction_at_compact_at_inputs_go_on_uncompacted_until_the_window_needs_one() {
    let world = world();
    let chain = &world.chain;
    let thread = due_to_compact_after(&world, 1000);
    unsummarized(chain, "req_optional");
    answered_after(chain, 2000);
    world.mention("m3", "once more");
    answered_after(chain, WINDOW);
    assert_eq!(
        could_not_compact(chain, thread).len(),
        1,
        "the failed compaction is not asked again"
    );
    world.mention("m4", "and again");
    let (request, head) = open_request(chain);
    assert_eq!(
        path(&head),
        model_wire::SUMMARY,
        "the next answer would not fit, so it compacts"
    );
    chain.at(request.made + 1, 0);
    summarized(chain, "Ada set out the plan.");
    assert!(thread_row(chain, thread).summary.is_some());
    assert!(super::compaction_progress::errors(&world).is_empty());
}

#[test]
fn a_failed_compaction_the_window_needs_is_one_final_error_naming_its_stop_reason() {
    let world = world();
    let chain = &world.chain;
    let thread = due_to_compact_after(&world, WINDOW);
    unsummarized(chain, "req_needed");
    let errors = super::compaction_progress::errors(&world);
    let [error] = errors.as_slice() else {
        panic!("one final error: {errors:?}");
    };
    assert!(
        error.text.contains("stopped with tool_use"),
        "{}",
        error.text
    );
    assert!(
        error.text.contains("request-id: req_needed"),
        "{}",
        error.text
    );
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(
        called(chain).is_empty(),
        "a turn the window cannot hold is not asked"
    );
}
