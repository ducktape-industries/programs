use super::*;

fn sse(event: Value) -> Vec<u8> {
    let kind = event["type"].as_str().unwrap().to_owned();
    format!("event: {kind}\r\ndata: {event}").into_bytes()
}

fn began() -> Vec<u8> {
    sse(json!({
        "type": "message_start",
        "message": {
            "id": "msg_1", "type": "message", "role": "assistant", "content": [],
            "model": "claude-sonnet-4-5", "stop_reason": null, "stop_sequence": null,
            "usage": { "input_tokens": 10, "output_tokens": 1,
                       "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0 }
        }
    }))
}

fn calls(index: u64, id: &str, name: &str) -> Vec<u8> {
    sse(json!({
        "type": "content_block_start", "index": index,
        "content_block": { "type": "tool_use", "id": id, "name": name, "input": {} }
    }))
}

fn writes(index: u64, text: &str) -> Vec<u8> {
    sse(json!({
        "type": "content_block_start", "index": index,
        "content_block": { "type": "text", "text": text }
    }))
}

fn input(index: u64, json: &str) -> Vec<u8> {
    sse(json!({
        "type": "content_block_delta", "index": index,
        "delta": { "type": "input_json_delta", "partial_json": json }
    }))
}

fn stops(index: u64) -> Vec<u8> {
    sse(json!({ "type": "content_block_stop", "index": index }))
}

fn ended(stop: &str) -> [Vec<u8>; 2] {
    [
        sse(json!({
            "type": "message_delta",
            "delta": { "stop_reason": stop, "stop_sequence": null },
            "usage": { "output_tokens": 5 }
        })),
        sse(json!({ "type": "message_stop" })),
    ]
}

fn through(chain: &MockChain, request: &Called, events: &[Vec<u8>], upto: usize) {
    let seqs: Vec<u64> = (0..upto as u64).collect();
    stream(chain, request, events, &seqs);
}

fn from(chain: &MockChain, request: &Called, events: &[Vec<u8>], start: usize) {
    let seqs: Vec<u64> = (start as u64..events.len() as u64).collect();
    stream(chain, request, events, &seqs);
}

fn ran(chain: &MockChain, call: &str) {
    chain.at(4, 0);
    let_call_run(chain, call);
}

fn message(chain: &MockChain, message_id: &str) -> Option<::conversations::MsgRow> {
    let asked = ::conversations::Query::MessageById {
        message_id: message_id.into(),
    };
    let ::conversations::Reply::Message(row) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    row
}

fn text_of(row: &::conversations::MsgRow) -> String {
    ::conversations::plain_text(&row.blocks)
}

fn posts_by(chain: &MockChain, author: AccountNumber) -> Vec<::conversations::MsgRow> {
    let asked = ::conversations::Query::Roots {
        at: ::conversations::Address::of(chat::room("general")),
        viewer: Vec::new(),
        page: PageRequest::every(),
    };
    let ::conversations::Reply::Roots(page) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    page.items
        .into_iter()
        .filter(|row| row.author == Principal::Account(author) && !row.deleted)
        .collect()
}

fn call_state(chain: &MockChain, thread: u64, call: &str) -> Option<CallState> {
    let asked = Query::Calls {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Calls(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
        .into_iter()
        .find(|row| row.id == call)
        .map(|row| row.state)
}

fn post_events(call: &str, pieces: &[&str]) -> Vec<Vec<u8>> {
    let mut events = vec![
        began(),
        writes(0, "On it."),
        stops(0),
        calls(1, call, "post"),
    ];
    events.extend(pieces.iter().map(|piece| input(1, piece)));
    events.push(stops(1));
    events.extend(ended("tool_use"));
    events
}

#[test]
fn a_call_runs_once_its_block_is_whole_and_its_result_rides_the_ask_after_its_turn() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = [
        vec![
            began(),
            calls(0, "toolu_c", "network_accounts"),
            input(0, "{}"),
            stops(0),
        ],
        vec![writes(1, "Looking.")],
        vec![stops(1)],
        ended("tool_use").to_vec(),
    ]
    .concat();
    through(chain, &request, &events, 4);
    assert_eq!(
        call_state(chain, thread, "toolu_c"),
        Some(CallState::Relaying)
    );
    ran(chain, "toolu_c");
    assert!(matches!(
        call_state(chain, thread, "toolu_c"),
        Some(CallState::Done { failed: false, .. })
    ));
    assert!(turns(chain, thread).is_empty(), "no frame before the turn");
    assert!(
        matches!(thread_row(chain, thread).asking, Asking::Asked { .. }),
        "the turn has not ended"
    );
    from(chain, &request, &events, 4);
    end(chain, &request, events.len() as u64);
    let bodies = frames(chain, thread);
    let [
        ..,
        Body::Turn { .. },
        Body::Receipt { call: acked, .. },
        Body::Arrived { call, failed, .. },
    ] = &bodies[..]
    else {
        panic!("the turn, its call's receipt, then its result: {bodies:?}");
    };
    assert_eq!(acked, "toolu_c");
    assert_eq!((call.as_str(), *failed), ("toolu_c", false));
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    assert_eq!(
        thread_row(chain, thread).asking,
        Asking::Asked {
            upto: thread_row(chain, thread).frames
        }
    );
}

#[test]
fn a_result_that_came_during_the_cut_turn_and_the_limit_notice_share_one_ask() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = [
        vec![
            began(),
            calls(0, "toolu_c", "network_accounts"),
            input(0, "{}"),
            stops(0),
        ],
        ended("max_tokens").to_vec(),
    ]
    .concat();
    through(chain, &request, &events, 4);
    ran(chain, "toolu_c");
    from(chain, &request, &events, 4);
    end(chain, &request, events.len() as u64);
    let (next, _) = open_request(chain);
    let sent = provider_body(chain, &next)["messages"].to_string();
    assert_eq!(sent.matches("harness max_tokens:").count(), 1);
    assert_eq!(sent.matches("tool_result").count(), 1);
    let bodies = frames(chain, thread);
    let results = bodies
        .iter()
        .filter(|body| matches!(body, Body::Arrived { call, .. } if call == "toolu_c"));
    assert_eq!(results.count(), 1);
    chain.at(5, 0);
    model_says(chain, json!([{"type":"text", "text":"Done."}]), "end_turn");
    assert!(called(chain).is_empty());
}

#[test]
fn a_call_still_running_when_the_turn_ends_is_receipted_and_asks_nothing_until_a_post_comes() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = [
        vec![
            began(),
            calls(0, "toolu_c", "network_accounts"),
            input(0, "{}"),
            stops(0),
        ],
        ended("tool_use").to_vec(),
    ]
    .concat();
    from(chain, &request, &events, 0);
    end(chain, &request, events.len() as u64);
    let bodies = frames(chain, thread);
    let [.., Body::Turn { .. }, Body::Receipt { call, .. }] = &bodies[..] else {
        panic!("the turn, then its call's receipt: {bodies:?}");
    };
    assert_eq!(call, "toolu_c");
    assert_eq!(
        thread_row(chain, thread).asking,
        Asking::Idle,
        "nothing asks the model while the call runs"
    );
    world.mention("m2", "and this");
    assert_eq!(
        thread_row(chain, thread).asking,
        Asking::Asked {
            upto: thread_row(chain, thread).frames
        },
        "the post asks, beside the call's receipt"
    );
    ran(chain, "toolu_c");
    let waiting = held(chain, thread);
    assert!(
        waiting
            .iter()
            .any(|body| matches!(body, Body::Arrived { call, .. } if call == "toolu_c")),
        "its result waits behind the post's ask: {waiting:?}"
    );
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
}

