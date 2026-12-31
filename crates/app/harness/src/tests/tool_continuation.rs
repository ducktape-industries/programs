use super::network::{pods_get, served};
use super::*;
use crate::config::{PromptConfig, ToolContinuation};

fn configure(chain: &MockChain, mode: ToolContinuation) {
    let prompt = PromptConfig {
        config: scout(),
        pin: pin_of(PROVIDER),
        tool_continuation: mode,
        also_posts_in: Vec::new(),
        keep_at_work: None,
        sizes: Default::default(),
    };
    commit(chain, ADA, CONFIG, &prompt.write());
}

fn assert_waiting(chain: &MockChain, thread: u64, open: u32) {
    assert_eq!(thread_row(chain, thread).open_calls, open);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(called(chain).is_empty());
}

fn sent(chain: &MockChain) -> String {
    let (request, _) = open_request(chain);
    provider_body(chain, &request)["messages"].to_string()
}

fn calls(chain: &MockChain, thread: u64) -> Vec<CallRow> {
    let Reply::Calls(page) = chain
        .query(
            PROGRAM,
            &Query::Calls {
                thread,
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    page.items
}

fn tool_results(chain: &MockChain, call: &str) -> Vec<Value> {
    let (request, _) = open_request(chain);
    let body = provider_body(chain, &request);
    body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|message| message["content"].as_array().cloned().unwrap_or_default())
        .filter(|block| block["type"] == "tool_result" && block["tool_use_id"] == call)
        .collect()
}

fn in_place(chain: &MockChain, call: &str) -> Value {
    let messages = sent(chain);
    let heading = format!("Result of tool call {call}");
    assert!(!messages.contains(&heading), "{messages}");
    let [block]: [Value; 1] = tool_results(chain, call).try_into().unwrap();
    block
}

fn texts(chain: &MockChain) -> Vec<String> {
    let (request, _) = open_request(chain);
    let body = provider_body(chain, &request);
    body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|message| message["content"].as_array().cloned().unwrap_or_default())
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn sync_waits_for_every_result_without_serializing_calls() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    configure(chain, ToolContinuation::Sync);
    let thread = world.opened("m1", "use both", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use("slow", "network_call", pods_get("/v1/pods")),
            tool_use("fast", "network_accounts", json!({}))
        ]),
        "tool_use",
    );
    assert_waiting(chain, thread, 2);
    assert!(assigned(chain, RELAY).is_empty());
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert_waiting(chain, thread, 2);
    chain.at(4, 0);
    let_call_run(chain, "slow");
    let_call_run(chain, "fast");
    let [request]: [RequestRow; 1] = assigned(chain, "pods").try_into().unwrap();
    assert_waiting(chain, thread, 1);
    assert!(!result_of(chain, thread, "fast").1);
    chain.at(5, 0);
    assert_waiting(chain, thread, 1);
    answer(
        chain,
        &request,
        Answer::Output(response(200, json!({"pods":["finished"]}))),
    );
    chain.at(7, 0);
    let messages = sent(chain);
    assert!(messages.contains("finished"), "{messages}");
    let (text, failed) = result_of(chain, thread, "slow");
    assert_eq!(
        in_place(chain, "slow"),
        json!({"type":"tool_result","tool_use_id":"slow","is_error":failed,"content":text})
    );
    assert_eq!(in_place(chain, "fast")["is_error"], json!(false));
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn sync_asks_at_once_for_a_message_that_gives_the_turn_and_still_waits_for_its_calls() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    configure(chain, ToolContinuation::Sync);
    let thread = world.opened("m1", "use both", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use("slow", "network_call", pods_get("/v1/pods")),
            tool_use("fast", "network_accounts", json!({}))
        ]),
        "tool_use",
    );
    assert_waiting(chain, thread, 2);
    world.mention("m2", "answer me first");
    chain.at(4, 0);
    let asked = sent(chain);
    assert!(asked.contains("answer me first"), "{asked}");
    assert_eq!(in_place(chain, "slow")["content"], json!(Body::RECEIPT));
    assert_eq!(in_place(chain, "fast")["content"], json!(Body::RECEIPT));
    assert_eq!(thread_row(chain, thread).open_calls, 1);
    model_says(
        chain,
        json!([{ "type": "text", "text": "On it." }]),
        "end_turn",
    );
    assert_waiting(chain, thread, 1);
    let_call_run(chain, "fast");
    let_call_run(chain, "slow");
    assert_waiting(chain, thread, 1);
    let [request]: [RequestRow; 1] = assigned(chain, "pods").try_into().unwrap();
    chain.at(5, 0);
    answer(
        chain,
        &request,
        Answer::Output(response(200, json!({"pods":["finished"]}))),
    );
    chain.at(7, 0);
    let messages = sent(chain);
    assert!(messages.contains("finished"), "{messages}");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn an_unrelated_default_agent_progresses_while_sync_waits() {
    let world = world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Sync);
    let thread = world.opened("m1", "list", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "pending",
            "thread_search",
            json!({ "pattern": "list" })
        )]),
        "tool_use",
    );
    assert_waiting(chain, thread, 1);
    let second = super::accounts::agent_on(&world, "Second", MODEL, PROVIDER);
    let second_thread = super::accounts::mention_of(&world, second, "s1", "keep working");
    chain.at(4, 0);
    let (request, _) = super::accounts::turn_open(chain, second_thread);
    let body = provider_body(chain, &request)["messages"].to_string();
    assert!(body.contains("keep working"));
    super::accounts::replied(
        chain,
        &request,
        vec![model_wire::Block::Text {
            text: "second finished".into(),
            citations: Vec::new(),
        }],
        model_wire::Usage::default(),
        Vec::new(),
    );
    assert_waiting(chain, thread, 1);
    chain.at(5, 0);
    assert_eq!(thread_row(chain, second_thread).asking, Asking::Idle);
    assert!(thread_row(chain, second_thread).last_stop.is_some());
    let_call_run(chain, "pending");
    chain.at(7, 0);
    assert_eq!(in_place(chain, "pending")["is_error"], json!(false));
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn sync_releases_after_refusals_and_terminal_call_failures() {
    let world = world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Sync);
    let thread = world.opened("m1", "use tools", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use("refused", "not_a_tool", json!({})),
            tool_use(
                "failed",
                "blob_put",
                json!({"kind":"part","source":"/missing.md"})
            )
        ]),
        "tool_use",
    );
    assert_waiting(chain, thread, 1);
    assert!(
        frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Refused { call, .. } if call == "refused"))
    );
    chain.at(6, 0);
    assert!(result_of(chain, thread, "failed").1);
    let [answered]: [Value; 1] = tool_results(chain, "failed").try_into().unwrap();
    assert_eq!(answered["is_error"], true, "{answered}");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn changing_continuation_refreshes_an_existing_kept_conversation() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "list", Some(WINDOW));
    configure(chain, ToolContinuation::Sync);
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use("refused", "not_a_tool", json!({})),
            tool_use("pending", "network_accounts", json!({}))
        ]),
        "tool_use",
    );
    assert_waiting(chain, thread, 1);
    configure(chain, ToolContinuation::Async);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let asked = sent(chain);
    assert!(asked.contains(Body::RECEIPT), "{asked}");
    assert_eq!(thread_row(chain, thread).open_calls, 1);
}

