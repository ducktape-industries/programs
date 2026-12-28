//! Scheduled model retries retain their input and respect a finite allowance.
use super::stranded::{listed_world, updated};
use super::*;
use crate::state::THREADS;
use crate::wire::tests::{TEXT, TOOL_USE, events};

fn turns(chain: &MockChain, thread: u64) -> usize {
    let frames = frames(chain, thread);
    let turn = |body: &&Body| matches!(body, Body::Turn { .. });
    frames.iter().filter(turn).count()
}

fn calls(chain: &MockChain, thread: u64) -> Vec<CallRow> {
    let asked = Query::Calls {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Calls(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!()
    };
    page.items
}

fn hello() -> Value {
    json!([{ "type": "text", "text": "hello back" }])
}

fn fail(chain: &MockChain, request: &Called) {
    let failed = Answer::Failed("this node does not serve ccs".into());
    answer(chain, &request, failed);
}

#[test]
fn a_model_call_the_node_failed_is_asked_again_at_the_next_block_and_answered_once() {
    failed_call_is_asked_again_once(world());
}

#[test]
fn a_failed_model_call_is_asked_again_under_any_id_harness_is_seated_at() {
    failed_call_is_asked_again_once(world_as(ELSEWHERE));
}

fn failed_call_is_asked_again_once(world: World) {
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    fail(chain, &request);
    assert!(called(chain).is_empty(), "not at once");
    let row = thread_row(chain, thread);
    assert_eq!(
        (row.asking, row.seen, row.last_stop),
        (Asking::Idle, 0, None)
    );
    let [told]: [String; 1] = notices(chain, thread).try_into().unwrap();
    let again = "harness asks the model again at block 4 (attempt 1)";
    assert!(told.ends_with(again), "{told}");
    chain.at(4, 0);
    assert!(called(chain).is_empty(), "the wake runs as 4 ends");
    chain.at(5, 0);
    model_says(chain, hello(), "end_turn");
    let row = thread_row(chain, thread);
    assert_eq!(
        (row.asking, row.last_stop),
        (Asking::Idle, Some(Stop::EndTurn))
    );
    assert_eq!(turns(chain, thread), 1);
    assert_eq!(notices(chain, thread).len(), 1);
    assert!(called(chain).is_empty());
}

#[test]
fn a_retry_its_suspended_agent_cannot_take_is_spent_and_leaves_no_wake() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    fail(chain, &open_request(chain).0);
    let suspend = identity::Op::Suspend {
        account: world.agent,
    };
    identity_op(chain, ADA, suspend).unwrap();
    chain.at(4, 0);
    chain.at(5, 0);
    assert!(called(chain).is_empty(), "a suspended agent is not asked");
    let Reply::Wakes(wakes) = chain.query(&harness(), &Query::Wakes { thread }).unwrap() else {
        panic!()
    };
    assert_eq!(
        wakes,
        [Wake::Unseen],
        "a retry whose run is spent is no wake"
    );
    let resume = identity::Op::Resume {
        account: world.agent,
    };
    identity_op(chain, ADA, resume).unwrap();
    world.mention("m2", "are you back?");
    chain.at(6, 0);
    fail(chain, &open_request(chain).0);
    let told = notices(chain, thread);
    let again = "again at block 7 (attempt 2)";
    assert!(
        told.last().is_some_and(|told| told.ends_with(again)),
        "{told:?}"
    );
}

#[test]
fn a_retry_waits_one_block_and_a_new_input_asks_at_once() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    fail(chain, &open_request(chain).0);
    chain.at(5, 0);
    fail(chain, &open_request(chain).0);
    let told = notices(chain, thread);
    let again = "again at block 6 (attempt 2)";
    assert!(told[1].ends_with(again), "{}", told[1]);
    world.mention("m2", "are you back?");
    chain.at(6, 0);
    model_says(chain, hello(), "end_turn");
    assert_eq!(turns(chain, thread), 1);
    chain.at(8, 0);
    assert!(
        called(chain).is_empty(),
        "the old wake finds nothing to ask"
    );
}

#[test]
fn a_call_the_model_refused_is_not_asked_again_and_held_input_asks_next() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.mention("m2", "and this");
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let invalid =
        json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad" } });
    answer(chain, &request, Answer::Output(response(400, invalid)));
    let [told]: [String; 1] = notices(chain, thread).try_into().unwrap();
    assert!(!told.contains("asks the model again"), "{told}");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert!(sent.contains("and this"), "{sent}");
}