fn two_calls() -> Vec<Vec<u8>> {
    let call = |index: u64, id: &str| {
        [
            calls(index, id, "network_accounts"),
            input(index, "{}"),
            stops(index),
        ]
    };
    let mut events = vec![began()];
    events.extend(call(0, "toolu_a"));
    events.extend(call(1, "toolu_b"));
    events.extend(ended("tool_use"));
    events
}

const FIRST_CALL_WHOLE: usize = 4;

/// Has the node say one event of a reply, and answers whether harness has had enough of it.
fn had_enough_at(chain: &MockChain, request: &Called, events: &[Vec<u8>], seq: usize) -> bool {
    let event = model::Event {
        id: request.id,
        seq: seq as u64,
        data: adapted::adapted(events)[seq].clone(),
    };
    let answered = by_node(chain, NodeSaid::Events(vec![event])).unwrap();
    abi::decode(&answered).unwrap()
}

#[test]
fn a_reply_ends_at_its_next_whole_call_once_a_persons_message_waits_behind_it() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = two_calls();
    through(chain, &request, &events, FIRST_CALL_WHOLE - 1);
    let stop = format!("<@{}> stop there", world.agent);
    world.post_owing(ADA, "general", "m2", &stop);
    assert!(turns(chain, thread).is_empty(), "the call is still written");
    assert!(had_enough_at(
        chain,
        &request,
        &events,
        FIRST_CALL_WHOLE - 1
    ));
    assert!(turns(chain, thread).is_empty(), "its writer alone ends it");
    node(chain, NodeSaid::Rested { id: request.id }).unwrap();
    let bodies = frames(chain, thread);
    let [
        ..,
        Body::Turn { said, .. },
        Body::Receipt { call, .. },
        Body::Notice { text },
        Body::Heard { .. },
    ] = &bodies[..]
    else {
        panic!("the turn as far as it went, why, then the message: {bodies:?}");
    };
    assert!(matches!(&said[..], [Said::ToolUse { id, .. }] if id == "toolu_a"));
    assert_eq!(call, "toolu_a");
    assert!(text.starts_with("a person's message came"), "{text}");
    let (again, _) = open_request(chain);
    assert_ne!(again.id, request.id, "the model is asked again at once");
    let sent = serde_json::to_string(&sent_messages(chain)).unwrap();
    assert!(sent.contains("stop there"), "{sent}");
    ran(chain, "toolu_a");
    assert!(matches!(
        call_state(chain, thread, "toolu_a"),
        Some(CallState::Done { failed: false, .. })
    ));
}

#[test]
fn a_reply_goes_on_past_a_whole_call_while_only_an_agents_message_waits_behind_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    agent_says(chain, "m2", &format!("<@{}> and this", world.agent));
    let events = two_calls();
    through(chain, &request, &events, FIRST_CALL_WHOLE - 1);
    assert!(!had_enough_at(
        chain,
        &request,
        &events,
        FIRST_CALL_WHOLE - 1
    ));
    assert!(
        turns(chain, thread).is_empty(),
        "the reply is still written"
    );
    let (still, _) = open_request(chain);
    assert_eq!(still.id, request.id);
}

#[test]
fn a_call_begun_as_a_persons_message_came_is_finished_and_runs() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = two_calls();
    through(chain, &request, &events, FIRST_CALL_WHOLE + 1);
    let stop = format!("<@{}> stop there", world.agent);
    world.post_owing(ADA, "general", "m2", &stop);
    ran(chain, "toolu_a");
    let (still, _) = open_request(chain);
    assert_eq!(still.id, request.id, "a result ends no call half written");
    let second_whole = 2 * FIRST_CALL_WHOLE - 2;
    stream(chain, &request, &events, &[second_whole as u64 - 1]);
    assert!(had_enough_at(chain, &request, &events, second_whole));
    node(chain, NodeSaid::Rested { id: request.id }).unwrap();
    let said = turns(chain, thread);
    let [Body::Turn { said, .. }] = &said[..] else {
        panic!("one turn, as far as it went: {said:?}");
    };
    assert!(matches!(
        &said[..],
        [Said::ToolUse { id: first, .. }, Said::ToolUse { id: second, .. }]
            if first == "toolu_a" && second == "toolu_b"
    ));
}

#[test]
fn a_retry_past_a_whole_call_says_harness_withdrew_the_call_and_names_no_persons_message() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    through(chain, &request, &two_calls(), FIRST_CALL_WHOLE);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let told = notices(chain, thread).concat();
    assert!(told.contains("harness withdrew the model call"), "{told}");
    assert!(!told.contains("a person's message came"), "{told}");
}

#[test]
fn a_streamed_post_lands_once_whole_and_is_never_edited_while_the_draft_shows_its_text() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let citation = ::conversations::Citation {
        reference: "recorded".into(),
        source: Some(::conversations::CitationSource {
            title: "Recorded source".into(),
            url: "https://docs.example/source".into(),
        }),
    };
    let events = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"gen"#,
            r#"eral"}},"text":"Hel"#,
            r#"lo **wor"#,
            r#"ld** [^recorded]","citations":[{"reference":"recorded","source":{"title":"Recorded source","url":"https://docs.example/source"}}],"ends_turn":true}"#,
        ],
    );
    let id = format!("harness-{thread}-toolu_p");
    through(chain, &request, &events, 6);
    assert_eq!(drafts(chain), [writing("Hel")], "the post's text alone");
    assert_eq!(
        posting(chain),
        [Some("toolu_p".to_owned())],
        "the forming post names its call before the call exists"
    );
    from(chain, &request, &events, 6);
    end(chain, &request, events.len() as u64);
    assert!(
        message(chain, &id).is_none(),
        "nothing is posted while the call forms"
    );
    assert_eq!(
        drafts(chain),
        [writing("Hello **world** [^recorded]")],
        "the draft stays while its post is on its way"
    );
    assert_eq!(posting(chain), [Some("toolu_p".to_owned())]);
    ran(chain, "toolu_p");
    let [posted] = posts_by(chain, world.agent).try_into().unwrap();
    assert_eq!(posted.message_id, id);
    assert_eq!(posted.author, Principal::Account(world.agent));
    assert_eq!(
        ::conversations::citations::sources(&posted.blocks),
        vec![citation]
    );
    assert!(posted.text.contains("https://docs.example/source"));
    assert_eq!(
        (posted.rev, posted.edited),
        (0, false),
        "one PostMessage with the whole text, and no EditMessage"
    );
    assert!(message(chain, &format!("{id}-moved")).is_none());
    assert!(drafts(chain).is_empty(), "the post took the draft's place");
    assert!(
        posting(chain).iter().all(Option::is_none),
        "a post that landed is no longer forming"
    );
    let (text, failed) = result_of(chain, thread, "toolu_p");
    assert!(!failed, "{text}");
}

