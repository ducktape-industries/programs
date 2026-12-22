//! A wake's end, heard: the conversation its listener names hears it is over and turns at once; one
//! closed since is told it was not delivered, and a wake that names none of the agent's own
//! conversations reaches the canonical one.
use ::program::schema::interface;
use programs::Programs;

use super::*;
use crate::HarnessNotice::WakeOver;
use crate::schema::tests::{code_with, listed, module};

fn codes(harness_code: Vec<u8>) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (chat::PROGRAM, code_with(&interface::<chat::Chat>())),
        (
            ::conversations::PROGRAM,
            code_with(&interface::<::conversations::Conversations>()),
        ),
        (files::PROGRAM, code_with(&interface::<files::Files>())),
        (PROGRAM, harness_code),
        (
            scheduler::PROGRAM,
            code_with(&interface::<scheduler::Scheduler>()),
        ),
        (egress::PROGRAM, code_with(&interface::<Egress>())),
        (
            attribution::PROGRAM,
            code_with(&interface::<attribution::Attribution>()),
        ),
        (awaits::PROGRAM, code_with(&interface::<awaits::Awaits>())),
        (wake::PROGRAM, code_with(&interface::<wake::Wake>())),
        ("valset", module(&[])),
    ]
}

pub(super) fn waking() -> World {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    listed(&world.chain, &codes(code_with(&interface::<Harness>())));
    world
}

fn says(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

fn canonical(world: &World) -> u64 {
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    model_says(&world.chain, says("Noted."), "end_turn");
    thread
}

pub(super) fn bound(world: &World) -> u64 {
    let room = chat::Op::CreateChannel {
        channel_id: "ops".into(),
        name: "ops".into(),
        post_policy: chat::PostPolicy::Open,
    };
    world
        .chain
        .submit(signed(ADA), chat::PROGRAM, &room)
        .unwrap();
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: "ops".into(),
        },
    };
    let made = world.chain.submit(signed(ADA), PROGRAM, &open).unwrap();
    let ask = format!("<@{}> wake yourself at block 10", world.agent);
    world.post(ADA, "ops", "o1", &ask);
    abi::decode(&made).unwrap()
}

fn wake_on(height: u64) -> Value {
    json!({ "wake_on": { "event": { "height": { "height": height } } } })
}

fn wake_for(listener: u64, event: Value) -> Value {
    json!({ "wake_listener": { "listener": listener, "event": event } })
}

fn told(chain: &MockChain, thread: u64) -> Vec<Body> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter(|body| body.text().contains("harness wake-over wake=1\n"))
        .collect()
}

fn armed_in_bound(world: &World) -> (u64, u64) {
    let first = canonical(world);
    let thread = bound(world);
    let at_ten = wake_for(thread, json!({ "height": { "height": 10 } }));
    let call = json!({ "program": wake::PROGRAM, "op": at_ten });
    super::schedule::turn(world, 4, &[("w1", "network_call", call)]);
    let armed = super::schedule::answered(&world.chain, thread, "w1");
    assert_eq!(armed, json!({ "ok": true, "returned": 1 }));
    world.chain.at(6, 0);
    model_says(&world.chain, says("Armed."), "end_turn");
    assert!(
        called(&world.chain).is_empty(),
        "both conversations are idle"
    );
    (first, thread)
}

#[test]
fn the_conversation_a_wakes_listener_names_hears_it_end_and_turns_at_once() {
    let world = waking();
    let chain = &world.chain;
    let (first, thread) = armed_in_bound(&world);
    chain.at(11, 0);
    let heard = told(chain, thread);
    let [
        Body::Harness {
            notice: WakeOver { what, .. },
        },
    ] = &heard[..]
    else {
        panic!("{heard:?}")
    };
    assert_eq!(what, "block 10 has come");
    assert!(
        told(chain, first).is_empty(),
        "the canonical conversation hears nothing of it"
    );
    let (request, _) = open_request(chain);
    let deliver = model::Delivery::Batches {
        deliver: crate::streamed_batch_as(thread),
    };
    assert_eq!(
        request.delivery, deliver,
        "the bound conversation asks at once"
    );
}

#[test]
fn a_wake_that_ends_after_its_conversation_closed_is_left_there_as_not_delivered() {
    let world = waking();
    let chain = &world.chain;
    let (first, thread) = armed_in_bound(&world);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    chain.at(11, 0);
    let heard = told(chain, thread);
    let [Body::Notice { text }] = &heard[..] else {
        panic!("{heard:?}")
    };
    let undelivered =
        "Not delivered, as this conversation is closed: harness wake-over wake=1\nblock 10";
    assert!(text.starts_with(undelivered), "{text}");
    assert!(told(chain, first).is_empty());
    let its_own = model::Delivery::Batches {
        deliver: crate::streamed_batch_as(thread),
    };
    let asking = called(chain).into_iter().any(|row| row.delivery == its_own);
    assert!(!asking, "the closed conversation asks nothing");
}

