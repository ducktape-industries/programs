//! A conversation's unanswered asks in a row: each input that ends with no answer counts one, as
//! does each retry past the allowance or at a time the provider named, kept with its notice's frame
//! and the block the run began; the next answered turn or a close clears them. `FinalErrors` reads them by agent.
use agents_trait::Which;

use super::by_trait::{now, the_room, works};
use super::public_activity::{shown, work_in};
use super::*;

pub(super) fn refused_for_good() -> Vec<u8> {
    let error = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "malformed request" } });
    response(400, error)
}

pub(super) fn rate_limited() -> Vec<u8> {
    let error =
        json!({ "type": "error", "error": { "type": "rate_limit_error", "message": "Slow down" } });
    response(429, error)
}

pub(super) fn final_errors(world: &World) -> Vec<FinalError> {
    let asked = Query::FinalErrors {
        agent: world.agent,
        page: PageRequest::every(),
    };
    let Reply::FinalErrors(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
}

fn of_thread(world: &World, thread: u64) -> Option<FinalError> {
    let asked = Query::FinalError { thread };
    let Reply::FinalError(error) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("FinalError answers FinalError");
    };
    error
}

fn every_agents(chain: &MockChain) -> Vec<FinalError> {
    let asked = Query::AllFinalErrors {
        page: PageRequest::every(),
    };
    let Reply::FinalErrors(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
}

fn only(world: &World) -> FinalError {
    let errors = final_errors(world);
    let [error] = &errors[..] else {
        panic!("one conversation in final errors: {errors:?}")
    };
    error.clone()
}

fn notice_at(chain: &MockChain, thread: u64, seq: u64) -> String {
    let asked = Query::Frames {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Frames(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let frame = page.items.into_iter().find(|frame| frame.seq == seq);
    match frame.map(|frame| frame.body) {
        Some(Body::Notice { text }) => text,
        other => panic!("frame {seq} is no notice: {other:?}"),
    }
}

pub(super) fn fails(chain: &MockChain) {
    let (request, _) = open_request(chain);
    answer(chain, &request, Answer::Output(refused_for_good()));
}

#[test]
fn a_final_error_is_kept_with_its_notice_and_a_second_in_a_row_counts_two() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    assert!(final_errors(&world).is_empty(), "nothing failed yet");
    fails(chain);
    let first = only(&world);
    assert_eq!((first.thread, first.count), (thread, 1), "{first:?}");
    assert_eq!(first.since, first.height, "{first:?}");
    assert!(first.text.contains("malformed request"), "{}", first.text);
    assert_eq!(notice_at(chain, thread, first.frame), first.text);
    chain.at(4, 0);
    world.mention("m2", "still there?");
    chain.at(5, 0);
    fails(chain);
    let second = only(&world);
    assert_eq!(
        (second.thread, second.count, second.since),
        (thread, 2, first.since),
        "{second:?}"
    );
    assert!(second.frame > first.frame, "{second:?}");
    assert!(second.height > first.height, "{second:?}");
    assert_eq!(notice_at(chain, thread, second.frame), second.text);
    assert_eq!(of_thread(&world, thread).as_ref(), Some(&second));
    assert_eq!(
        of_thread(&world, thread + 1),
        None,
        "a conversation never opened"
    );
    assert_eq!(
        every_agents(chain),
        [second],
        "every agent's read holds the same row"
    );
}

#[test]
fn where_it_was_asked_shows_it_stopped_until_it_is_asked_again() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let asked = shown(chain);
    let stands = || -> Vec<(u64, ActivityState)> {
        let marks = shown(chain).into_iter();
        marks.map(|mark| (mark.conversation, mark.state)).collect()
    };
    chain.at(3, 0);
    fails(chain);
    assert_eq!(stands(), [(thread, ActivityState::Stopped)]);
    let [stopped] = &shown(chain)[..] else {
        panic!("it stands once")
    };
    assert_eq!(stopped.place, asked[0].place, "where it was asked");
    let there = works(chain, Which::At(the_room()));
    let [told] = &there[..] else {
        panic!("its screens are told of it once: {there:?}")
    };
    assert_eq!((told.conversation, told.is_at_work), (thread, false));
    let does = now(chain, thread, None);
    assert_eq!(does.does, Some(ActivityState::Stopped));
    assert_eq!(does.moved, told.rests_since);
    let writes = work_in(chain, "general", stopped.place.root());
    assert!(writes.items.is_empty(), "it writes nothing: {writes:?}");
    chain.at(4, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    assert_eq!(stands(), [(thread, ActivityState::Preparing)]);
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Back." }]),
        "end_turn",
    );
    assert!(stands().is_empty());
    assert!(works(chain, Which::At(the_room())).is_empty());
    assert_eq!(now(chain, thread, None).does, None, "it rests");
}

#[test]
fn an_answered_turn_clears_them_and_the_next_final_error_starts_a_new_run() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    fails(chain);
    assert_eq!(only(&world).count, 1);
    chain.at(4, 0);
    world.mention("m2", "again");
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Back." }]),
        "end_turn",
    );
    let cleared = final_errors(&world);
    assert!(
        cleared.is_empty(),
        "an answered turn clears them: {cleared:?}"
    );
    assert_eq!(of_thread(&world, thread), None);
    chain.at(6, 0);
    world.mention("m3", "once more");
    chain.at(7, 0);
    fails(chain);
    let run = only(&world);
    assert_eq!((run.thread, run.count), (thread, 1), "{run:?}");
    assert_eq!(run.since, run.height, "a new run begins: {run:?}");
}