#[test]
fn a_call_after_a_skipped_block_is_placed_once_its_input_is_whole() {
    let world = crate::tests::schedule::schemed();
    let chain = &world.chain;
    world.post(BO, "general", "b1", "ship it");
    let (thread, request) = asked(&world);
    let seq = message(chain, "b1").unwrap().seq;
    let first_part = format!(r#"{{"channel":"general","seq":{seq},"emoji":""#);
    let call = json!({ "kind": "tool_use", "id": "toolu_r", "name": "chat_react", "input": "" });
    let events = [
        json!({ "block": { "index": 0, "block": { "kind": "added_later" } } }),
        json!({ "end": { "index": 0 } }),
        json!({ "block": { "index": 1, "block": call } }),
        json!({ "delta": { "index": 1, "text": first_part } }),
        json!({ "delta": { "index": 1, "text": "👀\"}" } }),
        json!({ "end": { "index": 1 } }),
    ]
    .map(|event| format!("data: {event}\n\n").into_bytes());
    let streamed = |seq: usize| {
        let event = model::Event {
            id: request.id,
            seq: seq as u64,
            data: events[seq].clone(),
        };
        let op = Op::Streamed { thread, event };
        chain
            .submit(Origin::Program(model::PROGRAM.into()), PROGRAM, &op)
            .unwrap();
    };
    (0..5).for_each(&streamed);
    assert_eq!(call_state(chain, thread, "toolu_r"), None);
    streamed(5);
    ran(chain, "toolu_r");
    let reacted = message(chain, "b1").unwrap().reactions;
    assert_eq!(reacted.len(), 1);
    assert_eq!(reacted[0].emoji, "👀");
}

#[test]
fn a_reaction_is_added_once_its_input_is_whole_and_never_twice() {
    let world = crate::tests::schedule::schemed();
    let chain = &world.chain;
    world.post(BO, "general", "b1", "ship it");
    let (thread, request) = asked(&world);
    let seq = message(chain, "b1").unwrap().seq;
    let events = [
        vec![
            began(),
            calls(0, "toolu_r", "chat_react"),
            input(0, r#"{"channel":"general","seq":"#),
            input(0, &format!(r#"{seq},"emoji":""#)),
            input(0, r#"👀"}"#),
            stops(0),
        ],
        ended("tool_use").to_vec(),
    ]
    .concat();
    through(chain, &request, &events, 5);
    assert_eq!(call_state(chain, thread, "toolu_r"), None);
    through(chain, &request, &events, 6);
    ran(chain, "toolu_r");
    let reacted = message(chain, "b1").unwrap().reactions;
    assert_eq!(reacted.len(), 1);
    assert_eq!((reacted[0].emoji.as_str(), reacted[0].count), ("👀", 1));
    from(chain, &request, &events, 6);
    end(chain, &request, events.len() as u64);
    let reacted = message(chain, "b1").unwrap().reactions;
    assert_eq!(reacted.len(), 1);
    assert_eq!(reacted[0].count, 1);
    assert!(!result_of(chain, thread, "toolu_r").1);
}

#[test]
fn a_post_the_target_refuses_becomes_the_calls_failed_result() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"nowhere"}},"text":"Hi","ends_turn":true}"#,
        ],
    );
    from(chain, &request, &events, 0);
    end(chain, &request, events.len() as u64);
    ran(chain, "toolu_p");
    let (text, failed) = result_of(chain, thread, "toolu_p");
    assert!(failed, "{text}");
    assert!(text.contains("nowhere"), "{text}");
    assert!(
        assigned(chain, RELAY).is_empty(),
        "a refused call is not run again"
    );
    assert!(posts_by(chain, world.agent).is_empty());
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
}

#[test]
fn a_post_whose_call_fails_takes_its_draft_down() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Hi","ends_turn":true}"#,
        ],
    );
    from(chain, &request, &events, 0);
    end(chain, &request, events.len() as u64);
    assert_eq!(
        drafts(chain),
        [writing("Hi")],
        "the draft stays while its post is on its way"
    );
    let taken_back = identity::Op::SetScript {
        account: world.agent,
        script: None,
    };
    identity_op(chain, ADA, taken_back).unwrap();
    ran(chain, "toolu_p");
    let (text, failed) = result_of(chain, thread, "toolu_p");
    assert!(failed, "{text}");
    assert!(posts_by(chain, world.agent).is_empty());
    assert!(
        drafts(chain).is_empty(),
        "a post that never landed leaves no draft"
    );
}

#[test]
fn a_reply_that_starts_over_before_its_post_is_whole_posts_only_the_new_one() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let first = post_events(
        "toolu_a",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Draft one"#,
        ],
    );
    through(chain, &request, &first, 5);
    let old = format!("harness-{thread}-toolu_a");
    assert!(message(chain, &old).is_none());
    assert_eq!(drafts(chain), [writing("Draft one")]);
    let second = post_events(
        "toolu_b",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Final","ends_turn":true}"#,
        ],
    );
    from(chain, &request, &second, 0);
    end(chain, &request, second.len() as u64);
    assert_eq!(drafts(chain), [writing("Final")]);
    assert_eq!(call_state(chain, thread, "toolu_a"), None);
    ran(chain, "toolu_b");
    let [posted] = posts_by(chain, world.agent).try_into().unwrap();
    assert_eq!(posted.message_id, format!("harness-{thread}-toolu_b"));
    assert_eq!(text_of(&posted), "Final");
    assert!(drafts(chain).is_empty(), "the post took the draft's place");
    assert!(message(chain, &old).is_none());
    let [Body::Turn { said, .. }] = &turns(chain, thread)[..] else {
        panic!("one turn");
    };
    assert!(
        said.iter()
            .all(|said| !matches!(said, Said::ToolUse { id, .. } if id == "toolu_a"))
    );
}