fn swapped_while_asking(world: &World) -> (u64, Called) {
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    updated(chain, request.made + 1);
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    chain.at(request.made + 3, 0);
    assert!(
        notices(chain, thread).is_empty(),
        "model still holds the call"
    );
    let asking = thread_row(chain, thread).asking;
    assert!(matches!(asking, Asking::Asked { .. }), "{asking:?}");
    (thread, request)
}

#[test]
fn a_swap_that_cut_off_an_unanswered_call_waits_on_it_again_until_model_answers_it() {
    let world = listed_world();
    let chain = &world.chain;
    let (thread, _) = swapped_while_asking(&world);
    model_says(chain, hello(), "end_turn");
    assert_eq!(
        turns(chain, thread),
        1,
        "the run that waits on it again records it"
    );
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
}

#[test]
fn a_call_a_swap_cut_off_that_ends_with_no_reply_moves_its_conversation_on() {
    let world = listed_world();
    let chain = &world.chain;
    let (thread, request) = swapped_while_asking(&world);
    lost_after_an_event(chain, &request, "the node restarted");
    assert_eq!(
        thread_row(chain, thread).asking,
        Asking::Idle,
        "the call's end reaches the run that waits on it again"
    );
    let told = notices(chain, thread);
    let lost = "the model call was lost with its node";
    assert!(told.iter().any(|text| text.contains(lost)), "{told:?}");
    chain.at(request.made + 5, 0);
    let (asked, _) = open_request(chain);
    assert_ne!(asked.id, request.id, "the model is asked again");
}

fn read_tool() -> Vec<Vec<u8>> {
    let fixture = TOOL_USE
        .replace("get_balance", "files_read")
        .replace("asset", "path")
        .replace("USDC", "/x");
    events(&fixture)
}

#[test]
fn a_swap_mid_reply_records_what_streamed_whole_and_places_its_call_once() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    for (seq, data) in (0u64..).zip(adapted::adapted(&read_tool())) {
        let id = request.id;
        let event = model::Event { id, seq, data };
        let op = NodeSaid::Events(vec![event]);
        by_node(chain, op).unwrap();
    }
    let [call]: [CallRow; 1] = calls(chain, thread).try_into().unwrap();
    assert_eq!(call.state, CallState::Relaying);
    updated(chain, 3);
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let switched = 3;
    chain.at(switched + 2, 0);
    assert_eq!(turns(chain, thread), 1, "what streamed whole is the turn");
    assert_eq!(calls(chain, thread).len(), 1, "its call is placed once");
    assert_eq!(
        thread_row(chain, thread).asking,
        Asking::Idle,
        "its call is receipted and nothing asks until its result"
    );
    assert!(
        called(chain).is_empty(),
        "the call model still held for it is withdrawn"
    );
}

#[test]
fn a_reply_that_ends_between_a_swap_and_its_pick_up_is_the_turn_and_is_not_asked_for_again() {
    let world = listed_world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    updated(chain, 3);
    chain.cancel_parked(PROGRAM);
    let reply = model::Event {
        id: request.id,
        seq: 0,
        data: adapted::adapted(&events(TEXT)).pop().unwrap(),
    };
    by_node(chain, NodeSaid::Completed(reply)).unwrap();
    assert_eq!(turns(chain, thread), 1, "the reply is the turn");
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(called(chain).is_empty(), "nothing asks for it again");
    chain.at(5, 0);
    assert_eq!(turns(chain, thread), 1, "the pick-up finds it recorded");
    assert!(notices(chain, thread).is_empty());
}