#[test]
fn a_conversation_in_final_errors_that_is_closed_leaves_the_list() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    fails(chain);
    assert_eq!(only(&world).thread, thread);
    chain.at(4, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    let left = final_errors(&world);
    assert!(left.is_empty(), "a closed conversation is listed: {left:?}");
}

#[test]
fn a_busy_answer_asked_again_is_no_final_error() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let overloaded = json!({ "type": "error", "error": { "type": "overloaded_error", "message": "Overloaded" } });
    answer(chain, &request, Answer::Output(response(529, overloaded)));
    let none = final_errors(&world);
    assert!(none.is_empty(), "{none:?}");
}

#[test]
fn a_model_that_429s_forever_is_listed_and_explicit_retry_preserves_its_context() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let mut height = 3;
    for attempt in 1..=crate::resume::AUTOMATIC_RETRIES + 1 {
        chain.at(height, 0);
        let (request, _) = open_request(chain);
        answer(chain, &request, Answer::Output(rate_limited()));
        height += (1u64 << (attempt - 1)) + 1;
    }
    chain.at(height, 0);
    assert!(called(chain).is_empty());
    let stopped = only(&world);
    assert!(stopped.text.contains("3 automatic retries"));
    let does = now(chain, thread, None).does;
    assert_eq!(does, Some(ActivityState::Retrying), "asked again later");
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    chain.at(height + 1, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Back." }]),
        "end_turn",
    );
    assert!(final_errors(&world).is_empty());
}

#[test]
fn model_usage_outcomes_follow_the_actual_failure_decision_not_error_prose() {
    for message in ["ordinary failure", "terminal failure (attempt 9)"] {
        for (status, error_type, terminal) in [
            (400, "invalid_request_error", true),
            (429, "rate_limit_error", false),
        ] {
            let world = world();
            let chain = &world.chain;
            let thread = world.opened("usage", "hello", Some(WINDOW));
            let (request, _) = open_request(chain);
            chain.at(3, 40);
            let error = json!({"type":"error","error":{"type":error_type,"message":message}});
            answer(chain, &request, Answer::Output(response(status, error)));
            let Reply::Usage(page) = chain
                .query(
                    PROGRAM,
                    &Query::Usage {
                        agent: world.agent,
                        from: 0,
                        to: 41,
                        page: PageRequest::default(),
                    },
                )
                .unwrap()
            else {
                panic!()
            };
            let outcomes: Vec<_> = page
                .records
                .items
                .iter()
                .filter(|record| {
                    matches!(
                        record.kind,
                        UsageKind::Retry { .. } | UsageKind::ModelFailure { .. }
                    )
                })
                .collect();
            let [outcome] = outcomes.as_slice() else {
                panic!("{message}, terminal={terminal}: {outcomes:?}")
            };
            assert_eq!(
                matches!(outcome.kind, UsageKind::ModelFailure { .. }),
                terminal
            );
            assert_eq!(outcome.conversation, thread);
            assert_eq!((outcome.started, outcome.finished), (Some(0), Some(40)));
            if terminal {
                let error = only(&world);
                assert_eq!(outcome.frame, Some(error.frame));
            } else {
                assert!(final_errors(&world).is_empty());
            }
        }
    }
}

fn out_of_tokens(chain: &MockChain) {
    let thought = json!({ "type": "thinking", "thinking": "unfinished", "signature": "signed" });
    model_says(chain, json!([thought]), "max_tokens");
}

#[test]
fn thinking_alone_at_the_output_limit_is_asked_on_once_and_then_fails() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "Which train?", Some(WINDOW));
    let (first, _) = open_request(chain);
    let limit = provider_body(chain, &first)["max_tokens"].clone();
    chain.at(3, 0);
    out_of_tokens(chain);
    let bodies = frames(chain, thread);
    let [
        ..,
        Body::Turn {
            stop: Stop::MaxTokens,
            said,
            ..
        },
        Body::Post { text, .. },
    ] = &bodies[..]
    else {
        panic!("the turn and the word that asks it on: {bodies:?}");
    };
    assert!(matches!(said.as_slice(), [Said::Thinking { .. }]));
    assert!(text.contains(&format!("{limit} tokens")), "{text}");
    assert!(text.contains("not written or called is lost"));
    assert!(text.contains("smaller pieces"));
    let (next, _) = open_request(chain);
    let sent = provider_body(chain, &next);
    assert_eq!(sent["max_tokens"], limit);
    assert_eq!(
        sent["messages"].to_string().matches(text.as_str()).count(),
        1
    );
    assert!(final_errors(&world).is_empty());
    chain.at(4, 0);
    out_of_tokens(chain);
    assert!(called(chain).is_empty());
    let error = only(&world);
    assert_eq!(error.thread, thread);
    assert!(error.text.contains("max_tokens twice"));
    assert_eq!(notice_at(chain, thread, error.frame), error.text);
    chain.at(5, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (retried, _) = open_request(chain);
    let sent = provider_body(chain, &retried)["messages"].to_string();
    assert!(sent.contains("twice in a row"), "{sent}");
    chain.at(6, 0);
    out_of_tokens(chain);
    assert!(final_errors(&world).is_empty());
    chain.at(7, 0);
    model_says(
        chain,
        json!([{"type":"text", "text":"The express."}]),
        "end_turn",
    );
    assert!(called(chain).is_empty());
}