#[test]
fn a_reply_that_starts_over_after_a_call_ran_says_so_and_a_post_it_made_is_taken_back() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let first = post_events(
        "toolu_a",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Once","ends_turn":true}"#,
        ],
    );
    through(chain, &request, &first, 6);
    ran(chain, "toolu_a");
    let old = format!("harness-{thread}-toolu_a");
    assert_eq!(text_of(&message(chain, &old).unwrap()), "Once");
    let second = [
        vec![began(), writes(0, "Done.")],
        vec![stops(0)],
        ended("end_turn").to_vec(),
    ]
    .concat();
    from(chain, &request, &second, 0);
    end(chain, &request, second.len() as u64);
    assert!(message(chain, &old).unwrap().deleted);
    assert!(posts_by(chain, world.agent).is_empty());
    assert!(
        !frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Result { .. }))
    );
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
}

#[test]
fn a_stream_that_breaks_while_a_post_forms_posts_nothing() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Half"#,
            r#" done","ends_turn":true}"#,
        ],
    );
    through(chain, &request, &events, 5);
    let id = format!("harness-{thread}-toolu_p");
    assert!(message(chain, &id).is_none());
    let mut broken = events.clone();
    broken[5] = b"event: content_block_delta\r\ndata: not json".to_vec();
    stream(chain, &request, &broken, &[5, 6, 7]);
    end(chain, &request, 8);
    assert!(message(chain, &id).is_none());
    let said = notices(chain, thread);
    assert!(said.iter().any(|text| text.contains("broke")), "{said:?}");
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(assigned(chain, RELAY).is_empty());
}

#[test]
fn a_post_still_forming_when_its_thread_closes_never_posts_and_fails() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Hi"#,
            r#" there","ends_turn":true}"#,
        ],
    );
    through(chain, &request, &events, 5);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    from(chain, &request, &events, 5);
    end(chain, &request, events.len() as u64);
    let id = format!("harness-{thread}-toolu_p");
    assert!(
        message(chain, &id).is_none(),
        "closing withdrew the call, so the rest of the post never came and nothing was posted"
    );
    let its_own = model::Delivery::Batches {
        deliver: crate::streamed_batch_as(thread),
    };
    let asking = called(chain).into_iter().any(|row| row.delivery == its_own);
    assert!(!asking, "the closed conversation asks nothing");
}

#[test]
fn a_mention_in_a_post_still_forming_is_heard_once_the_post_is_whole() {
    let world = world();
    let chain = &world.chain;
    let create = identity::Op::CreateAgent {
        name: "Echo".into(),
    };
    let echo = number(identity_op(chain, ADA, create).unwrap());
    scripted(chain, echo, CONFIG);
    let (_, request) = asked(&world);
    let opening = format!(
        r#"{{"at":{{"resource":{{"program":"ducktape-industries/chat","kind":"room","id":"general"}}}},"text":"<@{echo}> pl"#
    );
    let events = post_events("toolu_p", &[&opening, r#"ease check","ends_turn":true}"#]);
    through(chain, &request, &events, 5);
    let echoes = |chain: &MockChain| {
        let asked = Query::Threads {
            agent: echo,
            page: PageRequest::every(),
        };
        let Reply::Threads(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!()
        };
        page.items
    };
    assert!(
        echoes(chain).is_empty(),
        "a post still forming wakes no one"
    );
    from(chain, &request, &events, 5);
    end(chain, &request, events.len() as u64);
    ran(chain, "toolu_p");
    let [heard] = echoes(chain).try_into().unwrap();
    let posts: Vec<String> = frames(chain, heard.id)
        .into_iter()
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect();
    let [post] = &posts[..] else {
        panic!("heard once: {posts:?}");
    };
    assert!(post.contains("please check"), "{post}");
}

fn forming(chain: &MockChain, thread: u64) -> Option<String> {
    let partial = partial(chain, thread)?;
    match (partial.forming, partial.said.last()) {
        (Forming::Kept { .. }, Some(Said::ToolUse { input, .. })) => Some(input.clone()),
        _ => None,
    }
}

#[test]
fn a_commits_input_grows_in_the_reply_as_the_model_writes_it_and_the_call_is_placed_once_whole() {
    let world = crate::tests::forge_commit::forged(10_000);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = events(FORGE_COMMIT);
    let pieces = pieces(FORGE_COMMIT);
    through(chain, &request, &events, 2);
    for count in 1..=pieces.len() {
        stream(chain, &request, &events, &[count as u64 + 1]);
        assert_eq!(forming(chain, thread), Some(pieces[..count].concat()));
        assert_eq!(call_state(chain, thread, "toolu_1"), None);
    }
    stream(chain, &request, &events, &[pieces.len() as u64 + 2]);
    assert_eq!(
        call_state(chain, thread, "toolu_1"),
        Some(CallState::Relaying)
    );
}

#[test]
fn a_call_cut_off_mid_input_is_refused_with_its_input_as_written_and_the_model_is_asked_again() {
    let world = crate::tests::forge_commit::forged(10_000);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = events(CUT_OFF);
    from(chain, &request, &events, 0);
    end(chain, &request, events.len() as u64);
    let written = pieces(CUT_OFF).concat();
    let refusal = json!({ "INVALID_JSON": written }).to_string();
    let bodies = frames(chain, thread);
    let [
        ..,
        Body::Turn { stop, .. },
        Body::Refused {
            call,
            tool,
            problem,
        },
        Body::Post { text, .. },
    ] = &bodies[..]
    else {
        panic!("the turn, then its call refused: {bodies:?}");
    };
    assert_eq!(*stop, Stop::MaxTokens);
    assert!(text.contains("max_tokens"));
    assert_eq!((call.as_str(), tool.as_str()), ("toolu_1", "forge_commit"));
    assert_eq!(problem, &refusal);
    assert!(notices(chain, thread).is_empty());
    assert_eq!(partial(chain, thread), Some(Partial::new(Wire::Harness)));
    assert!(assigned(chain, RELAY).is_empty());
    let (next, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let sent = provider_body(chain, &next);
    let messages = sent["messages"].as_array().unwrap();
    let [.., said, answered] = &messages[..] else {
        panic!("the turn and its refusal are sent: {messages:?}");
    };
    assert_eq!(said["content"][0]["type"], "tool_use");
    assert_eq!(said["content"][0]["input"], json!({}));
    assert_eq!(answered["content"][0]["type"], "tool_result");
    assert_eq!(answered["content"][0]["is_error"], true);
    assert_eq!(answered["content"][0]["content"], refusal);
    assert!(answered["content"].to_string().contains(text.as_str()));

    chain.at(4, 0);
    let second = [
        vec![
            began(),
            calls(0, "toolu_2", "forge_commit"),
            input(0, "{"),
            stops(0),
        ],
        ended("max_tokens").to_vec(),
    ]
    .concat();
    from(chain, &next, &second, 0);
    end(chain, &next, second.len() as u64);
    assert!(called(chain).is_empty());
    assert!(assigned(chain, RELAY).is_empty());
    assert_eq!(crate::tests::final_errors::final_errors(&world).len(), 1);
}

fn call_row(chain: &MockChain, thread: u64, call: &str) -> CallRow {
    let asked = Query::Call {
        thread,
        call: call.into(),
    };
    let Reply::Call(Some(row)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("call {call} is placed")
    };
    row
}

#[test]
fn a_post_that_ran_is_taken_back_when_the_reply_starts_over_though_its_call_keeps_no_input() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let first = post_events(
        "toolu_a",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Once","ends_turn":true}"#,
        ],
    );
    through(chain, &request, &first, 6);
    ran(chain, "toolu_a");
    let row = call_row(chain, thread, "toolu_a");
    assert!(matches!(row.state, CallState::Done { failed: false, .. }));
    assert_eq!(row.input, "", "a call that ran keeps no input of its own");
    let old = format!("harness-{thread}-toolu_a");
    assert!(!message(chain, &old).unwrap().deleted);
    let again = post_events(
        "toolu_b",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Twice","ends_turn":true}"#,
        ],
    );
    stream(chain, &request, &again, &[0]);
    assert!(
        message(chain, &old).unwrap().deleted,
        "what it did is still known, so it is taken back"
    );
    assert_eq!(
        call_state(chain, thread, "toolu_a"),
        Some(CallState::Voided { height: 4 })
    );
}