#[test]
fn recovery_runs_cut_off_calls_before_releasing_sync() {
    let world = super::stranded::listed_world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Sync);
    let thread = world.opened("m1", "list", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("pending", "thread_read", json!({"frame":99}))]),
        "tool_use",
    );
    assert_waiting(chain, thread, 1);
    super::stranded::updated(chain, 5);
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert_waiting(chain, thread, 1);
    chain.at(6, 0);
    chain.answer_reads().unwrap();
    let_call_run(chain, "pending");
    chain.at(8, 0);
    assert!(result_of(chain, thread, "pending").1);
    assert_eq!(in_place(chain, "pending")["is_error"], json!(true));
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_whole_stream_a_switch_cut_off_records_its_calls_and_waits_for_their_results() {
    let world = super::stranded::listed_world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Sync);
    let thread = world.opened("m1", "read", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let fixture = crate::wire::tests::TOOL_USE
        .replace("get_balance", "thread_search")
        .replace("asset", "pattern")
        .replace("USDC", "heron");
    for (seq, data) in (0u64..).zip(adapted::adapted(&crate::wire::tests::events(&fixture))) {
        by_node(
            chain,
            NodeSaid::Events(vec![model::Event {
                id: request.id,
                seq,
                data,
            }]),
        )
        .unwrap();
    }
    assert_eq!(calls(chain, thread)[0].state, CallState::Relaying);
    super::stranded::updated(chain, 3);
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let switched = 3;
    chain.at(switched + 2, 0);
    assert_waiting(chain, thread, 1);
    assert_eq!(calls(chain, thread).len(), 1);
}

