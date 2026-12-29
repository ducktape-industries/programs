//! Automatic retries: a spent allowance keeps a discoverable failure and asks again a minute
//! later, and every minute until the model answers, where background wakes don't ask early.
use super::*;

const RETRIES: u32 = 3;
const SPACING: u64 = crate::resume::RETRY_SPACING_MS;

fn errors(world: &World) -> Vec<FinalError> {
    let query = Query::FinalErrors {
        agent: world.agent,
        page: PageRequest::default(),
    };
    let Reply::FinalErrors(page) = world.chain.query(PROGRAM, &query).unwrap() else {
        panic!("final errors")
    };
    page.items
}

fn reject(chain: &MockChain) {
    rejects(chain, "pool rejected");
}

fn rejects(chain: &MockChain, why: &str) {
    let (request, _) = open_request(chain);
    let failure = json!({"type":"error","error":{"type":"rate_limit_error","message":why}});
    answer(chain, &request, Answer::Output(response(429, failure)));
}

fn exhaust(world: &World) -> (u64, u64) {
    let chain = &world.chain;
    let thread = world.opened("m1", "preserve this input", Some(WINDOW));
    let mut height = 3;
    for failure in 1..=RETRIES + 1 {
        chain.at(height, 0);
        reject(chain);
        if failure <= RETRIES {
            height += (1u64 << (failure - 1)) + 1;
        }
    }
    (thread, height)
}

#[test]
fn spent_retries_keep_a_durable_failure_and_ask_again_each_minute_with_no_person() {
    let world = world();
    super::public_activity::bind(&world);
    let chain = &world.chain;
    let (thread, height) = exhaust(&world);
    assert!(crate::state::RETRIES.has(&chain.host(PROGRAM).query(chain.env(PROGRAM)), &thread));
    let works = super::sessions::works(chain);
    assert!(works.is_empty(), "one that waits a minute is not at work");
    let row = super::under_way::stands(chain, thread);
    let its_model = harness_contract::WaitFor::Work {
        program: model::PROGRAM.into(),
        about: None,
    };
    assert_eq!((row.asking, row.waiting), (Asking::Idle, Some(its_model)));
    assert!(called(chain).is_empty());
    let listed = errors(&world);
    let [failure] = listed.as_slice() else {
        panic!("one durable failure: {listed:?}")
    };
    assert_eq!(failure.thread, thread);
    assert!(failure.text.contains("pool rejected"), "{}", failure.text);
    assert!(
        failure.text.contains("3 automatic retries"),
        "{}",
        failure.text
    );
    let query = Query::Frames {
        thread,
        page: PageRequest::default(),
    };
    let Reply::Frames(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("frames")
    };
    assert!(page.items.iter().any(|frame| frame.seq == failure.frame
        && matches!(&frame.body, Body::Notice { text } if text == &failure.text)));
    assert!(
        page.items
            .iter()
            .any(|frame| frame.body.heard_input()
                && frame.body.text().contains("preserve this input"))
    );
    let told = notices(chain, thread).len();
    chain.at(height + 1_000, SPACING - 1);
    chain.at(height + 1_001, SPACING - 1);
    assert!(
        called(chain).is_empty(),
        "blocks alone bring no retry before its minute"
    );
    let due = height + 1_002;
    chain.at(due, SPACING);
    chain.at(due + 1, SPACING);
    rejects(chain, "signed out");
    assert_eq!(
        notices(chain, thread).len(),
        told,
        "a spaced retry adds no notice"
    );
    let still = errors(&world);
    let [now] = still.as_slice() else {
        panic!("a spaced retry keeps the failure: {still:?}")
    };
    assert!(now.text.contains("signed out"), "{}", now.text);
    assert_eq!(
        (now.frame, now.since, now.count),
        (failure.frame, failure.since, failure.count + 1)
    );
    chain.at(due + 2, 2 * SPACING);
    chain.at(due + 3, 2 * SPACING);
    model_says(
        chain,
        json!([{ "type": "text", "text": "back" }]),
        "end_turn",
    );
    assert!(errors(&world).is_empty());
}

#[test]
fn resume_and_new_notifications_do_not_ask_spent_work_before_its_minute() {
    let world = world();
    let chain = &world.chain;
    let (thread, height) = exhaust(&world);
    chain.at(height + 1, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert!(
        called(chain).is_empty(),
        "Resume is also used by background programs"
    );
    world.mention("m2", "a later notification must remain available");
    assert!(
        called(chain).is_empty(),
        "ordinary notifications do not replenish retries"
    );
    assert!(!errors(&world).is_empty());
}

#[test]
fn a_successful_turn_resets_the_allowance_for_the_next_turn() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    reject(chain);
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "back" }]),
        "end_turn",
    );
    world.mention("m2", "new turn");
    let mut height = 6;
    for failure in 1..=RETRIES + 1 {
        chain.at(height, 0);
        reject(chain);
        if failure <= RETRIES {
            height += (1u64 << (failure - 1)) + 1;
        }
    }
    chain.at(height + 1, 0);
    assert!(called(chain).is_empty(), "fresh allowance also ends");
    assert_eq!(errors(&world)[0].thread, thread);
}