#[test]
fn a_stream_the_node_starts_again_mid_commit_places_its_call_once() {
    let world = crate::tests::forge_commit::forged(10_000);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = events(FORGE_COMMIT);
    through(chain, &request, &events, 4);
    assert!(forming(chain, thread).is_some(), "the commit is forming");
    assert_eq!(call_state(chain, thread, "toolu_1"), None);
    from(chain, &request, &events, 0);
    end(chain, &request, events.len() as u64);
    assert_eq!(
        call_state(chain, thread, "toolu_1"),
        Some(CallState::Relaying)
    );
    assert!(assigned(chain, RELAY).is_empty(), "no relay");
    let [Body::Turn { said, .. }] = &turns(chain, thread)[..] else {
        panic!("one turn");
    };
    let calls: Vec<&str> = said
        .iter()
        .filter_map(|said| match said {
            Said::ToolUse { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(calls, ["toolu_1"]);
    assert!(notices(chain, thread).is_empty());
    assert_eq!(
        thread_row(chain, thread).asking,
        Asking::Idle,
        "its call is receipted and nothing asks until its result"
    );
}

// every post being written in #general, whole
fn drafted(chain: &MockChain) -> Vec<Draft> {
    let held = (super::super::public_activity::shown(chain).into_iter())
        .filter(|mark| mark.state == ActivityState::Answering)
        .map(|mark| DraftHeld {
            conversation: mark.conversation,
            message: None,
            bytes: 0,
        })
        .collect();
    let Reply::Drafts(drafts) = chain.query(PROGRAM, &Query::Drafts { held }).unwrap() else {
        panic!()
    };
    (drafts.iter().map(|draft| draft.read().expect("a draft"))).collect()
}

/// What stands where a conversation's answer will, whatever its mark says that it does.
fn draft_of(chain: &MockChain, conversation: u64) -> Option<Draft> {
    let held = vec![DraftHeld {
        conversation,
        message: None,
        bytes: 0,
    }];
    let Reply::Drafts(drafts) = chain.query(PROGRAM, &Query::Drafts { held }).unwrap() else {
        panic!("Drafts answers Drafts")
    };
    Some(drafts.first()?.read().expect("a draft"))
}

fn drafts(chain: &MockChain) -> Vec<(String, String)> {
    drafted(chain)
        .into_iter()
        .map(|draft| ("writing an answer".into(), draft.text))
        .collect()
}

fn draft(doing: &str, text: &str) -> (String, String) {
    (doing.into(), text.into())
}

fn writing(text: &str) -> (String, String) {
    draft("writing an answer", text)
}

fn posting(chain: &MockChain) -> Vec<Option<String>> {
    let Reply::PostedWork(page) = chain
        .query(
            PROGRAM,
            &Query::PostedWork {
                channel: "general".into(),
                thread: None,
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    page.items.into_iter().map(|work| work.posting).collect()
}

fn unheld(chain: &MockChain, conversation: u64, message: &str, held: &str) -> Vec<(u64, String)> {
    let asked = Query::Drafts {
        held: vec![DraftHeld {
            conversation,
            message: Some(message.into()),
            bytes: held.len() as u64,
        }],
    };
    let Reply::Drafts(drafts) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Drafts answers Drafts")
    };
    (drafts.iter())
        .filter_map(abi::open::Open::read)
        .inspect(|draft| {
            assert_eq!(draft.message, format!("harness-{conversation}-toolu_p"));
            assert_eq!(
                draft.place,
                Place::Channel {
                    channel: "general".into(),
                }
            );
        })
        .map(|draft| (draft.from, draft.text))
        .collect()
}

#[test]
fn a_reader_of_a_forming_post_is_told_only_the_text_it_lacks_until_the_post_lands() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}}"#,
            r#","text":"가나"#,
            r#"다 world","ends_turn":true}"#,
        ],
    );
    let message = format!("harness-{thread}-toolu_p");
    through(chain, &request, &events, 6);
    assert_eq!(unheld(chain, thread, &message, ""), [(0, "가나".into())]);
    from(chain, &request, &events, 6);
    end(chain, &request, events.len() as u64);
    assert_eq!(
        unheld(chain, thread, &message, "가나"),
        [(6, "다 world".into())]
    );
    assert_eq!(
        unheld(chain, thread, "harness-1-another", "가나"),
        [(0, "가나다 world".into())],
        "another post's bytes are none of this one's"
    );
    assert_eq!(
        unheld(chain, thread, &message, "abcd"),
        [(0, "가나다 world".into())],
        "bytes that end inside a letter are not this text's"
    );
    ran(chain, "toolu_p");
    assert!(unheld(chain, thread, &message, "가나").is_empty());
}

// each draft in #general: the thread root it answers under, and its text
fn placed(chain: &MockChain) -> Vec<(Option<u64>, String)> {
    drafted(chain)
        .into_iter()
        .map(|draft| {
            (
                match draft.place {
                    Place::Thread { root, .. } => Some(root),
                    _ => None,
                },
                draft.text,
            )
        })
        .collect()
}