#[test]
fn a_write_new_code_cut_off_is_answered_once_by_its_own_answer() {
    use crate::schema::tests::{listed, module, packed};
    let mut world = world();
    let chain = &mut world.chain;
    chain.seat::<programs::Programs>(programs::PROGRAM);
    let codes = |build: &[u8]| {
        vec![
            (PROGRAM, module(&[("ducktape.build", build)])),
            (egress::PROGRAM, packed::<Egress>()),
            ("valset", module(&[])),
        ]
    };
    listed(chain, &codes(b"first"));
    served(chain);
    configure(chain, ToolContinuation::Sync);
    let chain = &world.chain;
    let thread = world.opened("m1", "read pods", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("pending", "network_call", pods_get("/v1/pods"))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "pending");
    let [request]: [RequestRow; 1] = assigned(chain, "pods").try_into().unwrap();
    assert_waiting(chain, thread, 1);
    chain.at(5, 0);
    lands(chain, &codes(b"second"));
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    chain.at(6, 0);
    assert_waiting(chain, thread, 1);
    answer(
        chain,
        &request,
        Answer::Output(response(200, json!({"pods":[]}))),
    );
    chain.at(7, 0);
    chain.at(8, 0);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    let (text, failed) = result_of(chain, thread, "pending");
    assert!(!failed && text.contains("pods"), "{text}");
    let results = frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter(|body| matches!(body, Body::Arrived { call, .. } if call == "pending"))
        .count();
    assert_eq!(results, 1);
}

#[test]
fn a_post_and_a_topic_say_whether_the_turn_ends_with_them_and_an_op_may() {
    let mut says = Vec::new();
    let mut may = Vec::new();
    for entry in crate::tools::CATALOG {
        let schema = (entry.schema)();
        let required = schema["required"].as_array().cloned().unwrap_or_default();
        let is_required = required.contains(&json!("ends_turn"));
        let is_offered = schema["properties"].get("ends_turn").is_some();
        match (is_required, is_offered) {
            (true, _) => says.push(entry.name),
            (false, true) => may.push(entry.name),
            (false, false) => {}
        }
    }
    says.sort_unstable();
    assert_eq!(says, ["post", "thread_topic"]);
    assert_eq!(may, ["network_call"]);
}

pub(super) fn op_that_posts_in(room: &str, message_id: &str, ends_turn: Value) -> Value {
    let op = json!({ "post": {
        "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": room }, "anchor": [] },
        "message_id": message_id,
        "blocks": [{ "paragraph": [{ "text": "hello", "marks": [] }] }],
        "in_timeline": false,
    } });
    json!({ "program": ::conversations::PROGRAM, "op": op, "ends_turn": ends_turn })
}

fn times_asked_after(world: &World, mode: ToolContinuation, calls: &[Value]) -> usize {
    let chain = &world.chain;
    configure(chain, mode);
    let thread = world.opened("m1", "tell them", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, json!(calls), "tool_use");
    chain.at(4, 0);
    for call in calls {
        let_call_run(chain, call["id"].as_str().unwrap());
    }
    chain.at(6, 0);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    called(chain).len()
}

#[test]
fn an_op_the_turn_ends_with_asks_the_model_only_where_there_is_something_to_read() {
    for mode in [ToolContinuation::Async, ToolContinuation::Sync] {
        let ends = || json!(true);
        let cases = [
            ("only applied", op_that_posts_in("general", "o1", ends()), 0),
            (
                "said it goes on",
                op_that_posts_in("general", "o1", json!(false)),
                1,
            ),
            (
                "said neither",
                op_that_posts_in("general", "o1", Value::Null),
                1,
            ),
            ("was refused", op_that_posts_in("nowhere", "o1", ends()), 1),
        ];
        for (which, input, asked) in cases {
            let world = super::schedule::schemed();
            let calls = [tool_use("o", "network_call", input)];
            assert_eq!(
                times_asked_after(&world, mode, &calls),
                asked,
                "one that {which}"
            );
        }
    }
}

