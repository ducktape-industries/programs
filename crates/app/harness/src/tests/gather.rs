use super::network::{pods_get, served};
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
    model_says(
        chain,
        json!([{"type":"text","text":"Waiting."}]),
        "end_turn",
    );
    let requests = assigned(chain, "pods");
    assert_eq!(requests.len(), 2);
    chain.at(8, 0);
    answer(
        chain,
        requests[1].id,
        Answer::Output(response(200, json!({"value":"second"}))),
    );
    assert!(assigned(chain, SERVICE).is_empty());
    assert!(
        !frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Arrived { .. }))
    );
    chain.at(10, 0);
    answer(
        chain,
        requests[0].id,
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
    assert_eq!(assigned(chain, SERVICE).len(), 1);
}

#[test]
fn empty_and_refused_batches_each_complete_once() {
    for calls in [json!([]), json!([{"tool":"missing_tool", "input":{}}])] {
        let count = calls.as_array().unwrap().len();
        let world = super::schedule::schemed();
        let chain = &world.chain;
        served(chain);
        let thread = world.opened("m1", "gather", Some(WINDOW));
        chain.at(3, 0);
        model_says(chain, json!([gather(calls)]), "tool_use");
        chain.at(4, 0);
        let_call_run(chain, "g");
        model_says(
            chain,
            json!([{"type":"text","text":"Waiting."}]),
            "end_turn",
        );
        let result = results(chain, thread);
        assert_eq!(result["results"].as_array().unwrap().len(), count);
        if count > 0 {
            assert_eq!(result["results"][0]["failed"], true);
        }
        assert_eq!(thread_row(chain, thread).open_calls, 0);
        assert!(assigned(chain, "pods").is_empty());
    }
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
    model_says(
        chain,
        json!([{"type":"text","text":"Waiting."}]),
        "end_turn",
    );
    let requests = assigned(chain, "pods");
    chain.at(8, 0);
    answer(
        chain,
        requests[0].id,
        Answer::Failed("service failed".into()),
    );
    assert!(assigned(chain, SERVICE).is_empty());
    chain.at(9, 0);
    answer(
        chain,
        requests[1].id,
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
fn nested_waits_end_the_turn_but_refusals_and_external_messages_resume_it() {
    for nested in [false, true] {
        for valid in [false, true] {
            let world = super::schedule::schemed();
            let chain = &world.chain;
            let thread = world.opened("m1", "gather a wait", Some(WINDOW));
            let wait =
                json!({"tool":"wait_for","input":{"event":{"height":if valid {50} else {2}}}});
            let calls = if nested {
                json!([{"tool":"gather","input":{"calls":[wait]}}])
            } else {
                json!([wait])
            };
            chain.at(3, 0);
            model_says(chain, json!([gather(calls)]), "tool_use");
            assert!(
                assigned(chain, SERVICE).is_empty(),
                "the accepted wait intent ends the reply"
            );
            chain.at(4, 0);
            let_call_run(chain, "g");
            chain.at(5, 0);
            let_call_run(chain, "g-gather-0");
            if nested {
                chain.at(6, 0);
                let_call_run(chain, "g-gather-0-gather-0");
            }
            assert_eq!(thread_row(chain, thread).open_calls, 0);
            assert_eq!(results(chain, thread)["ends_turn"], valid);
            assert_eq!(assigned(chain, SERVICE).len(), usize::from(!valid));
            if valid {
                chain.at(8, 0);
                world.mention("m2", "a new message");
                assert_eq!(
                    assigned(chain, SERVICE).len(),
                    1,
                    "external input still wakes a waiting turn"
                );
                let (request, _) = open_request(chain);
                let sent = serde_json::to_string(&provider_body(chain, &request)).unwrap();
                assert!(!sent.contains("Result of tool call g (gather)"));
                assert!(sent.contains("ends_turn"));
            }
        }
    }
}

#[test]
fn direct_and_nested_posts_use_normal_unique_call_identities() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "post both", Some(WINDOW));
    let direct =
        json!({"tool":"chat_post","input":{"ends":true,"channel":"general","text":"direct child"}});
    let nested =
        json!({"tool":"chat_post","input":{"ends":true,"channel":"general","text":"nested child"}});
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
    let asked = chat::Query::Roots {
        channel_id: "general".into(),
        viewer: Vec::new(),
        page: PageRequest::every(),
    };
    let chat::Reply::Roots(page) = chain.query(chat::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(
        page.items
            .iter()
            .filter(|row| row.author.account() == Some(world.agent))
            .count(),
        2
    );
    let Reply::PostFacts(facts) = chain
        .query(
            PROGRAM,
            &Query::PostFacts {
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
        assert_eq!(fact.conversation, thread);
        assert_eq!(fact.turn.unwrap().model, "claude-test");
    }
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}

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
    model_says(
        chain,
        json!([{"type":"text","text":"Waiting."}]),
        "end_turn",
    );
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
    let request = assigned(chain, "pods")[0].id;
    chain.at(8, 0);
    answer(
        chain,
        request,
        Answer::Output(response(200, json!({"value":"written"}))),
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
            .contains("written")
    );
    assert_eq!(all["results"][2]["failed"], true);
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
    model_says(
        chain,
        json!([{"type":"text","text":"Waiting."}]),
        "end_turn",
    );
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
fn a_blob_backed_nested_wait_stops_the_turn_but_keeps_all_results_for_fresh_input() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    super::read_tools::stacked(chain, 3);
    let thread = world.opened("m1", "gather a read and wait", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([gather(json!([
            {"tool":"files_grep","input":{"prefix":"/shared/stack/","pattern":"needle"}},
            {"tool":"gather","input":{"calls":[{"tool":"wait_for","input":{"event":{"height":50}}}]}}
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
    let (projection, _) = chain
        .reads()
        .into_iter()
        .find(|(_, row)| reads_call(row, "g"))
        .unwrap();
    chain.at(8, 0);
    chain.answer_read(projection).unwrap();
    chain.ready_read(projection).unwrap();
    assert_eq!(results(chain, thread)["ends_turn"], true);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    assert!(assigned(chain, SERVICE).is_empty());
    assert!(matches!(
        super::wakes::wakes_of(chain, thread).as_slice(),
        [Wake::Wait { .. }]
    ));
    let blob = frames(chain, thread)
        .into_iter()
        .find_map(|body| match body {
            Body::Read { call, blob, .. } if call == "g" => Some(blob),
            _ => None,
        })
        .unwrap();
    chain.at(9, 0);
    world.mention("m2", "fresh input");
    let (request, _) = open_request(chain);
    assert!(request.request.parts().iter().any(|part| part == &blob));
    let text = read_text(chain, &blob);
    assert!(text.contains("needle.txt"));
    assert!(text.contains("wait_for"));
}
