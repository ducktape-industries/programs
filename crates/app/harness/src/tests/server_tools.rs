//! Server-tool continuations preserve use/result order and hold later input until answered.
use super::*;
use crate::as_sent::to_anthropic;

pub(super) fn searcher() -> Config {
    Config {
        server_tools: vec![ServerTool::WebSearch, ServerTool::WebFetch],
        ..scout()
    }
}

pub(super) fn searched_and_fetched() -> Value {
    json!([
        { "type": "text", "text": "Looking it up." },
        {
            "type": "server_tool_use",
            "id": "srvtoolu_1",
            "name": "web_search",
            "input": { "query": "ducktape" },
        },
        {
            "type": "web_search_tool_result",
            "tool_use_id": "srvtoolu_1",
            "content": [{
                "type": "web_search_result",
                "url": "https://ducktape.example",
                "title": "Ducktape",
                "encrypted_content": "EqgfCioIARgB",
                "page_age": "April 30, 2025",
            }],
        },
        {
            "type": "server_tool_use",
            "id": "srvtoolu_2",
            "name": "web_fetch",
            "input": { "url": "https://ducktape.example" },
        },
        {
            "type": "web_fetch_tool_result",
            "tool_use_id": "srvtoolu_2",
            "content": {
                "type": "web_fetch_result",
                "url": "https://ducktape.example",
                "content": {
                    "type": "document",
                    "source": {
                        "type": "text",
                        "media_type": "text/plain",
                        "data": "Ducktape is a network.",
                    },
                    "title": "Ducktape",
                },
                "retrieved_at": "2026-10-18T10:00:00Z",
            },
        },
        {
            "type": "text",
            "text": "Ducktape is a network.",
            "citations": [{
                "type": "web_search_result_location",
                "url": "https://ducktape.example",
                "title": "Ducktape",
                "encrypted_index": "Eo8BCioIAhgB",
                "cited_text": "Ducktape is a network.",
            }],
        },
    ])
}

fn typed(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .filter(|tool| tool.get("type").is_some())
        .cloned()
        .collect()
}

#[test]
fn server_tools_are_offered_only_to_an_agent_that_lists_them() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    let (request, head) = open_request(chain);
    let tools = provider_body(chain, &request)["tools"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(tools.len(), tools::CATALOG.len());
    assert!(typed(&tools).is_empty(), "{tools:?}");
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );

    commit(chain, ADA, CONFIG, &md(&searcher()));
    world.mention("m2", "look it up");
    let (request, searching) = open_request(chain);
    let tools = provider_body(chain, &request)["tools"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(tools.len(), tools::CATALOG.len() + 2);
    assert_eq!(
        typed(&tools),
        [
            json!({ "type": "web_search_20250305", "name": "web_search" }),
            json!({
                "type": "web_fetch_20250910",
                "name": "web_fetch",
                "cache_control": { "type": "ephemeral", "ttl": "1h" },
            }),
        ]
    );
    assert_eq!(
        head.headers, searching.headers,
        "no beta header of their own"
    );
}

pub(super) fn said_on_one_account(
    chain: &MockChain,
    content: Value,
    stop: &str,
    input_tokens: u64,
) {
    let (request, _) = open_request(chain);
    let said = reply(content, stop, input_tokens);
    let mut said: http::Response = abi::decode(&said).unwrap();
    said.headers.push(("x-ccs-account".into(), "a".into()));
    answer(chain, &request, Answer::Output(abi::encode(&said)));
}