#[test]
fn the_manager_hears_one_line_for_a_blocks_cut_turns_and_a_bound_room_nothing() {
    let world = world();
    let chain = &world.chain;
    let create = identity::Op::CreateAgent {
        name: "Chief".into(),
    };
    let chief = number(identity_op(chain, ADA, create).unwrap());
    scripted(chain, chief, CONFIG);
    let room = chat::Op::CreateChannel {
        channel_id: "j-1".into(),
        name: "j-1".into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &room).unwrap();
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: "j-1".into(),
        },
    };
    let bound: u64 = abi::decode(&chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap();
    let canonical = world.opened("m1", "hello", Some(WINDOW));
    world.post(ADA, "j-1", "m2", &format!("<@{}> and here", world.agent));
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    for id in [canonical, bound] {
        let managed = ThreadRow {
            manager: chief,
            ..thread_row(chain, id)
        };
        THREADS.put(&ctx, &id, &managed);
    }
    chain.at(3, 0);
    let cut = called(chain);
    assert_eq!(cut.len(), 2);
    for request in &cut {
        fail(chain, request);
    }
    chain.at(5, 0);
    let asked = Query::Threads {
        agent: chief,
        page: PageRequest::every(),
    };
    let Reply::Threads(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let [told]: [ThreadRow; 1] = page.items.try_into().unwrap();
    let posts: Vec<String> = frames(chain, told.id)
        .into_iter()
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect();
    let [post]: [String; 1] = posts.try_into().unwrap();
    assert!(post.starts_with("harness reports 2 turns"), "{post}");
    for id in [canonical, bound] {
        assert!(post.contains(&format!("- thread {id} (")), "{post}");
    }
    let message_id = format!("harness-resume-{bound}-3");
    let asked = ::conversations::Query::MessageById { message_id };
    let reply = chain.query(::conversations::PROGRAM, &asked).unwrap();
    assert!(
        matches!(reply, ::conversations::Reply::Message(None)),
        "the turn went on by itself, so its bound room is told nothing"
    );
}

#[test]
fn the_walk_deletes_harness_own_resumed_lines_and_nothing_else() {
    let world = world();
    let chain = &world.chain;
    let room = chat::Op::CreateChannel {
        channel_id: "j-1".into(),
        name: "j-1".into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &room).unwrap();
    let line = |message_id: &str| ::conversations::Op::Notify {
        at: ::conversations::Address::of(chat::room("j-1")),
        message_id: message_id.into(),
        notice: ::conversations::Notice {
            kind: "turn".into(),
            group: "resumed 7".into(),
            subject: "conversation 7".into(),
            link: None,
            status: ::conversations::message::Status::Note,
            detail: "turn resumed after block 3 (egress failed)".into(),
            concerns: Vec::new(),
        },
        by: None,
        text: None,
    };
    for message_id in [
        "harness-resume-7-3",
        "harness-resume-7-4",
        "harness-kept-7-5",
    ] {
        let as_harness = Origin::Program(PROGRAM.into());
        chain
            .submit(as_harness, ::conversations::PROGRAM, &line(message_id))
            .unwrap();
    }
    world.post(
        ADA,
        "j-1",
        "m1",
        "its turn resumed after block 3, the line said",
    );
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    crate::resumed_lines::WITHDRAW_DONE.remove(&ctx);
    store::REACHED.remove(&ctx, &"resumed lines withdrawn".to_owned());
    chain.submit(signed(ADA), PROGRAM, &Op::CarryOn).unwrap();
    for height in 4..12 {
        chain.at(height, 0);
    }
    let search = ::conversations::Query::TextSearch {
        text: "turn resumed after block".into(),
        viewer: Vec::new(),
        resource: None,
        page: ::conversations::PageRequest::first(20),
    };
    let ::conversations::Reply::TextHits(page) =
        chain.query(::conversations::PROGRAM, &search).unwrap()
    else {
        panic!("TextSearch answers hits")
    };
    let standing: Vec<String> = (page.items.into_iter())
        .filter(|row| !row.deleted)
        .map(|row| row.message_id)
        .collect();
    assert_eq!(standing.len(), 2, "{standing:?}");
    assert!(
        standing.contains(&"harness-kept-7-5".to_owned()),
        "{standing:?}"
    );
    let resumed = |id: &String| id.starts_with("harness-resume-");
    assert!(!standing.iter().any(resumed), "{standing:?}");
}

#[test]
fn a_mention_from_someone_the_agent_does_not_answer_leaves_a_notice() {
    let world = world();
    let chain = &world.chain;
    manager_only(&world);
    world.post(BO, "general", "m1", &format!("<@{}> psst", world.agent));
    let [row]: [ThreadRow; 1] = world.threads().try_into().unwrap();
    let [told]: [String; 1] = notices(chain, row.id).try_into().unwrap();
    let from = format!("dropped a mention from account {} ", world.bo);
    assert!(told.starts_with(&from), "{told}");
    assert!(
        told.ends_with("this agent doesn't answer it (identity: Hears)"),
        "{told}"
    );
    assert!(called(chain).is_empty(), "a notice asks nothing");
}

pub(super) fn limited_until(chain: &MockChain, reset: &str) {
    let (request, _) = open_request(chain);
    let reset: u64 = reset.parse().unwrap();
    let limited = json!({
        "class": "limited",
        "message": "the model answered 429, rate_limit_error: Slow down",
        "reset": reset,
        "limit": "seven_day",
    });
    let busy = http::Response {
        status: 429,
        headers: vec![(
            "anthropic-ratelimit-unified-7d-utilization".into(),
            "1.0".into(),
        )],
        body: limited.to_string().into_bytes(),
    };
    answer(chain, &request, Answer::Output(abi::encode(&busy)));
}

#[test]
fn a_429_holds_until_the_usage_window_resets_or_an_input_comes_and_the_window_is_kept() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 1_000_000);
    limited_until(chain, "1100");
    let [told]: [String; 1] = notices(chain, thread).try_into().unwrap();
    let held = "again once the model's wait ends at 1100 (seconds since the epoch) (attempt 1)";
    assert!(told.ends_with(held), "{told}");
    chain.at(4, 1_010_000);
    assert!(called(chain).is_empty(), "held for the reset");
    chain.at(5, 1_020_000);
    world.mention("m2", "still there?");
    assert_eq!(
        called(chain).len(),
        1,
        "a new input ends the wait for the reset"
    );
}

