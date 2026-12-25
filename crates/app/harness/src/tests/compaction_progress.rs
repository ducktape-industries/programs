use super::stranded::{listed_world, updated};
use super::*;

fn compacting(world: &World) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "one", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Ok one." }]),
        "end_turn",
    );
    world.mention("m2", "two");
    chain.at(4, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Ok two." }]),
        "end_turn",
    );
    world.mention("m3", "three");
    chain.at(5, 0);
    refused_as_too_long(chain);
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
    thread
}

pub(super) fn errors(world: &World) -> Vec<FinalError> {
    let Reply::FinalErrors(page) = world
        .chain
        .query(
            PROGRAM,
            &Query::FinalErrors {
                agent: world.agent,
                page: PageRequest::every(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    page.items
}

pub(super) fn cut_with_no_event(chain: &MockChain, request: &Called) {
    let end = model::Op::End {
        id: request.id,
        events: 0,
        end: model::End::Cut("connection error: timed out".into()),
    };
    by_node(chain, &end).unwrap();
}

pub(super) fn asks_its_summary_again(world: &World, thread: u64, request: &Called) {
    let chain = &world.chain;
    assert!(
        errors(world).is_empty(),
        "a call asked again is no final error"
    );
    assert!(called(chain).is_empty(), "it is asked at the next block");
    chain.at(chain.env(PROGRAM).height + 2, chain.env(PROGRAM).time);
    let (again, head) = open_request(chain);
    assert_ne!(again.id, request.id);
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(again.made + 1, chain.env(PROGRAM).time);
    summarized(chain, "summary after retry");
    assert!(thread_row(chain, thread).summary.is_some());
    assert!(errors(world).is_empty());
}

fn retryable_summary(answered: Answer) {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let before = thread_row(chain, thread);
    let (request, _) = open_request(chain);
    let failed_at = request.made + 1;
    chain.at(failed_at, 0);
    answer(chain, &request, answered);
    let waiting = thread_row(chain, thread);
    assert_eq!(
        waiting.seen, before.seen,
        "retry preserves unanswered input"
    );
    assert_eq!(waiting.base, before.base);
    assert_eq!(waiting.summary, before.summary);
    assert_eq!(waiting.compact_before, before.compact_before);
    assert!(errors(&world).is_empty(), "transient failure is not final");
    assert!(called(chain).is_empty(), "retry is not immediate");
    chain.at(failed_at + 2, 0);
    let (retry, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_ne!(retry.id, request.id);
    assert_eq!(body(chain, &retry), body(chain, &request));
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
    chain.at(retry.made + 1, 0);
    summarized(chain, "summary after retry");
    assert!(thread_row(chain, thread).summary.is_some());
    assert!(errors(&world).is_empty());
}

#[test]
fn a_rate_limited_summary_retries_the_same_prefix() {
    retryable_summary(Answer::Output(response(
        429,
        json!({
            "type": "error", "error": {"type": "rate_limit_error", "message": "busy"}
        }),
    )));
}

#[test]
fn an_overloaded_summary_retries_the_same_prefix() {
    retryable_summary(Answer::Output(response(
        503,
        json!({
            "type": "error", "error": {"type": "overloaded_error", "message": "busy"}
        }),
    )));
}

#[test]
fn a_summary_the_service_failed_retries_the_same_prefix() {
    retryable_summary(Answer::Failed("temporary service outage".into()));
}

#[test]
fn a_silent_summary_waits_with_no_deadline() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    chain.at(request.made + 10_000, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
    let held: Vec<u64> = called(chain).iter().map(|row| row.id).collect();
    assert_eq!(held, [request.id]);
    assert!(errors(&world).is_empty());
}

#[test]
fn a_cut_summary_stream_commits_nothing_and_is_asked_again_ahead_of_the_input_held() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let before = thread_row(chain, thread);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    event(chain, &request, 0, summary("must not commit after cut"));
    world.mention("held", "held input waits for the summary");
    by_node(
        chain,
        &model::Op::End {
            id: request.id,
            events: 1,
            end: model::End::Cut("upstream disconnected".into()),
        },
    )
    .unwrap();
    let waiting = thread_row(chain, thread);
    assert_eq!(waiting.summary, before.summary);
    assert_eq!(waiting.base, before.base);
    assert_eq!(waiting.compact_before, before.compact_before);
    assert_eq!((waiting.asking, waiting.held), (Asking::Idle, 0));
    assert!(waiting.due(), "its input still waits for an answer");
    asks_its_summary_again(&world, thread, &request);
    let (turn, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    assert!(body(chain, &turn).to_string().contains("held input waits"));
}

#[test]
fn a_summary_no_node_reached_is_asked_again() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    cut_with_no_event(chain, &request);
    asks_its_summary_again(&world, thread, &request);
}

#[test]
fn a_summary_a_harness_update_cut_off_and_model_no_longer_holds_is_asked_again() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    updated(chain, request.made + 1);
    chain.cancel_parked(PROGRAM);
    cut_with_no_event(chain, &request);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let told = notices(chain, thread);
    assert!(
        told.iter()
            .any(|text| text.contains("harness's code changed")),
        "{told:?}"
    );
    asks_its_summary_again(&world, thread, &request);
}

#[test]
fn a_summary_asks_for_event_delivery_so_progress_refreshes_its_wait() {
    let world = world();
    compacting(&world);
    let (request, _) = open_request(&world.chain);
    assert!(matches!(request.delivery, model::Delivery::Events { .. }));
}

fn event(chain: &MockChain, request: &Called, seq: u64, data: Vec<u8>) {
    let event = model::Event {
        id: request.id,
        seq,
        data,
    };
    by_node(chain, &model::Op::Events(vec![event])).unwrap();
}

fn finish(chain: &MockChain, request: &Called, events: u64) {
    by_node(
        chain,
        &model::Op::End {
            id: request.id,
            events,
            end: model::End::Complete(abi::encode(&http::Response {
                status: 200,
                headers: vec![("content-type".into(), "text/event-stream".into())],
                body: Vec::new(),
            })),
        },
    )
    .unwrap();
}

fn summary(text: &str) -> Vec<u8> {
    model_wire::summary_sse(&model_wire::SummaryEvent::Summary(model_wire::Summarized {
        model: None,
        usage: None,
        text: text.into(),
        sealed: None,
        lane: model_wire::Lane::of(model_wire::anthropic::PROVIDER, MODEL),
        tokens: 5,
    }))
    .unwrap()
    .into_bytes()
}

#[test]
fn a_summary_lands_however_long_its_events_take_and_only_the_completed_stream_commits() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let before = thread_row(chain, thread);
    let (request, _) = open_request(chain);
    let mut height = request.made;
    let events = [
        b": upstream thinking\n\n".to_vec(),
        b": upstream delta\n\n".to_vec(),
        summary("the plan"),
    ];
    for (seq, data) in events.into_iter().enumerate() {
        height += 1_000;
        chain.at(height, 0);
        event(chain, &request, seq as u64, data);
        assert_eq!(thread_row(chain, thread).summary, before.summary);
        assert_eq!(thread_row(chain, thread).base, before.base);
    }
    world.mention("held", "carry on after the summary");
    finish(chain, &request, 3);
    let after = thread_row(chain, thread);
    assert!(after.summary.is_some());
    assert!(after.base > before.base);
    assert_eq!(after.held, 0);
    assert!(errors(&world).is_empty());
    assert_eq!(path(&open_request(chain).1), model_wire::TURN);
    chain.at(height + 1, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "finished" }]),
        "end_turn",
    );
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
}