#[test]
fn a_search_and_a_fetch_are_kept_as_sent_never_run_and_sent_back_whole_to_their_account_and_as_words_to_any_other()
 {
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "what is ducktape?", Some(WINDOW));
    chain.at(3, 0);
    said_on_one_account(chain, searched_and_fetched(), "end_turn", 40);

    let asked = Query::Calls {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Calls(calls) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert!(calls.items.is_empty(), "{:?}", calls.items);
    assert!(assigned(chain, RELAY).is_empty(), "nothing relays");
    assert!(called(chain).is_empty(), "no request runs them");
    let Some(Body::Turn { said, .. }) = frames(chain, thread).pop() else {
        panic!("the reply is the last frame");
    };
    assert_eq!(said.len(), 6);
    assert!(matches!(said[5], Said::Cited { .. }), "{said:?}");
    assert_eq!(
        thread_row(chain, thread).context,
        Context::Measured(40 + 3 + 5),
        "their tokens count as the reply's usage says"
    );

    world.mention("m2", "and then?");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(sent["messages"][1]["role"], "assistant");
    assert_eq!(sent["messages"][1]["content"], searched_and_fetched());
    let mut asked: model_wire::Request = serde_json::from_value(body(chain, &request)).unwrap();
    asked.target = model_wire::Target::Unpinned;
    let refitted = to_anthropic(&asked, anthropic::Ask::Turn);
    assert_eq!(
        refitted["messages"][1]["content"],
        json!([
            {"type":"text", "text":"Looking it up."},
            {"type":"text", "text":"Ducktape is a network."},
        ])
    );
    let after = &refitted["messages"][2];
    assert_eq!(after["role"], "user");
    let quoted = after["content"][0]["text"].as_str().unwrap();
    for fact in [
        "Web search for: ducktape",
        "Search results:\n> Ducktape https://ducktape.example",
        "Page requested: https://ducktape.example",
        "Page returned:\n> https://ducktape.example\n> Ducktape is a network.",
        "Cited sources:\n> Ducktape https://ducktape.example",
    ] {
        assert!(quoted.contains(fact), "{quoted}");
    }
    assert!(!quoted.contains("[web_"));
    assert_eq!(
        &after["content"].as_array().unwrap()[1..],
        sent["messages"][2]["content"]
            .as_array()
            .unwrap()
            .as_slice()
    );
}

#[test]
fn input_heard_while_a_turn_pauses_mid_fetch_waits_until_the_continuation_is_answered() {
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "fetch it", Some(WINDOW));
    world.mention("m2", "and this too");
    chain.at(3, 0);
    let all = searched_and_fetched();
    let blocks = all.as_array().unwrap();
    let paused = json!(blocks[3..4].to_vec());
    said_on_one_account(chain, paused, "pause_turn", 10);
    assert_eq!(
        held(chain, thread).len(),
        1,
        "the post waits behind the paused turn"
    );
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    let messages = sent["messages"].as_array().unwrap();
    assert_eq!(
        messages.last().unwrap()["role"],
        "assistant",
        "{messages:?}"
    );
    assert!(
        !sent["messages"].to_string().contains("and this too"),
        "nothing follows the server tool's use: {messages:?}"
    );
    chain.at(4, 0);
    model_says(chain, json!(blocks[4..].to_vec()), "end_turn");
    assert!(
        held(chain, thread).is_empty(),
        "the continuation is answered"
    );
    let bodies = frames(chain, thread);
    let [
        ..,
        Body::Turn { stop: first, .. },
        Body::Turn { stop: last, .. },
        said,
    ] = &bodies[..]
    else {
        panic!("the paused turn, its continuation, then the post: {bodies:?}");
    };
    assert_eq!((*first, *last), (Stop::Pause, Stop::EndTurn));
    assert!(said.text().contains("and this too"), "{said:?}");
    let (request, _) = open_request(chain);
    assert!(
        provider_body(chain, &request)["messages"]
            .to_string()
            .contains("and this too")
    );
}

#[test]
fn a_tool_changed_while_a_turn_pauses_mid_fetch_is_told_beside_the_next_input() {
    use super::file_tools::{CHANNEL, CHANNEL_FILE, told};
    let world = super::forge_tools::world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    world.opened("m1", "fetch it", Some(WINDOW));
    let (first, _) = told(chain);
    commit(chain, ADA, CHANNEL_FILE, CHANNEL);
    chain.at(3, 0);
    let all = searched_and_fetched();
    let blocks = all.as_array().unwrap();
    model_says(chain, json!(blocks[3..4].to_vec()), "pause_turn");
    assert_eq!(told(chain), (first.clone(), Vec::new()));
    chain.at(4, 0);
    model_says(chain, json!(blocks[4..].to_vec()), "end_turn");
    world.mention("m2", "name a channel");
    let (tools, changes) = told(chain);
    assert_eq!(tools, first);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0]["defined"][0]["name"], "channel_name");
}