#[test]
fn an_op_the_turn_ends_with_that_answers_something_asks_the_model_with_it() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Sync);
    world.opened("m1", "make a folder", Some(WINDOW));
    chain.at(3, 0);
    let mut commit = super::network::notes(chain);
    commit["ends_turn"] = json!(true);
    model_says(
        chain,
        json!([tool_use("o", "network_call", commit)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "o");
    chain.at(6, 0);
    let answer = in_place(chain, "o")["content"].to_string();
    assert!(answer.contains("returned"), "{answer}");
}

#[test]
fn what_an_op_the_turn_ended_with_answered_is_read_with_what_is_heard_next() {
    let world = super::schedule::schemed();
    let input = op_that_posts_in("general", "o1", json!(true));
    let calls = [tool_use("o", "network_call", input)];
    assert_eq!(times_asked_after(&world, ToolContinuation::Sync, &calls), 0);
    world.mention("m2", "and now?");
    world.chain.at(8, 0);
    let answer = in_place(&world.chain, "o");
    assert_eq!(answer["content"], json!("{\"ok\":true}"));
}

#[test]
fn a_message_unanswered_as_the_turn_says_it_ends_is_asked_for_once_more() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "what is it called?", Some(WINDOW));
    chain.at(3, 0);
    let topic = json!({ "topic": "naming", "ends_turn": true });
    model_says(
        chain,
        json!([tool_use("t", "thread_topic", topic)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "t");
    chain.at(6, 0);
    let asks_for_it = |body: &Body| {
        let unanswered =
            |notice: &HarnessNotice| matches!(notice, HarnessNotice::Unanswered { .. });
        matches!(body, Body::Harness { notice } if unanswered(notice))
    };
    assert!(frames(chain, thread).iter().any(asks_for_it));
    assert_eq!(called(chain).len(), 1);
}

#[test]
fn the_last_call_to_say_whether_the_turn_ends_decides() {
    let topic = |ends_turn: bool| {
        let input = json!({ "topic": "naming", "ends_turn": ends_turn });
        tool_use("t", "thread_topic", input)
    };
    let post = |ends_turn: bool| {
        let input = json!({ "at": room_at("general"), "text": "named", "ends_turn": ends_turn });
        tool_use("p", "post", input)
    };
    let op = || {
        tool_use(
            "o",
            "network_call",
            op_that_posts_in("general", "o1", json!(true)),
        )
    };
    for mode in [ToolContinuation::Async, ToolContinuation::Sync] {
        let cases = [
            (vec![topic(true)], 0),
            (vec![topic(false)], 1),
            (vec![topic(false), post(true)], 0),
            (vec![topic(true), post(false)], 1),
            (vec![op(), topic(true)], 0),
            (vec![op(), post(false)], 1),
        ];
        for (calls, asked) in cases {
            let world = super::schedule::schemed();
            assert_eq!(times_asked_after(&world, mode, &calls), asked, "{calls:?}");
        }
    }
}

#[test]
fn a_post_that_does_not_say_that_the_turn_ends_asks_the_model_again() {
    for mode in [ToolContinuation::Async, ToolContinuation::Sync] {
        for (ends_turn, goes_on) in [
            (json!(true), false),
            (json!(false), true),
            (Value::Null, true),
        ] {
            let world = world();
            let chain = &world.chain;
            configure(chain, mode);
            let thread = world.opened("m1", "find it", Some(WINDOW));
            chain.at(3, 0);
            let input =
                json!({ "at": room_at("general"), "text": "on it", "ends_turn": ends_turn });
            let post = json!({ "type": "tool_use", "id": "p", "name": "post", "input": input });
            model_says(chain, json!([post]), "tool_use");
            chain.at(4, 0);
            let_call_run(chain, "p");
            chain.at(6, 0);
            match goes_on {
                true => {
                    let answer = in_place(chain, "p");
                    assert_eq!(answer["content"], json!(crate::tools::POSTED_AND_GOES_ON));
                }
                false => assert_waiting(chain, thread, 0),
            }
        }
    }
}

#[test]
fn a_turn_of_nil_tools_alone_asks_the_model_again_with_their_answers() {
    for mode in [ToolContinuation::Async, ToolContinuation::Sync] {
        let world = world();
        let chain = &world.chain;
        configure(chain, mode);
        let thread = world.opened("m1", "name it", Some(WINDOW));
        chain.at(3, 0);
        model_says(
            chain,
            json!([tool_use("t", "thread_topic", json!({"topic":"naming"}))]),
            "tool_use",
        );
        chain.at(4, 0);
        let_call_run(chain, "t");
        chain.at(6, 0);
        let nil = in_place(chain, "t");
        assert_eq!(nil["content"], json!(crate::tools::NIL_ANSWER));
        assert_eq!(nil["is_error"], json!(false));
        assert_eq!(thread_row(chain, thread).open_calls, 0);
    }
}

#[test]
fn a_turn_that_posts_asks_nothing_until_the_next_input() {
    for mode in [ToolContinuation::Async, ToolContinuation::Sync] {
        let world = world();
        let chain = &world.chain;
        configure(chain, mode);
        let thread = world.opened("m1", "name it", Some(WINDOW));
        chain.at(3, 0);
        model_says(
            chain,
            json!([
                tool_use("t", "thread_topic", json!({"topic":"naming"})),
                tool_use("p", "post", json!({"at":room_at("general"),"text":"named"}))
            ]),
            "tool_use",
        );
        assert_waiting(chain, thread, 2);
        chain.at(4, 0);
        assert_waiting(chain, thread, 0);
        let_call_run(chain, "t");
        let_call_run(chain, "p");
        chain.at(6, 0);
        let arrived = frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Arrived { .. }));
        assert!(!arrived);
        assert!(held(chain, thread).is_empty());
        assert_waiting(chain, thread, 0);
        world.mention("m2", "and now?");
        chain.at(8, 0);
        assert_eq!(
            in_place(chain, "t")["content"],
            json!(crate::tools::NIL_ANSWER)
        );
        assert_eq!(in_place(chain, "p")["content"], json!(crate::tools::POSTED));
    }
}