#[test]
fn a_gap_in_a_summary_stream_commits_no_partial_summary_and_is_asked_again() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let before = thread_row(chain, thread);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    event(chain, &request, 0, b": progress\n\n".to_vec());
    let gapped = Op::Streamed {
        thread,
        event: model::Event {
            id: request.id,
            seq: 2,
            data: summary("must not commit"),
        },
    };
    chain
        .submit(Origin::Program(model::PROGRAM.into()), PROGRAM, &gapped)
        .unwrap();
    event(chain, &request, 1, b": missing event\n\n".to_vec());
    event(chain, &request, 2, summary("must not commit"));
    finish(chain, &request, 3);
    let after = thread_row(chain, thread);
    assert_eq!((after.summary, after.base), (before.summary, before.base));
    assert_eq!(after.asking, Asking::Idle);
    asks_its_summary_again(&world, thread, &request);
}

#[test]
fn a_summary_restart_discards_the_old_terminal_and_repeats_do_not_replace_the_new_one() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    event(chain, &request, 0, summary("old"));
    event(chain, &request, 0, b": restart\n\n".to_vec());
    event(chain, &request, 1, summary("new"));
    event(chain, &request, 1, summary("duplicate"));
    finish(chain, &request, 2);
    let summaries: Vec<_> = frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Compaction { block, .. } => Some(block),
            _ => None,
        })
        .collect();
    assert_eq!(summaries.len(), 1);
    assert!(summaries[0].contains("new"));
    assert!(!summaries[0].contains("old"));
    assert!(errors(&world).is_empty());
}