fn adds(index: u64, text: &str) -> Vec<u8> {
    sse(json!({
        "type": "content_block_delta", "index": index,
        "delta": { "type": "text_delta", "text": text }
    }))
}

#[test]
fn a_light_agents_text_is_drafted_as_it_is_written_until_its_post_lands() {
    let world = world();
    super::super::light::starts_light(&world, &[]);
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "when is lunch?", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let events = [
        vec![began(), writes(0, "At"), adds(0, " noon."), stops(0)],
        ended("end_turn").to_vec(),
    ]
    .concat();
    through(chain, &request, &events, 2);
    assert_eq!(placed(chain), [(Some(1), "At".into())]);
    stream(chain, &request, &events, &[2]);
    assert_eq!(placed(chain), [(Some(1), "At noon.".into())]);
    from(chain, &request, &events, 3);
    end(chain, &request, events.len() as u64);
    assert_eq!(placed(chain), [(Some(1), "At noon.".into())]);
    super::super::light::posted(chain, thread, 4);
    assert!(placed(chain).is_empty());
}

#[test]
fn what_a_light_agent_says_beside_a_call_stands_though_its_mark_says_the_call() {
    let world = world();
    super::super::light::starts_light(&world, &["network_accounts"]);
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "when is lunch?", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let events = [
        began(),
        writes(0, "Let me look."),
        stops(0),
        calls(1, "toolu_c", "network_accounts"),
    ];
    through(chain, &request, &events, 3);
    assert_eq!(placed(chain), [(Some(1), "Let me look.".into())]);
    from(chain, &request, &events, 3);
    assert!(placed(chain).is_empty(), "it writes no more");
    let note = draft_of(chain, thread).expect("its words stand");
    assert_eq!(note.text, "Let me look.");
    assert!(note.may_give_way.0);
}

#[test]
fn an_answer_that_comes_in_two_blocks_is_one_message_from_its_first_words() {
    let world = world();
    super::super::light::starts_light(&world, &[]);
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "when is lunch?", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let events = [
        began(),
        writes(0, "At noon"),
        stops(0),
        writes(1, ", at the lake."),
    ];
    through(chain, &request, &events, 3);
    let begun = draft_of(chain, thread).expect("its first words are written");
    chain.at(4, 0);
    from(chain, &request, &events, 3);
    let both = draft_of(chain, thread).expect("it is written on");
    assert_eq!(both.text, "At noon, at the lake.");
    assert_eq!(both.message, begun.message);
}

#[test]
fn a_turn_that_posts_nothing_drafts_nothing() {
    let world = world();
    let chain = &world.chain;
    let (_, request) = asked(&world);
    assert!(drafts(chain).is_empty(), "nothing while the model is asked");
    let events = [
        vec![
            began(),
            writes(0, "Looking"),
            stops(0),
            calls(1, "toolu_c", "network_accounts"),
            input(1, "{}"),
            stops(1),
        ],
        ended("tool_use").to_vec(),
    ]
    .concat();
    from(chain, &request, &events, 0);
    end(chain, &request, events.len() as u64);
    assert!(
        drafts(chain).is_empty(),
        "its text and its calls draft nothing"
    );
    ran(chain, "toolu_c");
    assert!(drafts(chain).is_empty(), "the next model call");
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Nothing to post." }]),
        "end_turn",
    );
    assert!(drafts(chain).is_empty(), "the turn is over");
}

#[test]
fn a_post_at_the_rooms_foot_drafts_there_once_its_text_begins_and_the_post_takes_its_place() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (_, request) = asked(&world);
    let posting = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"#,
            r#""text":"Do"#,
            r#"ne","ends_turn":true}"#,
        ],
    );
    through(chain, &request, &posting, 5);
    assert!(
        drafts(chain).is_empty(),
        "the room alone does not say whether it answers in a thread"
    );
    stream(chain, &request, &posting, &[5]);
    assert_eq!(
        placed(chain),
        [(None, "Do".to_owned())],
        "at the room's foot"
    );
    assert_eq!(drafts(chain), [writing("Do")]);
    from(chain, &request, &posting, 6);
    assert_eq!(drafts(chain), [writing("Done")]);
    end(chain, &request, posting.len() as u64);
    assert_eq!(
        drafts(chain),
        [writing("Done")],
        "the next model call keeps the draft of a post on its way"
    );
    ran(chain, "toolu_p");
    let [posted] = posts_by(chain, world.agent).try_into().unwrap();
    assert_eq!(text_of(&posted), "Done");
    assert!(drafts(chain).is_empty(), "the post took the draft's place");
}

#[test]
fn a_reply_in_a_thread_drafts_under_its_root_as_reply_to_arrives_before_any_text() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (_, request) = asked(&world);
    let posting = post_events(
        "toolu_t",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"#,
            r#""reply_to":1,"#,
            r#""text":"In the"#,
            r#" thread","ends_turn":true}"#,
        ],
    );
    through(chain, &request, &posting, 5);
    assert!(placed(chain).is_empty(), "the room alone");
    stream(chain, &request, &posting, &[5]);
    assert_eq!(
        placed(chain),
        [(Some(1), String::new())],
        "the thread opens as reply_to arrives, before any text"
    );
    assert_eq!(drafts(chain), [writing("")]);
    stream(chain, &request, &posting, &[6]);
    assert_eq!(placed(chain), [(Some(1), "In the".to_owned())]);
    from(chain, &request, &posting, 7);
    assert_eq!(placed(chain), [(Some(1), "In the thread".to_owned())]);
    end(chain, &request, posting.len() as u64);
    assert_eq!(
        placed(chain),
        [(Some(1), "In the thread".to_owned())],
        "the next model call keeps the draft of a post on its way"
    );
    ran(chain, "toolu_t");
    assert!(placed(chain).is_empty(), "the reply took the draft's place");
}

#[test]
fn a_turn_waiting_to_ask_its_model_again_drafts_nothing() {
    let world = world();
    let chain = &world.chain;
    let (_, request) = asked(&world);
    let limited =
        json!({ "type": "error", "error": { "type": "rate_limit_error", "message": "Slow down" } });
    answer(chain, &request, Answer::Output(response(429, limited)));
    assert!(drafts(chain).is_empty());
}