#[test]
fn the_context_changed_while_a_turn_pauses_mid_fetch_is_told_beside_the_next_input() {
    use super::network_context::{ROOT, posts, told_of_a_network};
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    told_of_a_network(chain);
    let thread = world.opened("m1", "fetch it", Some(WINDOW));
    let network = format!("{ROOT}/network.md");
    commit(chain, ADA, &network, "A changed network.");
    chain.at(3, 0);
    let all = searched_and_fetched();
    let blocks = all.as_array().unwrap();
    said_on_one_account(chain, json!(blocks[3..4].to_vec()), "pause_turn", 10);
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request)["messages"].to_string();
    assert!(sent.contains("server_tool_use"), "{sent}");
    assert_eq!(posts(chain, thread).len(), 1, "nothing is told mid turn");
    chain.at(4, 0);
    model_says(chain, json!(blocks[4..].to_vec()), "end_turn");
    world.mention("m2", "name a channel");
    let heard = posts(chain, thread);
    let changed = heard
        .iter()
        .filter(|text| text.contains("A changed network."));
    assert_eq!(changed.count(), 1, "{heard:?}");
}

fn continuation_refused(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let refused = json!({
        "type": "error",
        "error": { "type": "invalid_request_error", "message": "continuation refused" },
    });
    answer(chain, &request, Answer::Output(response(400, refused)));
}

#[test]
fn a_paused_turn_given_up_keeps_no_unanswered_server_tool_use_ahead_of_the_input_held_behind_it() {
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "search and fetch it", Some(WINDOW));
    world.mention("m2", "and this too");
    chain.at(3, 0);
    let all = searched_and_fetched();
    let blocks = all.as_array().unwrap();
    let mut paused = blocks[..4].to_vec();
    let thought = json!({ "type": "thinking", "thinking": "", "signature": "sig-fetch" });
    paused.insert(3, thought);
    said_on_one_account(chain, json!(paused), "pause_turn", 10);
    assert_eq!(held(chain, thread).len(), 1);
    chain.at(4, 0);
    continuation_refused(chain);
    assert!(held(chain, thread).is_empty(), "the turn was given up");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    let messages = sent["messages"].as_array().unwrap();
    assert_eq!(messages[1]["role"], "assistant", "{messages:?}");
    assert_eq!(
        messages[1]["content"],
        json!(blocks[..3].to_vec()),
        "the search its result answers stays, the fetch nothing answered goes with the thought before it"
    );
    assert!(
        messages[2].to_string().contains("and this too"),
        "{messages:?}"
    );
    assert!(!sent["messages"].to_string().contains("srvtoolu_2"));
}

#[test]
fn a_paused_turn_given_up_with_nothing_but_an_unanswered_use_is_left_out_as_a_notice() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "fetch it", Some(WINDOW));
    world.mention("m2", "and this too");
    chain.at(3, 0);
    let all = searched_and_fetched();
    let blocks = all.as_array().unwrap();
    model_says(chain, json!(blocks[3..4].to_vec()), "pause_turn");
    chain.at(4, 0);
    continuation_refused(chain);
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    let messages = sent["messages"].as_array().unwrap();
    assert_eq!(
        messages.len(),
        1,
        "both inputs are one message: {messages:?}"
    );
    let text = messages[0].to_string();
    assert!(
        text.contains("fetch it") && text.contains("and this too"),
        "{text}"
    );
    assert!(!sent["messages"].to_string().contains("server_tool_use"));
    let bodies = frames(chain, thread);
    assert!(
        !bodies.iter().any(|body| matches!(body, Body::Turn { .. })),
        "{bodies:?}"
    );
}