#[test]
fn a_completed_stream_without_a_summary_is_asked_again() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    event(chain, &request, 0, b": progress\n\n".to_vec());
    finish(chain, &request, 1);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    asks_its_summary_again(&world, thread, &request);
}

#[test]
fn real_summary_overflow_still_backs_off_and_exhaustion_leaves_the_prefix_out() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    let through = match thread_row(chain, thread).asking {
        Asking::Compacting { through } => through,
        _ => panic!(),
    };
    chain.at(request.made + 1, 0);
    let overflow = model_wire::SummaryEvent::Failed(model_wire::Failure::new(
        model_wire::Class::Overflow,
        "too long",
    ));
    event(
        chain,
        &request,
        0,
        model_wire::summary_sse(&overflow).unwrap().into_bytes(),
    );
    finish(chain, &request, 1);
    assert_eq!(thread_row(chain, thread).compact_before, Some(through));
    assert!(errors(&world).is_empty());
    let (smaller, _) = open_request(chain);
    chain.at(smaller.made + 1, 0);
    refused_as_too_long(chain);
    let row = thread_row(chain, thread);
    assert!(row.summary.is_some());
    assert_eq!((row.base, row.compact_before), (through + 1, None));
    assert!(errors(&world).is_empty());
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
}

#[test]
fn a_failed_summary_stream_is_asked_again_and_its_turn_follows() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    let failure = model_wire::SummaryEvent::Failed(model_wire::Failure::new(
        model_wire::Class::Dropped,
        "upstream cut",
    ));
    event(
        chain,
        &request,
        0,
        model_wire::summary_sse(&failure).unwrap().into_bytes(),
    );
    finish(chain, &request, 1);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    asks_its_summary_again(&world, thread, &request);
    let (next, _) = open_request(chain);
    chain.at(next.made + 1, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "answered" }]),
        "end_turn",
    );
    assert!(errors(&world).is_empty());
}

#[test]
fn data_after_a_summary_terminal_commits_no_summary_and_is_asked_again() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    event(chain, &request, 0, summary("not committed"));
    event(chain, &request, 1, summary("extra terminal"));
    finish(chain, &request, 2);
    assert_eq!(thread_row(chain, thread).summary, None);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    asks_its_summary_again(&world, thread, &request);
}

#[test]
fn a_summary_after_a_tool_result_that_no_answer_came_for_is_asked_again_by_itself() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "one", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Ok one." }]),
        "end_turn",
    );
    world.mention("m2", "two");
    chain.at(4, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Ok two." }]),
        "end_turn",
    );
    world.mention("m3", "write it down");
    chain.at(5, 0);
    let listen = json!({ "listen": { "resource": chat::room("general"), "listening": true } });
    let write = json!({ "program": ::conversations::PROGRAM, "op": listen });
    let writes = tool_use("w1", "network_call", write);
    model_says_after(chain, json!([writes]), "tool_use", WINDOW);
    chain.at(6, 0);
    let_call_run(chain, "w1");
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Compacting { .. }
    ));
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    let cut = model_wire::SummaryEvent::Failed(model_wire::Failure::new(
        model_wire::Class::Dropped,
        "the summary's stream was cut",
    ));
    event(
        chain,
        &request,
        0,
        model_wire::summary_sse(&cut).unwrap().into_bytes(),
    );
    finish(chain, &request, 1);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    asks_its_summary_again(&world, thread, &request);
    let (turn, _) = open_request(chain);
    chain.at(turn.made + 1, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Written." }]),
        "end_turn",
    );
    assert!(errors(&world).is_empty());
}

#[test]
fn retry_withdraws_a_silent_summary_and_asks_it_again() {
    let world = world();
    let chain = &world.chain;
    let thread = compacting(&world);
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    chain.at(request.made + 3, 0);
    let (again, head) = open_request(chain);
    assert_ne!(again.id, request.id, "the withdrawn summary is asked again");
    assert_eq!(path(&head), model_wire::SUMMARY);
    chain.at(again.made + 1, 0);
    summarized(chain, "summary after the withdrawal");
    assert!(thread_row(chain, thread).summary.is_some());
}