#[test]
fn explicit_retry_keeps_old_and_new_input_and_gets_a_fresh_allowance() {
    let world = world();
    let chain = &world.chain;
    let (thread, height) = exhaust(&world);
    world.mention("m2", "new instruction retained");
    chain.at(height + 1, 0);
    chain
        .submit(signed(BO), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let (request, _) = open_request(chain);
    let messages = provider_body(chain, &request)["messages"].to_string();
    assert!(messages.contains("preserve this input"));
    assert!(messages.contains("new instruction retained"));
    let mut height = height + 2;
    for failure in 1..=RETRIES + 1 {
        chain.at(height, 0);
        reject(chain);
        if failure <= RETRIES {
            height += (1u64 << (failure - 1)) + 1;
        }
    }
    chain.at(height + 1, 0);
    assert!(called(chain).is_empty(), "pickup is bounded too");
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    chain.at(height + 2, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "picked up" }]),
        "end_turn",
    );
    assert!(errors(&world).is_empty());
}

#[test]
fn a_success_on_its_service_asks_spent_work_again_at_once() {
    let world = world();
    let chain = &world.chain;
    let (_, height) = exhaust(&world);
    let old = errors(&world);
    let agent = accounts::agent_on(&world, "Other", MODEL, PROVIDER);
    accounts::mention_of(&world, agent, "m2", "hello");
    chain.at(height + 1, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "unrelated success" }]),
        "end_turn",
    );
    chain.at(height + 3, 0);
    let (request, _) = open_request(chain);
    let messages = provider_body(chain, &request)["messages"].to_string();
    assert!(messages.contains("preserve this input"), "{messages}");
    assert_eq!(errors(&world), old);
}

#[test]
fn a_real_booked_resume_and_its_result_do_not_replenish_exhaustion() {
    let world = schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "book then exhaust", Some(WINDOW));
    let payload = json!({ "resume": { "thread": thread } });
    schedule::turn(
        &world,
        3,
        &[(
            "b1",
            "schedule_run",
            json!({
                "height": 50, "program": PROGRAM, "op": payload,
            }),
        )],
    );
    let booked = schedule::answered(chain, thread, "b1")["entry"]
        .as_u64()
        .unwrap();
    let mut height = 5;
    for failure in 1..=RETRIES + 1 {
        chain.at(height, 0);
        reject(chain);
        if failure <= RETRIES {
            height += (1u64 << (failure - 1)) + 1;
        }
    }
    let old = errors(&world);
    chain.at(50, 0);
    chain.at(51, 0);
    let Reply::Booking(Some(booking)) = chain
        .query(PROGRAM, &Query::Booking { entry: booked })
        .unwrap()
    else {
        panic!("booked run retained")
    };
    assert!(!booking.ran.expect("actually ran").failed);
    assert!(
        frames(chain, thread)
            .iter()
            .any(|body| body.heard_input() && body.text().starts_with("harness run entry="))
    );
    assert!(called(chain).is_empty());
    assert_eq!(errors(&world), old);
}

#[test]
fn explicit_retry_cannot_reopen_a_closed_conversation_or_bypass_an_inactive_agent() {
    let world = world();
    let chain = &world.chain;
    let (thread, _) = exhaust(&world);
    identity_op(
        chain,
        ADA,
        identity::Op::Suspend {
            account: world.agent,
        },
    )
    .unwrap();
    assert_eq!(
        chain
            .submit(signed(BO), PROGRAM, &Op::Retry { thread })
            .unwrap_err()
            .code,
        code::WRONG_STATE
    );
    identity_op(
        chain,
        ADA,
        identity::Op::Resume {
            account: world.agent,
        },
    )
    .unwrap();
    identity_op(
        chain,
        ADA,
        identity::Op::SetScript {
            account: world.agent,
            script: None,
        },
    )
    .unwrap();
    assert_eq!(
        chain
            .submit(signed(BO), PROGRAM, &Op::Retry { thread })
            .unwrap_err()
            .code,
        code::WRONG_STATE
    );
    scripted(chain, world.agent, CONFIG);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    let before = called(chain);
    assert!(
        before.iter().all(|request| request.delivery
            != model::Delivery::Batches {
                deliver: crate::streamed_batch_as(thread)
            }),
        "the closed conversation asks nothing; its unanswered input goes to an heir"
    );
    assert_eq!(
        chain
            .submit(signed(BO), PROGRAM, &Op::Retry { thread })
            .unwrap_err()
            .code,
        code::WRONG_STATE
    );
    assert!(thread_row(chain, thread).closed);
    assert_eq!(
        called(chain),
        before,
        "Retry cannot alter the heir or reopen the closed thread"
    );
}

#[test]
fn transport_errors_and_5xx_share_the_same_allowance_and_spacing() {
    for transport in [false, true] {
        let world = world();
        let chain = &world.chain;
        world.opened("m1", "retain failed request", Some(WINDOW));
        let mut height = 3;
        for failure in 1..=RETRIES + 1 {
            chain.at(height, 0);
            let (request, _) = open_request(chain);
            let answer_value = if transport {
                Answer::Failed("transport unavailable".into())
            } else {
                Answer::Output(response(
                    503,
                    json!({"error":{"type":"overloaded_error","message":"service unavailable"}}),
                ))
            };
            answer(chain, &request, answer_value);
            if failure <= RETRIES {
                height += (1u64 << (failure - 1)) + 1;
            }
        }
        chain.at(height + 1_000, SPACING - 1);
        chain.at(height + 1_001, SPACING - 1);
        assert!(called(chain).is_empty());
        assert!(errors(&world)[0].text.contains("3 automatic retries"));
        chain.at(height + 1_002, SPACING);
        chain.at(height + 1_003, SPACING);
        assert_eq!(called(chain).len(), 1);
    }
}