#[test]
fn a_message_heard_during_a_nil_turn_still_asks_the_model() {
    let world = world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Async);
    world.opened("m1", "name it", Some(WINDOW));
    chain.at(3, 0);
    world.mention("m2", "also this");
    model_says(
        chain,
        json!([tool_use("t", "thread_topic", json!({"topic":"naming"}))]),
        "tool_use",
    );
    chain.at(6, 0);
    let heard = texts(chain).iter().any(|text| text.contains("also this"));
    assert!(heard, "{}", sent(chain));
    assert_eq!(
        in_place(chain, "t")["content"],
        json!(crate::tools::NIL_ANSWER)
    );
}

#[test]
fn a_nil_tool_beside_a_result_tool_asks_the_model_when_the_result_arrives() {
    let world = world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Async);
    let thread = world.opened("m1", "list and name", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use("n", "thread_topic", json!({"topic":"listing"})),
            tool_use("a", "network_accounts", json!({}))
        ]),
        "tool_use",
    );
    assert_waiting(chain, thread, 2);
    chain.at(4, 0);
    let_call_run(chain, "a");
    chain.at(7, 0);
    assert_eq!(in_place(chain, "a")["is_error"], json!(false));
    assert_eq!(
        in_place(chain, "n")["content"],
        json!(crate::tools::NIL_ANSWER)
    );
}

#[test]
fn a_refused_nil_tool_arrives_as_an_input() {
    let world = world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Sync);
    let thread = world.opened("m1", "tidy up", Some(WINDOW));
    chain.at(3, 0);
    let asked = json!({"at":room_at("nowhere"),"text":"tidied","ends_turn":true});
    model_says(
        chain,
        json!([tool_use("p", "post", asked.clone())]),
        "tool_use",
    );
    chain.at(6, 0);
    let failed = frames(chain, thread)
        .iter()
        .any(|body| matches!(body, Body::Arrived { call, failed: true, .. } if call == "p"));
    assert!(failed);
    let (text, failed) = result_of(chain, thread, "p");
    assert!(failed, "{text}");
    let told = Body::arrived("p", "post", &asked.to_string(), &text, true);
    assert!(texts(chain).contains(&told), "{told}");
    let [nil]: [Value; 1] = tool_results(chain, "p").try_into().unwrap();
    assert_eq!(nil["content"], json!(crate::tools::POSTED));
}

#[test]
fn the_model_is_told_to_end_its_turn_beside_a_call_still_running() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "list both", Some(WINDOW));
    chain.at(3, 0);
    let ends = "end the turn with no call";
    let (request, _) = open_request(chain);
    let system = provider_body(chain, &request)["system"].to_string();
    assert!(system.contains(ends), "{system}");
}