#[test]
fn the_room_that_asked_shows_the_continuation_and_the_stop_unless_another_input_took_its_place() {
    for another in [false, true] {
        let world = world();
        let chain = &world.chain;
        let thread = world.opened_owing("m1", "Which train?", Some(WINDOW));
        let room = chat::dm_channel_id(world.ada, world.agent);
        if another {
            let open = chat::Op::CreateDmChannel {
                counterpart: world.agent,
                name: "private".into(),
            };
            chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
            world.post_owing(ADA, &room, "direct", "From Central.");
        }
        assert_eq!(shown(chain)[0].conversation, thread);
        for (height, expected) in [(3, ActivityState::Preparing), (4, ActivityState::Stopped)] {
            chain.at(height, 0);
            out_of_tokens(chain);
            let marks = if another {
                assert!(shown(chain).is_empty());
                let at = ::conversations::Address::of(chat::room(&room));
                super::public_activity::marked(chain, at)
            } else {
                shown(chain)
            };
            let [mark] = &marks[..] else {
                panic!("one mark in the room that asked: {marks:?}");
            };
            assert_eq!(mark.conversation, thread);
            assert_eq!(mark.state, expected);
        }
        assert!(called(chain).is_empty());
    }
}

#[test]
fn input_that_arrives_during_either_cut_still_reaches_the_model_once() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "Which train?", Some(WINDOW));
    for (height, id, words) in [(3, "m2", "A morning one."), (4, "m3", "From Central.")] {
        chain.at(height, 0);
        assert_eq!(world.mention(id, words), thread);
        out_of_tokens(chain);
        let (next, _) = open_request(chain);
        let sent = provider_body(chain, &next)["messages"].to_string();
        assert_eq!(sent.matches(words).count(), 1);
        assert_eq!(sent.matches("Continue in smaller pieces").count(), 1);
    }
    chain.at(5, 0);
    model_says(
        chain,
        json!([{"type":"text", "text":"The express."}]),
        "end_turn",
    );
    assert!(called(chain).is_empty());
    let Reply::Usage(page) = chain
        .query(
            PROGRAM,
            &Query::Usage {
                agent: world.agent,
                from: 0,
                to: 1,
                page: PageRequest::every(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let failures = page.records.items.iter().filter(|record| {
        matches!(&record.kind, UsageKind::ModelFailure { reason } if reason.contains("max_tokens twice"))
    });
    assert_eq!(failures.count(), 1);
}

#[test]
fn a_turn_that_gave_up_is_asked_again_by_retry() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    answer(chain, &request, Answer::Output(refused_for_good()));
    assert_eq!(only(&world).thread, thread);
    assert!(
        called(chain).is_empty(),
        "a given-up turn asks nothing by itself"
    );
    chain.at(4, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (again, _) = open_request(chain);
    let sent = provider_body(chain, &again)["messages"].to_string();
    assert!(sent.contains("hello"), "{sent}");
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Back." }]),
        "end_turn",
    );
    assert!(final_errors(&world).is_empty());
}

#[test]
fn a_call_its_node_lost_is_asked_again_at_the_next_block_with_no_final_error() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let lost = "the halo restarted while this call was answered";
    lost_after_an_event(chain, &request, lost);
    assert!(called(chain).is_empty(), "asked again by the booked wake");
    assert!(final_errors(&world).is_empty());
    chain.at(5, 0);
    let (again, _) = open_request(chain);
    assert_ne!(again.id, request.id);
    chain.at(6, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Back." }]),
        "end_turn",
    );
    assert!(final_errors(&world).is_empty());
}

#[test]
fn retry_asks_a_retrying_conversation_at_once_and_refuses_one_with_nothing_failed() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let lost = "the halo restarted while this call was answered";
    answer(chain, &request, Answer::Lost(lost.into()));
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (again, _) = open_request(chain);
    chain.at(4, 0);
    let [still]: [Called; 1] = called(chain)
        .try_into()
        .expect("the booked re-ask asks nothing more");
    assert_eq!(still.id, again.id);
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Back." }]),
        "end_turn",
    );
    let nothing_failed = chain.submit(signed(ADA), PROGRAM, &Op::Retry { thread });
    assert!(nothing_failed.is_err());
}