#[test]
fn a_resume_someone_sends_ends_a_429s_wait_for_the_reset() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 1_000_000);
    limited_until(chain, "1100");
    chain.at(5, 1_020_000);
    assert!(called(chain).is_empty(), "held for the reset");
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert_eq!(
        called(chain).len(),
        1,
        "a resume ends the wait for the reset"
    );
}

#[test]
fn a_429s_wait_ends_by_itself_at_the_reset() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 1_000_000);
    limited_until(chain, "1100");
    chain.at(4, 1_010_000);
    assert!(called(chain).is_empty(), "held for the reset");
    chain.at(13, 1_100_000);
    chain.at(14, 1_100_000);
    assert_eq!(called(chain).len(), 1, "asked at the reset");
}

fn refused(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let invalid =
        json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad" } });
    answer(chain, &request, Answer::Output(response(400, invalid)));
}

#[test]
fn a_resume_someone_sends_asks_again_about_the_input_a_turn_gave_up_on() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    refused(chain);
    assert!(called(chain).is_empty(), "a refusal ends the turn");
    chain.at(4, 0);
    let resume = Op::Resume { thread };
    chain.submit(signed(ADA), PROGRAM, &resume).unwrap();
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert!(sent.contains("hello"), "{sent}");
    let told = notices(chain, thread);
    let last = told.last().unwrap();
    assert!(last.starts_with("re-asked by account "), "{last}");
    assert!(last.ends_with(" after a turn that gave up"), "{last}");
    chain.at(5, 0);
    model_says(chain, hello(), "end_turn");
    assert_eq!(turns(chain, thread), 1);
    chain.at(6, 0);
    chain.submit(signed(ADA), PROGRAM, &resume).unwrap();
    assert!(
        called(chain).is_empty(),
        "an answered input is not asked again"
    );
    assert_eq!(notices(chain, thread).len(), told.len());
}

#[test]
fn harness_own_wakes_never_ask_again_about_input_a_turn_gave_up_on() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    refused(chain);
    let told = notices(chain, thread).len();
    chain.at(1_000, 0);
    assert!(called(chain).is_empty(), "nothing asks it again");
    assert_eq!(notices(chain, thread).len(), told);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
}

#[test]
fn each_automatic_retry_goes_on_the_next_block() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let past = crate::resume::AUTOMATIC_RETRIES;
    let mut height = 3;
    chain.at(height, 0);
    for attempt in 1..=past {
        fail(chain, &open_request(chain).0);
        let told = notices(chain, thread);
        let again = format!("again at block {} (attempt {attempt})", height + 1);
        assert!(told.last().unwrap().ends_with(&again), "{told:?}");
        height += 2;
        chain.at(height, 0);
    }
}