#[test]
fn a_wake_that_names_no_listener_reaches_the_canonical_conversation() {
    let world = waking();
    let chain = &world.chain;
    let first = canonical(&world);
    let thread = bound(&world);
    let run = json!({ "height": 7, "program": wake::PROGRAM, "op": wake_on(10) });
    super::schedule::turn(&world, 4, &[("b1", "schedule_run", run)]);
    chain.at(6, 0);
    model_says(chain, says("Booked."), "end_turn");
    chain.at(8, 0);
    let reported = frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .any(|body| body.text().starts_with("harness run entry="));
    assert!(reported, "the booked run armed the wake as the agent");
    chain.at(9, 0);
    model_says(chain, says("Done."), "end_turn");
    chain.at(11, 0);
    let heard = told(chain, first);
    let [
        Body::Harness {
            notice: WakeOver { what, .. },
        },
    ] = &heard[..]
    else {
        panic!("{heard:?}")
    };
    assert_eq!(what, "block 10 has come");
    assert!(told(chain, thread).is_empty());
    let (request, _) = open_request(chain);
    let deliver = model::Delivery::Batches {
        deliver: crate::streamed_batch_as(first),
    };
    assert_eq!(
        request.delivery, deliver,
        "the canonical conversation asks at once"
    );
}

#[test]
fn a_clear_wake_on_a_free_place_ends_inside_its_arming_and_still_reaches_its_listener() {
    let world = waking();
    let chain = &world.chain;
    let first = canonical(&world);
    let thread = bound(&world);
    let clear = json!({ "clear": { "channel_id": "ops", "thread": null } });
    let clear = wake_for(thread, clear);
    let call = json!({ "program": wake::PROGRAM, "op": clear });
    super::schedule::turn(&world, 4, &[("w1", "network_call", call)]);
    let armed = super::schedule::answered(chain, thread, "w1");
    assert_eq!(armed, json!({ "ok": true, "returned": 1 }));
    assert!(
        told(chain, first).is_empty(),
        "the canonical conversation hears nothing of it"
    );
    let heard = told(chain, thread);
    let [
        Body::Harness {
            notice: WakeOver { what, .. },
        },
    ] = &heard[..]
    else {
        panic!("{heard:?}")
    };
    assert_eq!(what, "#ops is clear");
    chain.at(6, 0);
    let (request, _) = open_request(chain);
    let deliver = model::Delivery::Batches {
        deliver: crate::streamed_batch_as(thread),
    };
    assert_eq!(request.delivery, deliver);
    let asked = provider_body(chain, &request)["messages"].to_string();
    let reads_it = asked.contains("harness wake-over wake=1\\n#ops is clear");
    assert!(reads_it, "the bound conversation reads it at once: {asked}");
}

#[test]
fn a_wake_whose_listener_is_another_agents_conversation_reaches_its_own_agents_canonical_one() {
    let world = waking();
    let chain = &world.chain;
    let first = canonical(&world);
    let thread = bound(&world);
    {
        let host = chain.host(PROGRAM);
        let ctx = host.exec(chain.env(PROGRAM));
        let mut anothers = crate::state::THREADS.get(&ctx, &first).unwrap().unwrap();
        anothers.id = 900;
        anothers.agent = world.agent + 1;
        crate::state::THREADS.put(&ctx, &900, &anothers);
    }
    let at_ten = wake_for(900, json!({ "height": { "height": 10 } }));
    let call = json!({ "program": wake::PROGRAM, "op": at_ten });
    super::schedule::turn(&world, 4, &[("w1", "network_call", call)]);
    super::schedule::answered(chain, thread, "w1");
    chain.at(6, 0);
    model_says(chain, says("Armed."), "end_turn");
    chain.at(11, 0);
    assert_eq!(told(chain, first).len(), 1);
    assert!(told(chain, thread).is_empty());
}

fn held_for_the_reset(chain: &MockChain, thread: u64) -> bool {
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("harness answers wakes")
    };
    wakes
        .iter()
        .any(|wake| matches!(wake, Wake::RetryAfter { .. }))
}

fn limited(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let failure = json!({
        "class": "limited",
        "message": "the model answered 429, rate_limit_error: limited",
        "reset": 4_000_000_000u64,
        "limit": "five_hour",
    });
    let limited = http::Response {
        status: 429,
        headers: Vec::new(),
        body: failure.to_string().into_bytes(),
    };
    answer(chain, &request, Answer::Output(abi::encode(&limited)));
}

fn named_account(row: &Called) -> Option<String> {
    let head = &row.ask.head;
    let named = head.headers.iter().find(|(key, _)| key == "x-ccs-account");
    named.map(|(_, account)| account.clone())
}

#[test]
fn a_wake_end_given_to_a_conversation_held_for_its_reset_asks_at_once_unpinned() {
    let world = waking();
    let chain = &world.chain;
    let first = canonical(&world);
    bound(&world);
    let run = json!({ "height": 7, "program": wake::PROGRAM, "op": wake_on(11) });
    super::schedule::turn(&world, 4, &[("b1", "schedule_run", run)]);
    chain.at(6, 0);
    model_says(chain, says("Booked."), "end_turn");
    chain.at(8, 0);
    chain.at(9, 0);
    model_says(chain, says("Done."), "end_turn");
    world.mention("m2", "one more thing");
    chain.at(10, 0);
    limited(chain);
    assert!(held_for_the_reset(chain, first), "held for its reset");
    assert!(called(chain).is_empty());
    chain.at(12, 0);
    assert_eq!(told(chain, first).len(), 1, "the end reached it");
    assert!(
        !held_for_the_reset(chain, first),
        "a new input ends the hold"
    );
    let deliver = model::Delivery::Batches {
        deliver: crate::streamed_batch_as(first),
    };
    let asked: Vec<Called> = called(chain)
        .into_iter()
        .filter(|row| row.delivery == deliver)
        .collect();
    let [row] = &asked[..] else {
        panic!("{} asks open for the canonical conversation", asked.len())
    };
    assert_eq!(named_account(row), None, "its service picks an account");
}