#[test]
fn a_summary_never_ends_between_a_server_tools_use_and_its_result() {
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    let config = Config {
        compact_at: Some(1000),
        ..searcher()
    };
    commit(chain, ADA, CONFIG, &md(&config));
    let thread = world.opened("m1", "look it up", Some(WINDOW));
    chain.at(3, 0);
    said_on_one_account(chain, deferred_behind_two_calls(), "tool_use", 10);
    chain.at(4, 0);
    both_calls_arrive(chain, 5);
    let search = ["srvtoolu_deferred"];
    let uses = |messages: &[Value]| server_blocks(messages, "server_tool_use", "id");
    assert_eq!(
        uses(&sent_messages(chain)),
        search,
        "the ask behind the calls' results carries the search for the API to run"
    );
    let found = json!({
        "type": "web_search_tool_result",
        "tool_use_id": "srvtoolu_deferred",
        "content": [],
    });
    let more = tool_use("toolu_c", "network_accounts", json!({}));
    said_on_one_account(chain, json!([found, more]), "tool_use", 2000);
    chain.at(8, 0);
    let_call_run(chain, "toolu_c");
    chain.at(10, 0);
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    let covered = sent_messages(chain);
    assert!(
        uses(&covered).is_empty(),
        "the summary ends ahead of the turn whose search is answered after it: {covered:?}"
    );
    let asking = thread_row(chain, thread).asking;
    let searched = deferred_turn_seq(chain, thread);
    assert!(
        matches!(asking, Asking::Compacting { through } if through < searched),
        "{asking:?}"
    );
    summarized(chain, "Ada asked to look it up.");
    let messages = sent_messages(chain);
    assert_eq!(uses(&messages), search);
    assert_eq!(
        server_blocks(&messages, "web_search_tool_result", "tool_use_id"),
        search,
        "the turn after the summary carries the search with its result"
    );
}

#[test]
fn a_server_tools_use_no_turn_answers_does_not_hold_later_inputs_out_of_a_summary() {
    let world = world();
    let chain = &world.chain;
    let config = Config {
        compact_at: Some(1000),
        ..searcher()
    };
    commit(chain, ADA, CONFIG, &md(&config));
    world.opened("m1", "look it up", Some(WINDOW));
    chain.at(3, 0);
    let all = searched_and_fetched();
    let blocks = all.as_array().unwrap();
    model_says(chain, json!([blocks[0], blocks[3]]), "end_turn");
    chain.at(4, 0);
    world.mention("m2", "and this too");
    chain.at(5, 0);
    let done = json!({ "type": "text", "text": "Done." });
    model_says_after(chain, json!([done]), "end_turn", 2000);
    chain.at(6, 0);
    world.agent_mention("m3", "once more");
    chain.at(7, 0);
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(sent["compaction"], json!({ "type": "summarize" }));
    let messages = sent["messages"].to_string();
    assert!(
        messages.contains("and this too"),
        "the summary reaches past the unanswered fetch: {messages}"
    );
    assert!(!messages.contains("srvtoolu_2"), "{messages}");
}