#[test]
fn a_mention_heard_while_a_call_waits_to_run_reaches_its_conversation_once() {
    let world = crate::tests::schedule::schemed();
    let chain = &world.chain;
    world.post(BO, "general", "b1", "ship it");
    let (thread, request) = asked(&world);
    let seq = message(chain, "b1").unwrap().seq;
    let reaction = format!(r#"{{"channel":"general","seq":{seq},"emoji":"👀"}}"#);
    let events = [
        vec![
            began(),
            calls(0, "toolu_r", "chat_react"),
            input(0, &reaction),
            stops(0),
        ],
        ended("tool_use").to_vec(),
    ]
    .concat();
    through(chain, &request, &events, 4);
    assert_eq!(
        call_state(chain, thread, "toolu_r"),
        Some(CallState::Relaying)
    );
    world.mention("m2", "and this");
    from(chain, &request, &events, 4);
    end(chain, &request, events.len() as u64);
    ran(chain, "toolu_r");
    let heard = |chain: &MockChain| {
        frames(chain, thread)
            .into_iter()
            .filter(|body| body.heard_input() && body.text().contains("and this"))
            .count()
    };
    assert_eq!(heard(chain), 1, "{:?}", frames(chain, thread));
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Seen." }]),
        "end_turn",
    );
    assert_eq!(heard(chain), 1, "{:?}", frames(chain, thread));
}

#[test]
fn a_draft_shown_and_then_posted_lands_once_though_a_message_reached_its_place_after_the_read() {
    let world = world();
    let bound = super::super::places::opened_at(&world, "general");
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    assert_eq!(thread, bound);
    let posting = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"#,
            r#""text":"Do"#,
            r#"ne","ends_turn":true}"#,
        ],
    );
    through(chain, &request, &posting, 5);
    stream(chain, &request, &posting, &[5]);
    assert_eq!(drafts(chain), [writing("Do")], "the draft shows");
    world.mention("m2", "one more thing");
    assert!(
        !held(chain, thread).is_empty(),
        "the mention reached the conversation after its read"
    );
    from(chain, &request, &posting, 6);
    end(chain, &request, posting.len() as u64);
    assert_eq!(drafts(chain), [writing("Done")], "the draft stays");
    ran(chain, "toolu_p");
    let (text, failed) = result_of(chain, thread, "toolu_p");
    assert!(!failed, "{text}");
    let posted: Vec<String> = posts_by(chain, world.agent).iter().map(text_of).collect();
    assert_eq!(posted, ["Done"], "one post, as written");
    assert!(drafts(chain).is_empty(), "the post took the draft's place");
}

#[test]
fn newer_public_post_keeps_its_text_while_an_older_post_is_still_running() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (_, request) = asked(&world);
    let first = post_events(
        "z_first",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"First","ends_turn":true}"#,
        ],
    );
    from(chain, &request, &first, 0);
    end(chain, &request, first.len() as u64);
    assert_eq!(drafts(chain), [writing("First")]);
    world.mention("m9", "and another");
    let (next, _) = open_request(chain);
    chain.at(4, 0);
    let second = post_events(
        "a_second",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Second","ends_turn":true}"#,
        ],
    );
    through(chain, &next, &second, 5);
    assert_eq!(drafts(chain), [writing("Second")]);
    from(chain, &next, &second, 5);
    end(chain, &next, second.len() as u64);
    assert_eq!(drafts(chain), [writing("Second")]);
    chain.at(5, 0);
    let_call_run(chain, "a_second");
    assert!(drafts(chain).is_empty());
    let_call_run(chain, "z_first");
    assert!(drafts(chain).is_empty());
}

#[test]
fn completed_newer_post_does_not_revive_an_older_post_before_its_turn_ends() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (_, request) = asked(&world);
    let first = post_events(
        "z_first",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"First","ends_turn":true}"#,
        ],
    );
    from(chain, &request, &first, 0);
    end(chain, &request, first.len() as u64);
    assert_eq!(drafts(chain), [writing("First")]);
    world.mention("m9", "and another");
    let (next, _) = open_request(chain);
    chain.at(4, 0);
    let second = post_events(
        "a_second",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Second","ends_turn":true}"#,
        ],
    );
    through(chain, &next, &second, 5);
    assert_eq!(drafts(chain), [writing("Second")]);
    stream(chain, &next, &second, &[5]);
    assert_eq!(drafts(chain), [writing("Second")]);
    chain.at(5, 0);
    let_call_run(chain, "a_second");
    assert!(drafts(chain).is_empty());
    from(chain, &next, &second, 6);
    end(chain, &next, second.len() as u64);
    assert!(drafts(chain).is_empty());
    let_call_run(chain, "z_first");
    assert!(drafts(chain).is_empty());
}

#[test]
fn restarted_newer_post_does_not_revive_an_older_pending_post() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (_, request) = asked(&world);
    let first = post_events(
        "z_first",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"First","ends_turn":true}"#,
        ],
    );
    from(chain, &request, &first, 0);
    end(chain, &request, first.len() as u64);
    assert_eq!(drafts(chain), [writing("First")]);
    world.mention("m9", "and another");
    let (next, _) = open_request(chain);
    chain.at(4, 0);
    let second = post_events(
        "a_second",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Second","ends_turn":true}"#,
        ],
    );
    through(chain, &next, &second, 5);
    assert_eq!(drafts(chain), [writing("Second")]);
    stream(chain, &next, &second, &[5]);
    assert_eq!(drafts(chain), [writing("Second")]);
    stream(chain, &next, &[began()], &[0]);
    assert!(drafts(chain).is_empty());
}

#[test]
fn restarted_post_order_uses_tool_position_within_one_turn() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let mut events = post_events(
        "z_first",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"First","ends_turn":true}"#,
        ],
    );
    events.truncate(6);
    events.extend([
        calls(2, "a_second", "post"),
        input(2, r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Second","ends_turn":true}"#),
        stops(2),
    ]);
    from(chain, &request, &events, 0);
    assert_eq!(drafts(chain), [writing("Second")]);
    let host = chain.host(PROGRAM);
    let ctx = host.query(chain.env(PROGRAM));
    let first = crate::state::CALL_POSITIONS
        .get(&ctx, &(thread, "z_first".into()))
        .unwrap()
        .unwrap();
    let second = crate::state::CALL_POSITIONS
        .get(&ctx, &(thread, "a_second".into()))
        .unwrap()
        .unwrap();
    assert_eq!(first.0, second.0);
    assert!(first.1 < second.1);
    stream(chain, &request, &[began()], &[0]);
    assert!(drafts(chain).is_empty());
}

