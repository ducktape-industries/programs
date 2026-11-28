use super::network::{pods_get, served};
use super::*;

const PODS: &str = "pods";

fn pods_request(chain: &MockChain) -> RequestRow {
    let [row]: [RequestRow; 1] = assigned(chain, PODS).try_into().unwrap();
    row
}

fn last_message(chain: &MockChain) -> Value {
    let [asked]: [Called; 1] = called(chain).try_into().expect("the model is asked");
    let sent = provider_body(chain, &asked);
    sent["messages"].as_array().unwrap().last().unwrap().clone()
}

fn tool_results(message: &Value) -> Vec<(String, String)> {
    let blocks = message["content"].as_array().unwrap();
    blocks
        .iter()
        .filter(|block| block["type"] == "tool_result")
        .map(|block| {
            let call = block["tool_use_id"].as_str().unwrap().to_owned();
            (call, block["content"].to_string())
        })
        .collect()
}

#[test]
fn all_calls_are_receipted_before_any_runs_and_only_their_results_ask_the_model() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "list the pods and the files", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use("n1", "network_call", pods_get("/v1/pods")),
        tool_use("l1", "files_list", json!({ "path": "/shared" })),
    ]);
    model_says(chain, calls, "tool_use");
    assert!(
        called(chain).is_empty(),
        "the receipts ask the model nothing"
    );
    assert_eq!(open_calls(chain, thread), 2);
    chain.at(4, 0);
    let_call_run(chain, "n1");
    let_call_run(chain, "l1");
    let request = pods_request(chain);

    chain.at(5, 0);
    let results = tool_results(&last_message(chain));
    let of = |call: &str| {
        let found = results.iter().find(|(id, _)| id == call);
        found.expect("the call is answered").1.clone()
    };
    assert_eq!(of("n1"), json!(Body::RECEIPT).to_string());
    let listed = of("l1");
    assert!(
        !listed.contains(Body::RECEIPT),
        "the fast call's result answers it in place: {listed}"
    );
    model_says(
        chain,
        json!([{ "type": "text", "text": "Waiting on the pods." }]),
        "end_turn",
    );
    assert!(called(chain).is_empty(), "the open call alone asks nothing");
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);

    chain.at(6, 0);
    let out = json!({ "pods": ["duckpond-7"] });
    answer(chain, &request, Answer::Output(response(200, out)));
    let last = last_message(chain);
    assert_eq!(last["role"], "user");
    assert!(tool_results(&last).is_empty(), "{last}");
    let text = last["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("Result of tool call n1"), "{text}");
    assert!(text.contains("duckpond-7"), "{text}");
}

fn open_calls(chain: &MockChain, thread: u64) -> u32 {
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("harness answers wakes")
    };
    wakes
        .into_iter()
        .find_map(|wake| match wake {
            Wake::Calls { open } => Some(open),
            _ => None,
        })
        .unwrap_or(0)
}

#[test]
fn another_reply_can_start_calls_while_an_earlier_result_is_still_pending() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "keep working while pods answers", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("n1", "network_call", pods_get("/v1/pods"))]),
        "tool_use",
    );
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    assert_eq!(open_calls(chain, thread), 1);

    chain.at(4, 0);
    let_call_run(chain, "n1");
    let request = pods_request(chain);
    world.mention("m2", "list the files too");
    let asked = tool_results(&last_message(chain));
    assert_eq!(
        asked,
        [("n1".to_owned(), json!(Body::RECEIPT).to_string())],
        "the post asks beside the open call's receipt"
    );
    chain.at(5, 0);
    model_says(
        chain,
        json!([tool_use("l2", "files_list", json!({"path":"/shared"}))]),
        "tool_use",
    );
    assert!(called(chain).is_empty(), "the second receipt asks nothing");
    assert_eq!(open_calls(chain, thread), 2);

    chain.at(6, 0);
    let_call_run(chain, "l2");
    assert_eq!(open_calls(chain, thread), 1);
    let last = last_message(chain).to_string();
    assert!(!last.contains("Result of tool call"), "{last}");
    assert!(
        !last.contains(Body::RECEIPT),
        "l2 is answered in place: {last}"
    );
    chain.at(7, 0);
    model_says(
        chain,
        json!([{ "type":"text", "text":"I can use the files while pods is running." }]),
        "end_turn",
    );
    assert!(called(chain).is_empty());
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert_eq!(open_calls(chain, thread), 1);

    chain.at(8, 0);
    answer(
        chain,
        &request,
        Answer::Output(response(200, json!({"pods":["duckpond-7"]}))),
    );
    assert_eq!(called(chain).len(), 1, "an idle result resumes immediately");
    chain.at(9, 0);
    assert!(
        last_message(chain)
            .to_string()
            .contains("Result of tool call n1")
    );
    assert_eq!(open_calls(chain, thread), 0);
    for call in ["n1", "l2"] {
        let count = frames(chain, thread)
            .into_iter()
            .chain(held(chain, thread))
            .filter(|body| {
                matches!(body, Body::Arrived { call: done, .. } | Body::Result { call: done, .. } if done == call)
            })
            .count();
        assert_eq!(count, 1, "{call} arrives once");
    }
}

#[test]
fn a_wait_for_answers_its_turn_like_any_call_and_wakes_it_later() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake at block ten", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("w1", "wait_for", json!({"event":{"height":10}}))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "w1");
    let (text, failed) = result_of(chain, thread, "w1");
    assert!(!failed, "{text}");
    assert_eq!(open_calls(chain, thread), 0);
    assert_eq!(called(chain).len(), 1, "its answer goes back to the model");
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Waiting." }]),
        "end_turn",
    );
    assert!(called(chain).is_empty(), "its result's ask alone");
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);

    chain.at(11, 0);
    assert_eq!(called(chain).len(), 1, "the wait wakes it at its block");
}

#[test]
fn ordinary_results_resume_immediately_and_hold_only_behind_a_model_reply() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "list pods twice", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use("p1", "network_call", pods_get("/a")),
            tool_use("p2", "network_call", pods_get("/b"))
        ]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "p1");
    let_call_run(chain, "p2");
    assert!(called(chain).is_empty(), "the receipts ask nothing");
    let requests = assigned(chain, PODS);
    chain.at(5, 0);
    answer(
        chain,
        &requests[0],
        Answer::Output(response(200, json!({"first":true}))),
    );
    assert!(last_message(chain).to_string().contains("first"));
    answer(
        chain,
        &requests[1],
        Answer::Output(response(200, json!({"second":true}))),
    );
    assert_eq!(
        called(chain).len(),
        1,
        "the second result waits only for the active reply"
    );
    chain.at(6, 0);
    model_says(
        chain,
        json!([{"type":"text","text":"First arrived."}]),
        "end_turn",
    );
    assert!(last_message(chain).to_string().contains("second"));
    chain.at(7, 0);
    model_says(
        chain,
        json!([{"type":"text","text":"Both arrived."}]),
        "end_turn",
    );
    assert!(called(chain).is_empty());
    assert_eq!(open_calls(chain, thread), 0);
}