#[test]
fn exhausted_paused_continuation_keeps_its_tool_use_and_held_input_for_explicit_pickup() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "fetch it", Some(WINDOW));
    world.mention("m2", "and this too");
    chain.at(3, 0);
    let all = searched_and_fetched();
    let blocks = all.as_array().unwrap();
    model_says(chain, json!(blocks[3..4].to_vec()), "pause_turn");
    let mut height = 4;
    for failure in 1..=4 {
        chain.at(height, 0);
        let (request, _) = open_request(chain);
        answer(
            chain,
            &request,
            Answer::Output(response(
                429,
                json!({"error":{"type":"rate_limit_error","message":"pool rejected"}}),
            )),
        );
        if failure < 4 {
            height += (1u64 << (failure - 1)) + 1;
        }
    }
    assert_eq!(held(chain, thread).len(), 1);
    assert!(thread_row(chain, thread).paused());
    chain
        .submit(signed(BO), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert!(called(chain).is_empty());
    chain
        .submit(signed(BO), PROGRAM, &Op::Retry { thread })
        .unwrap();
    let messages = sent_messages(chain);
    assert_eq!(messages.last().unwrap()["role"], "user", "{messages:?}");
    let sent = json!(messages).to_string();
    assert!(
        !sent.contains("web_fetch"),
        "an account that can't run the fetch is asked afresh: {sent}"
    );
    assert!(frames(chain, thread).iter().any(|body| matches!(body, Body::Turn { said, .. } if format!("{said:?}").contains("srvtoolu_2"))), "the raw use stays in retained context");
    assert!(
        !sent.contains("and this too"),
        "input cannot split a tool use/result: {sent}"
    );
    chain.at(height + 1, 0);
    model_says(chain, json!(blocks[4..].to_vec()), "end_turn");
    assert!(held(chain, thread).is_empty());
    let (request, _) = open_request(chain);
    assert!(
        provider_body(chain, &request)["messages"]
            .to_string()
            .contains("and this too")
    );
}

fn deferred_behind_two_calls() -> Value {
    json!([
        { "type": "thinking", "thinking": "", "signature": "sig-deferred" },
        tool_use("toolu_a", "network_accounts", json!({})),
        tool_use("toolu_b", "network_accounts", json!({})),
        {
            "type": "server_tool_use",
            "id": "srvtoolu_deferred",
            "name": "web_search",
            "input": { "query": "ducktape" },
        },
    ])
}

fn deferred_world() -> (World, u64) {
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    commit(&world.chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "look it up", Some(WINDOW));
    world.chain.at(3, 0);
    said_on_one_account(&world.chain, deferred_behind_two_calls(), "tool_use", 10);
    (world, thread)
}

fn refused_once(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let refused = json!({
        "type": "error",
        "error": { "type": "invalid_request_error", "message": "refused" },
    });
    answer(chain, &request, Answer::Output(response(400, refused)));
}

fn both_calls_arrive(chain: &MockChain, at: u64) {
    chain.at(at, 0);
    let_call_run(chain, "toolu_a");
    let_call_run(chain, "toolu_b");
    chain.at(at + 2, 0);
}

fn a_message_and_both_calls_arrive(world: &World, at: u64) {
    world.mention("m9", "and one more thing");
    both_calls_arrive(&world.chain, at);
}

fn content(message: &Value) -> Vec<Value> {
    message["content"].as_array().cloned().unwrap_or_default()
}

fn server_blocks(messages: &[Value], kind: &str, key: &str) -> Vec<String> {
    messages
        .iter()
        .flat_map(content)
        .filter(|block| block["type"] == kind)
        .filter_map(|block| block[key].as_str().map(str::to_owned))
        .collect()
}

fn every_call_answered_first(messages: &[Value]) {
    for (index, message) in messages.iter().enumerate() {
        let mut calls: Vec<String> = content(message)
            .iter()
            .filter(|block| block["type"] == "tool_use")
            .filter_map(|block| block["id"].as_str().map(str::to_owned))
            .collect();
        if calls.is_empty() {
            continue;
        }
        let next = &messages[index + 1];
        assert_eq!(next["role"], "user", "{messages:?}");
        let mut answered: Vec<String> = content(next)
            .iter()
            .take_while(|block| block["type"] == "tool_result")
            .filter_map(|block| block["tool_use_id"].as_str().map(str::to_owned))
            .collect();
        calls.sort();
        answered.sort();
        assert_eq!(answered, calls, "{next}");
    }
}