#[test]
fn a_read_whose_reply_starts_over_while_it_reads_is_held_on_no_line() {
    let world = crate::tests::schedule::schemed();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = [
        vec![
            began(),
            calls(0, "toolu_g", "files_grep"),
            input(0, r#"{"pattern":"needle"}"#),
            stops(0),
        ],
        ended("tool_use").to_vec(),
    ]
    .concat();
    through(chain, &request, &events, 4);
    let (id, blob) = read_answered(chain, "toolu_g");
    let again = [
        vec![began(), writes(0, "Done.")],
        vec![stops(0)],
        ended("end_turn").to_vec(),
    ]
    .concat();
    from(chain, &request, &again, 0);
    end(chain, &request, again.len() as u64);
    let state = call_state(chain, thread, "toolu_g");
    assert!(
        matches!(state, Some(CallState::Voided { .. })),
        "the reply started over: {state:?}"
    );
    chain.ready_read(id).unwrap();
    let held = holding(chain, &blob);
    assert!(
        held.is_empty(),
        "a read voided while it read is held on no line: {held:?}"
    );
}

#[test]
fn a_reply_that_starts_over_while_its_tools_file_is_read_places_the_new_replys_call_alone() {
    use crate::tests::file_tools::{CHANNEL, CHANNEL_FILE};
    let world = crate::tests::forge_tools::world();
    let chain = &world.chain;
    commit(chain, ADA, CHANNEL_FILE, CHANNEL);
    let (thread, request) = asked(&world);
    {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        crate::copies::COPIES.remove(&ctx, &CHANNEL_FILE.to_owned());
    }
    chain.stow_away(&copies::chunk(CHANNEL.as_bytes()));
    let calling = |call: &str| {
        vec![
            began(),
            calls(0, call, "channel_name"),
            input(0, r#"{"channel":"general"}"#),
            stops(0),
        ]
    };
    let old = calling("toolu_old");
    through(chain, &request, &old, old.len());
    assert!(copies::files_are_asked(chain));
    let new = [calling("toolu_new"), ended("tool_use").to_vec()].concat();
    from(chain, &request, &new, 0);
    end(chain, &request, new.len() as u64);
    copies::files_answer(chain);
    ran(chain, "toolu_new");
    let (text, failed) = result_of(chain, thread, "toolu_new");
    assert!(
        !failed && text.contains("general is called general"),
        "{text}"
    );
    assert_eq!(call_state(chain, thread, "toolu_old"), None);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

fn runs(call: &str) -> Vec<Vec<u8>> {
    let said = vec![
        began(),
        calls(0, call, "run"),
        input(0, r#"{"command":["make"]}"#),
        stops(0),
    ];
    [said, ended("tool_use").to_vec()].concat()
}

#[test]
fn a_call_voided_while_its_tools_file_is_read_never_runs() {
    use crate::tests::stranded::{PODS, run_file_moves_on, tooled};
    let world = tooled();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    through(chain, &request, &runs("toolu_old"), 4);
    let placed = call_state(chain, thread, "toolu_old");
    assert_eq!(placed, Some(CallState::Relaying));
    run_file_moves_on(chain, "Run one thing.");
    chain.at(5, 0);
    assert!(copies::files_are_asked(chain), "its run waits for the file");
    let new = runs("toolu_new");
    from(chain, &request, &new, 0);
    end(chain, &request, new.len() as u64);
    assert_eq!(
        thread_row(chain, thread).open_calls,
        0,
        "nobody waits for a call taken back before it ran, though its run be cut off"
    );
    copies::files_answer(chain);
    chain.at(8, 0);
    let [run]: [RequestRow; 1] = assigned(chain, PODS).try_into().unwrap();
    let done = response(200, json!({ "exit_code": 0 }));
    answer(chain, &run, Answer::Output(done));
    let (text, failed) = result_of(chain, thread, "toolu_new");
    assert!(!failed, "{text}");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_whole_reply_two_wakes_find_cut_off_is_one_turn_whose_call_runs_once() {
    use crate::tests::stranded::{PODS, resumed, run_file_moves_on, tooled, updated};
    let world = tooled();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    run_file_moves_on(chain, "Run one thing.");
    let reply = runs("toolu_run");
    through(chain, &request, &reply, reply.len());
    assert_eq!(call_state(chain, thread, "toolu_run"), None);
    updated(chain, 5);
    chain.cancel_parked(PROGRAM);
    resumed(chain, thread);
    assert!(
        copies::files_are_asked(chain),
        "its turn waits for the file"
    );
    resumed(chain, thread);
    copies::files_answer(chain);
    assert_eq!(turns(chain, thread).len(), 1);
    chain.at(8, 0);
    let [run]: [RequestRow; 1] = assigned(chain, PODS).try_into().unwrap();
    let done = response(200, json!({ "exit_code": 0 }));
    answer(chain, &run, Answer::Output(done));
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

mod fates;
mod frame;

fn since(chain: &MockChain, thread: u64, held: &Option<(u64, Partial)>) -> crate::PartialDelta {
    let after = held.as_ref().and_then(|(reply, partial)| {
        Some(crate::PieceAt {
            reply: *reply,
            seq: partial.next_seq.checked_sub(1)?,
        })
    });
    let asked = Query::PartialSince {
        thread,
        after,
        page: PageRequest::every(),
    };
    let Reply::PartialSince(Some(delta)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert!(delta.pieces.next.is_none());
    delta
}

#[test]
fn a_reader_holding_a_draft_grows_it_from_the_pieces_after_what_it_holds() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let posting = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"#,
            r#""text":"Do"#,
            r#"ne","ends_turn":true}"#,
        ],
    );
    let mut held: Option<(u64, Partial)> = None;
    for seq in 0..7 {
        stream(chain, &request, &posting, &[seq]);
        let delta = since(chain, thread, &held);
        let kept = (held.as_ref())
            .filter(|(reply, _)| *reply == delta.reply)
            .map(|(_, partial)| partial);
        let grown = crate::grown_partial(kept, &delta.head, &delta.pieces.items);
        assert_eq!(Some(&grown), partial(chain, thread).as_ref(), "event {seq}");
        held = Some((delta.reply, grown));
    }
    let again = [began(), writes(0, "Starting over.")];
    stream(chain, &request, &again, &[0, 1]);
    let delta = since(chain, thread, &held);
    let before = held.as_ref().map(|(reply, _)| *reply);
    assert_ne!(Some(delta.reply), before, "a restart is a new reply");
    let grown = crate::grown_partial(None, &delta.head, &delta.pieces.items);
    assert_eq!(Some(grown), partial(chain, thread));
}

#[test]
fn a_mark_shows_a_post_being_written_and_its_text_alone_moves_no_mark() {
    let world = world();
    super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let posting = post_events(
        "toolu_p",
        &[
            r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"#,
            r#""text":"Do"#,
            r#"ne","ends_turn":true}"#,
        ],
    );
    through(chain, &request, &posting, 6);
    let general = ::conversations::Address::of(chat::room("general"));
    let asked = Query::Marks {
        at: general.clone(),
        page: PageRequest::every(),
    };
    let marks = || {
        let Reply::Marks(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!()
        };
        page.items
    };
    let begun = marks();
    let states: Vec<_> = (begun.iter())
        .map(|mark| (mark.conversation, mark.state))
        .collect();
    assert_eq!(states, [(thread, ActivityState::Answering)]);
    stream(chain, &request, &posting, &[6]);
    assert_eq!(marks(), begun, "its text grew and no mark moved");
}
