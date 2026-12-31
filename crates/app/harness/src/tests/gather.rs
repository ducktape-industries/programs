use super::network::{pods_get, served};
use super::service_tools::{asked, event};
use super::*;

fn gather(calls: Value) -> Value {
    tool_use("g", "gather", json!({"calls": calls}))
}

fn results(chain: &MockChain, thread: u64) -> Value {
    let arrivals: Vec<_> = frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Arrived { call, text, .. } => Some((call, text)),
            Body::Read { call, blob, .. } => Some((call, read_text(chain, &blob))),
            _ => None,
        })
        .collect();
    assert_eq!(arrivals.len(), 1, "only the gather enters model input");
    assert_eq!(arrivals[0].0, "g");
    serde_json::from_str(&arrivals[0].1).unwrap()
}

#[test]
fn gather_returns_cross_block_results_together_in_input_order() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "gather both", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([gather(json!([
            {"tool":"network_call", "input":pods_get("/a")},
            {"tool":"network_call", "input":pods_get("/b")}
        ]))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-0");
    let_call_run(chain, "g-gather-1");
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    let requests = assigned(chain, "pods");
    assert_eq!(requests.len(), 2);
    chain.at(8, 0);
    answer(
        chain,
        &requests[1],
        Answer::Output(response(200, json!({"value":"second"}))),
    );
    assert!(called(chain).is_empty());
    assert!(
        !frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Arrived { .. }))
    );
    chain.at(10, 0);
    answer(
        chain,
        &requests[0],
        Answer::Output(response(200, json!({"value":"first"}))),
    );
    let result = results(chain, thread);
    assert!(
        result["results"][0]["text"]
            .as_str()
            .unwrap()
            .contains("first")
    );
    assert!(
        result["results"][1]["text"]
            .as_str()
            .unwrap()
            .contains("second")
    );
    assert_eq!(result["results"][0]["failed"], false);
    let Reply::Usage(report) = chain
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
    let tools: Vec<_> = report
        .records
        .items
        .iter()
        .filter(|record| matches!(record.kind, UsageKind::Tool { .. }))
        .collect();
    assert_eq!(tools.len(), 3);
    for child in tools
        .iter()
        .filter(|record| record.execution.as_deref() != Some("g"))
    {
        assert!(matches!(
            child.kind,
            UsageKind::Tool {
                failed: Some(false),
                ..
            }
        ));
        assert_eq!(child.frame, None);
        assert_eq!(child.started, Some(0));
        assert_eq!(child.finished, Some(0));
    }
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    assert_eq!(called(chain).len(), 1);
}

const KEPT: store::Map<(u64, String), u64> = store::Map::new("gathered/");
const CUT: store::Map<(u64, String), u64> = store::Map::new("gather/");

fn gather_kept_before_the_cut(chain: &MockChain, thread: u64, voided: bool) {
    chain.at(3, 0);
    model_says(
        chain,
        json!([gather(json!([
            {"tool":"network_call", "input":pods_get("/a")},
            {"tool":"network_call", "input":pods_get("/b")}
        ]))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-0");
    let_call_run(chain, "g-gather-1");
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    let requests = assigned(chain, "pods");
    assert_eq!(requests.len(), 2);
    chain.at(8, 0);
    answer(
        chain,
        &requests[1],
        Answer::Output(response(200, json!({"value":"second"}))),
    );
    let key = (thread, "g".to_owned());
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let mut before = ctx.get(KEPT.key(&key)).unwrap();
    before.push(1);
    KEPT.remove(&ctx, &key);
    ctx.set(CUT.key(&key), before);
    if voided {
        let mut row = crate::state::CALLS.get(&ctx, &key).unwrap().unwrap();
        row.state = CallState::Voided { height: 8 };
        crate::state::CALLS.put(&ctx, &key, &row);
    }
    chain.at(10, 0);
    answer(
        chain,
        &requests[0],
        Answer::Output(response(200, json!({"value":"first"}))),
    );
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert!(ctx.get(CUT.key(&key)).is_none());
}

#[test]
fn a_gather_kept_before_its_row_changed_shape_ends_failed_once_its_next_child_ends() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "gather both", Some(WINDOW));
    gather_kept_before_the_cut(chain, thread, false);
    let result = results(chain, thread);
    let first = result["results"][0]["text"].as_str().unwrap();
    let second = result["results"][1]["text"].as_str().unwrap();
    assert!(first.contains("first"), "{first}");
    assert_eq!(result["results"][0]["failed"], false);
    assert!(second.contains("a harness update"), "{second}");
    assert_eq!(result["results"][1]["failed"], true);
    assert_eq!(result["results"][1]["tool"], "network_call");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_gather_kept_before_the_cut_whose_reply_was_taken_back_is_released_unsaid() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "gather both", Some(WINDOW));
    gather_kept_before_the_cut(chain, thread, true);
    assert!(
        !frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Arrived { call, .. } if call == "g"))
    );
    let key = (thread, "g".to_owned());
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let row = crate::state::CALLS.get(&ctx, &key).unwrap().unwrap();
    assert_eq!(row.state, CallState::Voided { height: 8 });
    assert!(ctx.get(KEPT.key(&key)).is_none());
}