fn deferred_turn_seq(chain: &MockChain, thread: u64) -> u64 {
    let asked = Query::Frames {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Frames(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!()
    };
    page.items
        .into_iter()
        .find(|frame| format!("{:?}", frame.body).contains("srvtoolu_deferred"))
        .map(|frame| frame.seq)
        .expect("the deferred turn is kept")
}

fn as_sealed_before_a_deferred_search_was_held(chain: &MockChain, thread: u64) -> Option<BlobId> {
    use crate::state::{ANSWERED, FRAMES, LANES, SEALED, THREADS};
    let seq = deferred_turn_seq(chain, thread);
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let mut row = THREADS.get(&ctx, &thread).unwrap().unwrap();
    let sealed_already = row.tail_from > seq;
    if sealed_already {
        return None;
    }
    let turn = FRAMES.get(&ctx, &(thread, seq)).unwrap().unwrap();
    let lane = LANES.get(&ctx, &(thread, seq)).unwrap().unwrap();
    let by = ANSWERED.get(&ctx, &(thread, seq)).unwrap().unwrap();
    let lanes = crate::wire::Lanes::from([(
        seq,
        model_wire::Lane {
            provider: lane.provider,
            model: lane.model,
            service: Some(by.service),
            account: by.account,
        },
    )]);
    let beside = crate::wire::Beside::default();
    let first = row.sealed == 0 && row.summary.is_none();
    let text = crate::wire::message(
        Role::Assistant,
        std::slice::from_ref(&turn),
        &beside,
        &lanes,
        first,
    );
    let part = chain.put_blob(PART, text.into_bytes()).unwrap();
    let sealed = Sealed {
        end: seq,
        role: Role::Assistant,
        wire: Wire::Harness,
        part,
    };
    SEALED.put(&ctx, &(thread, row.sealed), &sealed);
    row.sealed += 1;
    row.tail_from = seq + 1;
    THREADS.put(&ctx, &thread, &row);
    Some(part)
}

fn first_sealed_part_marked(chain: &MockChain, thread: u64) -> BlobId {
    use crate::state::SEALED;
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let mut sealed = SEALED
        .get(&ctx, &(thread, 0))
        .unwrap()
        .expect("a part is sealed");
    let mut text = host.borrow().blobs[&sealed.part].body.clone();
    text.push(b' ');
    sealed.part = chain.put_blob(PART, text).unwrap();
    SEALED.put(&ctx, &(thread, 0), &sealed);
    sealed.part
}

#[test]
fn a_search_deferred_behind_calls_and_a_message_is_left_out_and_every_call_is_answered() {
    let (world, thread) = deferred_world();
    let chain = &world.chain;
    assert!(called(chain).is_empty(), "the receipts ask nothing");
    a_message_and_both_calls_arrive(&world, 5);
    let messages = sent_messages(chain);
    assert!(
        server_blocks(&messages, "server_tool_use", "id").is_empty(),
        "{messages:?}"
    );
    every_call_answered_first(&messages);
    let turn = messages
        .iter()
        .find(|message| message.to_string().contains("toolu_a") && message["role"] == "assistant")
        .expect("the turn with the calls is sent");
    let kinds: Vec<Value> = content(turn)
        .iter()
        .map(|block| block["type"].clone())
        .collect();
    assert_eq!(
        kinds.iter().filter(|kind| **kind == "tool_use").count(),
        2,
        "{turn}"
    );
    let stored = frames(chain, thread);
    assert!(
        stored.iter().any(|body| matches!(body, Body::Turn { said, .. } if said.iter().any(|said| matches!(said, Said::ServerToolUse { id, .. } if id == "srvtoolu_deferred")))),
        "the stored turn keeps its use: {stored:?}"
    );
}

#[test]
fn a_part_sealed_with_a_deferred_search_ahead_of_text_is_sealed_again_once_without_it() {
    let (world, thread) = deferred_world();
    let chain = &world.chain;
    assert!(called(chain).is_empty(), "the receipts ask nothing");
    let old = as_sealed_before_a_deferred_search_was_held(chain, thread);
    a_message_and_both_calls_arrive(&world, 5);
    let (request, _) = open_request(chain);
    let messages = sent_messages(chain);
    assert!(
        server_blocks(&messages, "server_tool_use", "id").is_empty(),
        "{messages:?}"
    );
    every_call_answered_first(&messages);
    let parts = request.parts();
    assert!(
        old.is_none_or(|old| !parts.contains(&old)),
        "the old part is not sent"
    );
    assert_eq!(
        thread_row(chain, thread).tail_from,
        deferred_turn_seq(chain, thread),
        "the deferred turn is held unsealed"
    );
    let marked = first_sealed_part_marked(chain, thread);
    refused_once(chain);
    world.mention("m2", "and now?");
    let (request, _) = open_request(chain);
    assert!(
        request.parts().contains(&marked),
        "a later ask seals nothing again"
    );
    let messages = sent_messages(chain);
    assert!(
        server_blocks(&messages, "server_tool_use", "id").is_empty(),
        "{messages:?}"
    );
}

#[test]
fn a_search_answered_in_its_own_turn_goes_back_unchanged_beside_the_call_it_ran_with() {
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    world.opened("m1", "look it up", Some(WINDOW));
    chain.at(3, 0);
    let searched = searched_and_fetched();
    let pair = searched.as_array().unwrap()[1..3].to_vec();
    let mut said = vec![tool_use("toolu_a", "network_accounts", json!({}))];
    said.extend(pair.clone());
    said_on_one_account(chain, json!(said), "tool_use", 10);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    chain.at(5, 0);
    let_call_run(chain, "toolu_a");
    chain.at(7, 0);
    let messages = sent_messages(chain);
    let turn = messages
        .iter()
        .find(|message| message.to_string().contains("toolu_a") && message["role"] == "assistant")
        .expect("the turn with the call is sent");
    let sent: Vec<Value> = content(turn)
        .into_iter()
        .filter(|block| block["type"] != "tool_use")
        .collect();
    assert_eq!(sent, pair, "{turn}");
    every_call_answered_first(&messages);
}

fn moved_to_another_account(chain: &MockChain, thread: u64, at: u64) -> Called {
    let (call, _) = super::accounts::turn_open(chain, thread);
    let limited = NodeSaid::Limited {
        id: call.id,
        until: Some(4_000_000_000),
    };
    super::accounts::from_node(chain, limited);
    chain.at(at, 0);
    let (moved, _) = super::accounts::turn_open(chain, thread);
    assert_ne!(moved.ask.account, call.ask.account);
    moved
}

fn last_turn(messages: &Value) -> Value {
    let messages = messages.as_array().unwrap().iter();
    let mut turns = messages.filter(|message| message["role"] == "assistant");
    turns.next_back().expect("a turn is sent").clone()
}

fn types(message: &Value) -> Vec<Value> {
    let blocks = content(message).into_iter();
    blocks.map(|block| block["type"].clone()).collect()
}

fn deferred_with_two_accounts() -> (World, u64) {
    let mut world = world();
    super::accounts::offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "look it up", Some(WINDOW));
    chain.at(3, 0);
    said_on_one_account(chain, deferred_behind_two_calls(), "tool_use", 10);
    both_calls_arrive(chain, 5);
    let sent = json!(sent_messages(chain));
    assert_eq!(
        types(&last_turn(&sent)),
        ["thinking", "tool_use", "tool_use", "server_tool_use"],
        "its own account runs the search"
    );
    (world, thread)
}