#[test]
fn a_detached_call_holds_no_sync_turn_and_asks_nothing_until_its_result() {
    let world = world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Sync);
    let thread = world.opened("m1", "list", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("d", "network_accounts", json!({"detach":true}))]),
        "tool_use",
    );
    assert_waiting(chain, thread, 1);
    let input: Value = serde_json::from_str(&calls(chain, thread)[0].input).unwrap();
    assert_eq!(input, json!({}));
    let_call_run(chain, "d");
    chain.at(7, 0);
    let (text, failed) = result_of(chain, thread, "d");
    assert!(!failed, "{text}");
    assert_eq!(in_place(chain, "d")["is_error"], json!(false));
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_lost_result_leaves_its_receipt_and_nothing_more() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "list", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("l", "network_call", pods_get("/v1/pods"))]),
        "tool_use",
    );
    chain.at(4, 0);
    assert_waiting(chain, thread, 1);
    chain.at(5, 0);
    world.mention("m2", "anything?");
    let [receipt]: [Value; 1] = tool_results(chain, "l").try_into().unwrap();
    assert_eq!(receipt["content"], json!(Body::RECEIPT));
    assert!(!sent(chain).contains("Result of tool call l (network_call)"));
}

fn answered_by_a_tool_result(chain: &MockChain, call: &str) -> bool {
    tool_results(chain, call).len() == 1
}

fn result_arrives_with_its_receipt(chain: &MockChain, calls: Value) {
    served(chain);
    configure(chain, ToolContinuation::Sync);
    chain.at(3, 0);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "slow");
    let [request]: [RequestRow; 1] = assigned(chain, "pods").try_into().unwrap();
    chain.at(5, 0);
    answer(
        chain,
        &request,
        Answer::Output(response(200, json!({"pods":["finished"]}))),
    );
    chain.at(6, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Finished." }]),
        "end_turn",
    );
}

#[test]
fn a_result_settled_with_its_receipt_still_answers_its_call_in_every_later_request() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    world.opened("m1", "list", Some(WINDOW));
    result_arrives_with_its_receipt(
        chain,
        json!([tool_use("slow", "network_call", pods_get("/v1/pods"))]),
    );
    world.mention("m2", "and now?");
    chain.at(8, 0);
    assert!(answered_by_a_tool_result(chain, "slow"), "{}", sent(chain));
}

#[test]
fn a_result_settled_after_another_calls_answer_still_answers_its_call_in_every_later_request() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    world.opened("m1", "list and name", Some(WINDOW));
    result_arrives_with_its_receipt(
        chain,
        json!([
            tool_use("slow", "network_call", pods_get("/v1/pods")),
            tool_use("named", "thread_topic", json!({"topic":"pods"}))
        ]),
    );
    world.mention("m2", "and now?");
    chain.at(8, 0);
    let messages = sent(chain);
    assert!(answered_by_a_tool_result(chain, "slow"), "{messages}");
    assert!(answered_by_a_tool_result(chain, "named"), "{messages}");
}

#[test]
fn an_async_call_asks_the_model_nothing_until_its_result_arrives() {
    let world = world();
    let chain = &world.chain;
    configure(chain, ToolContinuation::Async);
    let thread = world.opened("m1", "list", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("a", "network_accounts", json!({}))]),
        "tool_use",
    );
    assert_waiting(chain, thread, 1);
    let_call_run(chain, "a");
    chain.at(7, 0);
    assert_eq!(in_place(chain, "a")["is_error"], json!(false));
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn late_answers_of_one_turn_each_say_what_they_were_asked() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "look", Some(WINDOW));
    chain.at(3, 0);
    let long = "é".repeat(400);
    let calls = json!([
        tool_use("l1", "network_accounts", json!({ "name": "Ada" })),
        tool_use("l2", "network_accounts", json!({ "name": long })),
    ]);
    model_says(chain, calls, "tool_use");
    world.mention("m2", "and also");
    chain.at(4, 0);
    let_call_run(chain, "l2");
    let_call_run(chain, "l1");
    let going_on = json!([{ "type": "text", "text": "Continuing." }]);
    model_says(chain, going_on, "end_turn");
    let texts = texts(chain);
    let heading = |call: &str| {
        let starts = format!("Result of tool call {call} (network_accounts)");
        let told = texts.iter().find(|text| text.starts_with(&starts));
        let told = told.unwrap_or_else(|| panic!("no result of {call}: {texts:?}"));
        told.lines().next().unwrap().to_owned()
    };
    let short = heading("l1");
    assert!(
        short.ends_with(r#", which asked {"name":"Ada"}:"#),
        "{short}"
    );
    let cut = heading("l2");
    assert!(
        cut.contains(r#", which asked {"name":"éé"#) && cut.ends_with("é…:"),
        "a long question is cut between two letters: {cut}"
    );
}