#[test]
fn a_refused_batch_completes_once() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "gather", Some(WINDOW));
    chain.at(3, 0);
    let missing = json!([{"tool":"missing_tool", "input":{}}]);
    model_says(chain, json!([gather(missing)]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "g");
    let result = results(chain, thread);
    assert_eq!(result["results"].as_array().unwrap().len(), 1);
    assert_eq!(result["results"][0]["failed"], true);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    assert!(assigned(chain, "pods").is_empty());
}

#[test]
fn a_tool_written_in_its_models_namespace_runs_and_answers_as_the_tool_it_is() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "gather", Some(WINDOW));
    chain.at(3, 0);
    let topic = json!({ "topic": "reading the pods" });
    model_says(
        chain,
        json!([gather(json!([
            {"tool":"functions.thread_topic", "input":topic},
            {"tool":"functions.gather", "input":{"calls":[
                {"tool":"functions.thread_topic", "input":topic}
            ]}},
            {"tool":"functions.missing_tool", "input":{}}
        ]))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-0");
    let_call_run(chain, "g-gather-1");
    chain.at(6, 0);
    let_call_run(chain, "g-gather-1-gather-0");
    let result = results(chain, thread);
    let each = result["results"].as_array().unwrap().iter();
    let each: Vec<Value> = each
        .map(|one| json!([one["tool"], one["failed"]]))
        .collect();
    let expected = [
        json!(["thread_topic", false]),
        json!(["gather", false]),
        json!(["missing_tool", true]),
    ];
    assert_eq!(each, expected, "{result}");
    let refused = result["results"][2]["text"].as_str().unwrap();
    assert!(
        refused.starts_with("there is no tool named missing_tool:"),
        "{refused}"
    );
}

#[test]
fn a_gather_of_no_calls_is_refused_with_how_an_agent_waits() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "gather", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, json!([gather(json!([]))]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "g");
    let refused = frames(chain, thread)
        .into_iter()
        .find_map(|body| match body {
            Body::Arrived { call, text, .. } if call == "g" => Some(text),
            _ => None,
        })
        .expect("the gather is answered");
    assert!(
        refused.contains("to wait for it end the turn with no call"),
        "{refused}"
    );
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn child_refusal_and_execution_failure_do_not_skip_other_outcomes() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "gather", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([gather(json!([
            {"tool":"missing_tool", "input":{}},
            {"tool":"network_call", "input":pods_get("/a")},
            {"tool":"network_call", "input":pods_get("/b")}
        ]))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-1");
    let_call_run(chain, "g-gather-2");
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    let requests = assigned(chain, "pods");
    chain.at(8, 0);
    answer(chain, &requests[0], Answer::Failed("service failed".into()));
    assert!(called(chain).is_empty());
    chain.at(9, 0);
    answer(
        chain,
        &requests[1],
        Answer::Output(response(200, json!({"ok":true}))),
    );
    let result = results(chain, thread);
    assert_eq!(result["results"].as_array().unwrap().len(), 3);
    for (index, failed) in [true, true, false].into_iter().enumerate() {
        assert_eq!(result["results"][index]["failed"], failed);
    }
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_gather_of_calls_the_turn_ends_with_rests_and_one_that_says_neither_asks() {
    let topic = |ends_turn: Value| {
        let input = json!({ "topic": "both told", "ends_turn": ends_turn });
        json!({ "tool": "thread_topic", "input": input })
    };
    let says = |ends_turn: Value| {
        let input = super::tool_continuation::op_that_posts_in("general", "o1", ends_turn);
        json!({ "tool": "network_call", "input": input })
    };
    let ends = || json!(true);
    let cases = [
        ([says(ends()), topic(ends())], 0),
        ([says(ends()), topic(Value::Null)], 1),
        ([says(Value::Null), topic(ends())], 1),
    ];
    for (calls, asked) in cases {
        let world = super::schedule::schemed();
        let chain = &world.chain;
        let thread = world.opened("m1", "tell them both", Some(WINDOW));
        chain.at(3, 0);
        model_says(chain, json!([gather(json!(calls))]), "tool_use");
        chain.at(4, 0);
        let_call_run(chain, "g");
        chain.at(5, 0);
        let_call_run(chain, "g-gather-0");
        let_call_run(chain, "g-gather-1");
        chain.at(7, 0);
        assert_eq!(thread_row(chain, thread).open_calls, 0);
        assert_eq!(called(chain).len(), asked, "{calls:?}");
        let results = results(chain, thread);
        assert_eq!(results["results"][0]["failed"], false, "{results}");
        assert_eq!(results["results"][1]["failed"], false, "{results}");
    }
}

#[test]
fn direct_and_nested_posts_use_normal_unique_call_identities() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "post both", Some(WINDOW));
    let direct = json!({"tool":"post","input":{"at":room_at("general"),"text":"direct child"}});
    let nested = json!({"tool":"post","input":{"at":room_at("general"),"text":"nested child"}});
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use("g-gather-0", "missing_tool", json!({})),
            gather(json!([direct,{"tool":"gather","input":{"calls":[nested]}}]))
        ]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-0-1");
    let_call_run(chain, "g-gather-1");
    chain.at(6, 0);
    let_call_run(chain, "g-gather-1-gather-0");
    chain.at(7, 0);
    model_says(
        chain,
        json!([{"type":"text","text":"Waiting."}]),
        "end_turn",
    );
    let result = results(chain, thread);
    assert_eq!(result["results"][0]["failed"], false);
    assert_eq!(result["results"][1]["failed"], false);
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
    assert_eq!(
        page.items
            .iter()
            .filter(|row| row.author.account() == Some(world.agent))
            .count(),
        2
    );
    let Reply::PostDetails(facts) = chain
        .query(
            PROGRAM,
            &Query::PostDetails {
                messages: vec![
                    format!("harness-{thread}-g-gather-0-1"),
                    format!("harness-{thread}-g-gather-1-gather-0"),
                ],
                page: PageRequest::every(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(facts.items.len(), 2);
    for fact in facts.items {
        assert_eq!(fact.facts.conversation, thread);
        assert_eq!(fact.facts.turn.unwrap().model, "claude-test");
    }
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

const WRITTEN: &str = "duck://t-00000000/files/written";

#[test]
fn read_and_write_outcomes_are_one_blob_backed_aggregate_not_child_inputs() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    super::read_tools::stacked(chain, 3);
    served(chain);
    let thread = world.opened("m1", "gather a read and write", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([gather(json!([
            {"tool":"files_grep","input":{"prefix":"/shared/stack/","pattern":"needle"}},
            {"tool":"network_call","input":pods_get("/write")},
            {"tool":"missing_tool","input":{}}
        ]))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-1");
    chain.at(6, 0);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    let (read, _) = chain
        .reads()
        .into_iter()
        .find(|(_, row)| reads_call(row, "g-gather-0"))
        .unwrap();
    chain.at(7, 0);
    chain.answer_read(read).unwrap();
    chain.ready_read(read).unwrap();
    let arrivals = || {
        frames(chain, thread)
            .into_iter()
            .filter(|body| matches!(body, Body::Arrived { .. } | Body::Read { .. }))
            .count()
    };
    assert_eq!(arrivals(), 0);
    let request = assigned(chain, "pods").remove(0);
    chain.at(8, 0);
    answer(
        chain,
        &request,
        Answer::Output(response(200, json!({"value":WRITTEN}))),
    );
    assert_eq!(arrivals(), 0, "aggregation itself runs off block");
    let (projection, _) = chain
        .reads()
        .into_iter()
        .find(|(_, row)| reads_call(row, "g"))
        .unwrap();
    chain.at(9, 0);
    chain.answer_read(projection).unwrap();
    chain.ready_read(projection).unwrap();
    let all = results(chain, thread);
    assert_eq!(all["results"].as_array().unwrap().len(), 3);
    assert!(
        all["results"][0]["text"]
            .as_str()
            .unwrap()
            .contains("/shared/stack/needle.txt")
    );
    assert!(
        all["results"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("read at h7:")
    );
    assert!(
        all["results"][1]["text"]
            .as_str()
            .unwrap()
            .contains(WRITTEN)
    );
    assert_eq!(all["results"][2]["failed"], true);
    let told = super::gists::told(chain, thread, 1).concat();
    let back = crate::GistTold::CameBack {
        call: "g".into(),
        links: vec![WRITTEN.into()],
        ended_badly: Default::default(),
    };
    let refused = crate::GistTold::Refused {
        call: "g".into(),
        parts: vec![2],
    };
    let ends = told.split_last_chunk::<2>().map(|(_, ends)| ends);
    assert_eq!(ends, Some(&[back, refused]), "as its frame tells them");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    assert!(
        frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Read { call, .. } if call == "g"))
    );
}

#[test]
fn a_failed_aggregate_read_keeps_each_completed_outcome_and_its_read_reference() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    super::read_tools::stacked(chain, 3);
    let thread = world.opened("m1", "gather a read", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([gather(json!([
            {"tool":"files_grep","input":{"prefix":"/shared/stack/","pattern":"needle"}},
            {"tool":"missing_tool","input":{}}
        ]))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    let (read, _) = chain
        .reads()
        .into_iter()
        .find(|(_, row)| reads_call(row, "g-gather-0"))
        .unwrap();
    chain.at(6, 0);
    chain.answer_read(read).unwrap();
    let blob = chain
        .reads()
        .into_iter()
        .find(|(id, _)| *id == read)
        .unwrap()
        .1
        .answered
        .unwrap()
        .entry
        .id;
    chain.serve_reads(false);
    chain.ready_read(read).unwrap();
    let all = results(chain, thread);
    assert!(all["error"].is_string());
    assert_eq!(all["results"].as_array().unwrap().len(), 2);
    assert_eq!(all["results"][0]["failed"], false);
    assert_eq!(all["results"][1]["failed"], true);
    assert_eq!(
        all["results"][0]["blob"]["sha256"],
        ::program::abi::hex(blob.digest())
    );
    assert!(read_text(chain, &blob).contains("needle.txt"));
    assert_eq!(all["results"][0]["read_at"], 6);
    assert!(
        frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Arrived { call, failed: true, .. } if call == "g"))
    );
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

#[test]
fn a_refused_stream_in_a_gather_counts_once_and_a_services_payload_is_not_an_exit() {
    let world = super::service_tools::local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "run both", Some(WINDOW));
    chain.at(3, 0);
    let second = json!({"tool":"bash","input":{"command":"second"}});
    let calls = json!([
        {"tool":"bash","input":{"command":"first"}},
        {"tool":"gather","input":{"calls":[second]}}
    ]);
    model_says(chain, json!([gather(calls)]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-0");
    let_call_run(chain, "g-gather-1");
    chain.at(6, 0);
    let_call_run(chain, "g-gather-1-gather-0");
    chain.at(7, 0);
    let mut streams = asked(chain);
    streams.sort_by_key(|row| row.id);
    let payload = json!({"id":7,"node":"builder","exit_code":1,"signal":9});
    let refused = json!({"status":500,"error":"service unavailable"});
    event(
        chain,
        &streams[1],
        0,
        &format!("event: refused\ndata: {refused}"),
    );
    event(
        chain,
        &streams[0],
        0,
        &format!("event: ended\ndata: {payload}"),
    );
    chain.at(8, 0);
    super::stood::one_failure(chain, thread, "g", 1, "service unavailable");
}

#[test]
fn a_read_beside_a_command_answers_in_one_blob_once_the_command_ended() {
    let world = super::service_tools::local(super::schedule::schemed());
    let chain = &world.chain;
    super::read_tools::stacked(chain, 3);
    let thread = world.opened("m1", "gather a read and a build", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([gather(json!([
            {"tool":"files_grep","input":{"prefix":"/shared/stack/","pattern":"needle"}},
            {"tool":"gather","input":{"calls":[{"tool":"bash","input":{"command":"cargo test"}}]}}
        ]))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-1");
    chain.at(6, 0);
    let_call_run(chain, "g-gather-1-gather-0");
    let (read, _) = chain
        .reads()
        .into_iter()
        .find(|(_, row)| reads_call(row, "g-gather-0"))
        .unwrap();
    chain.at(7, 0);
    chain.answer_read(read).unwrap();
    chain.ready_read(read).unwrap();
    chain.at(8, 0);
    let projection = || {
        let mut reads = chain.reads().into_iter();
        reads.find(|(_, row)| reads_call(row, "g"))
    };
    assert!(projection().is_none(), "the command still runs");
    let [stream]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    let ended = "event: ended\ndata: {\"exit_code\": 0, \"stdout\": \"all green\"}";
    event(chain, &stream, 0, ended);
    let (projection, _) = projection().expect("its end was the last to come");
    chain.at(9, 0);
    chain.answer_read(projection).unwrap();
    chain.ready_read(projection).unwrap();
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    assert_eq!(
        called(chain).len(),
        1,
        "the gather's answer goes back to the model"
    );
    let blob = frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .find_map(|body| match body {
            Body::Read { call, blob, .. } if call == "g" => Some(blob),
            _ => None,
        })
        .expect("the gather's answer is kept as a blob");
    chain.at(10, 0);
    let (request, _) = open_request(chain);
    assert!(request.parts().iter().any(|part| part == &blob));
    let text = read_text(chain, &blob);
    assert!(text.contains("needle.txt"));
    assert!(text.contains("all green"), "{text}");
}