#[test]
fn a_turn_with_a_search_pending_ends_in_its_calls_once_model_moves_the_call_to_another_account() {
    let (world, thread) = deferred_with_two_accounts();
    let chain = &world.chain;
    let moved = moved_to_another_account(chain, thread, 8);
    let sent = provider_body(chain, &moved)["messages"].clone();
    assert_eq!(
        types(&last_turn(&sent)),
        ["thinking", "tool_use", "tool_use"],
        "words after the calls read as a prefill, which the API refuses"
    );
    every_call_answered_first(sent.as_array().unwrap());
}

#[test]
fn a_call_asked_again_after_a_429_carries_its_pending_search_as_it_was_said() {
    let (world, thread) = deferred_with_two_accounts();
    let chain = &world.chain;
    super::accounts::limited_as(chain, thread, "a");
    chain.at(8, 0);
    chain.at(9, 0);
    let (again, pinned) = super::accounts::turn_open(chain, thread);
    assert_eq!(pinned, None);
    let turn = last_turn(&body(chain, &again)["messages"]);
    assert_eq!(turn["lane"]["account"], "a", "{turn}");
    assert_eq!(
        turn["blocks"][3]["kind"], "server_tool_use",
        "the node that answers judges what its account reads: {turn}"
    );
}

#[test]
fn a_turn_paused_only_to_search_leaves_nothing_once_another_account_answers_in_its_place() {
    let mut world = world();
    super::accounts::offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "look it up", Some(WINDOW));
    chain.at(3, 0);
    let deferred = deferred_behind_two_calls();
    let paused = json!([deferred[0], deferred[3]]);
    said_on_one_account(chain, paused, "pause_turn", 10);
    chain.at(4, 0);
    let moved = moved_to_another_account(chain, thread, 5);
    let sent = provider_body(chain, &moved)["messages"].clone();
    let roles: Vec<&Value> = (sent.as_array().unwrap().iter())
        .map(|message| &message["role"])
        .collect();
    assert_eq!(roles, ["user"], "the request is asked afresh: {sent}");
    super::accounts::says_as(chain, thread, "b");
    world.mention("m2", "and then?");
    chain.at(6, 0);
    let messages = sent_messages(chain);
    let turns: Vec<Vec<Value>> = messages
        .iter()
        .filter(|message| message["role"] == "assistant")
        .map(types)
        .collect();
    assert_eq!(turns, [["text"]], "{messages:?}");
}

fn streamed_whole_after_a_switch(chain: &MockChain, at: u64, content: Value) {
    let (request, _) = open_request(chain);
    super::stranded::updated(chain, at);
    chain.cancel_parked(PROGRAM);
    let said: http::Response = abi::decode(&reply(content, "end_turn", 20)).unwrap();
    let message: Value = serde_json::from_slice(&said.body).unwrap();
    let events = super::adapted::adapted(&super::adapted::streamed(&message));
    let events = (0u64..).zip(events).map(|(seq, data)| model::Event {
        id: request.id,
        seq,
        data,
    });
    by_node(chain, NodeSaid::Events(events.collect())).unwrap();
}

#[test]
fn a_deferred_search_whose_result_came_in_a_turn_a_switch_cut_goes_back_as_words_with_it() {
    let mut world = super::stranded::listed_world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &md(&searcher()));
    let thread = world.opened("m1", "look it up", Some(WINDOW));
    chain.at(3, 0);
    let searched = searched_and_fetched();
    let list = tool_use("toolu_a", "network_accounts", json!({}));
    said_on_one_account(chain, json!([searched[1], list]), "tool_use", 10);
    chain.at(5, 0);
    let_call_run(chain, "toolu_a");
    chain.at(7, 0);
    assert_eq!(
        server_blocks(&sent_messages(chain), "server_tool_use", "id"),
        ["srvtoolu_1"],
        "the API runs the search once the call beside it is answered"
    );
    streamed_whole_after_a_switch(
        chain,
        8,
        json!([searched[2], { "type": "text", "text": "Found it." }]),
    );
    let kept = format!("{:?}", frames(chain, thread));
    assert!(kept.contains("Found it."), "the cut turn is kept: {kept}");

    world.mention("m2", "and then?");
    chain.at(9, 0);
    said_on_one_account(
        chain,
        json!([{ "type": "text", "text": "Then this." }]),
        "end_turn",
        30,
    );
    world.mention("m3", "and now?");
    let messages = sent_messages(chain);
    let uses = server_blocks(&messages, "server_tool_use", "id");
    let results = server_blocks(&messages, "web_search_tool_result", "tool_use_id");
    assert_eq!(uses, results, "{messages:?}");
    let sent = json!(messages).to_string();
    assert!(sent.contains("https://ducktape.example"), "{sent}");
}
