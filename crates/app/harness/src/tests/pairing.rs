use super::network::{pods_get, served};
use super::*;
use crate::pairing::KEPT_NO_RESULT;
use crate::state::{FRAMES, PAIRED_WITH_SETTLED_RECEIPTS};

fn receipts(chain: &MockChain, thread: u64) -> Vec<u64> {
    let asked = Query::Frames {
        thread,
        page: PageRequest::default(),
    };
    let Reply::Frames(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!()
    };
    page.items
        .into_iter()
        .filter(|frame| matches!(frame.body, Body::Receipt { .. }))
        .map(|frame| frame.seq)
        .collect()
}

fn as_code_before_receipts_left_it(chain: &MockChain, thread: u64) {
    let receipts = receipts(chain, thread);
    assert_eq!(receipts.len(), 2, "both calls were acknowledged");
    let host = chain.host(PROGRAM);
    let mut host = host.borrow_mut();
    for seq in receipts {
        host.state.remove(&FRAMES.key(&(thread, seq)));
    }
    host.state
        .remove(&PAIRED_WITH_SETTLED_RECEIPTS.key(&thread));
}

fn two_calls(chain: &MockChain) {
    served(chain);
    chain.at(3, 0);
    let calls = json!([
        tool_use("toolu_a", "files_list", json!({ "path": "/shared" })),
        tool_use("toolu_b", "network_call", pods_get("/v1/pods")),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
}

fn blocks(message: &Value) -> Vec<Value> {
    message["content"].as_array().cloned().unwrap_or_default()
}

fn after_the_calls(messages: &[Value]) -> Vec<Value> {
    let turn = messages
        .iter()
        .position(|message| {
            blocks(message)
                .iter()
                .any(|block| block["type"] == "tool_use")
        })
        .expect("the turn with the calls is sent");
    assert_eq!(messages[turn + 1]["role"], "user");
    blocks(&messages[turn + 1])
}

fn result_of_call<'a>(answers: &'a [Value], index: usize, call: &str) -> &'a Value {
    let block = &answers[index];
    assert_eq!(block["type"], "tool_result", "{answers:?}");
    assert_eq!(block["tool_use_id"], call, "{answers:?}");
    block
}

#[test]
fn calls_a_turn_kept_no_receipt_for_are_answered_by_what_arrived_or_a_note_in_the_next_request() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "look twice", Some(WINDOW));
    two_calls(chain);
    let (receipt_ask, _) = open_request(chain);
    let refused = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "refused" } });
    answer(
        chain,
        receipt_ask.id,
        Answer::Output(response(400, refused)),
    );
    as_code_before_receipts_left_it(chain, thread);
    chain.at(5, 0);
    let_call_run(chain, "toolu_a");
    chain.at(7, 0);
    let messages = sent_messages(chain);
    let answers = after_the_calls(&messages);
    let arrived = result_of_call(&answers, 0, "toolu_a");
    assert_ne!(arrived["is_error"], true);
    assert!(
        arrived["content"].to_string().contains("entries"),
        "{arrived}"
    );
    let none = result_of_call(&answers, 1, "toolu_b");
    assert_eq!(none["is_error"], true);
    assert!(
        none["content"].to_string().contains(KEPT_NO_RESULT),
        "{none}"
    );
}

#[test]
fn a_read_a_turn_kept_no_receipt_for_answers_its_call_as_a_tool_result_carrying_its_blob() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "look and grep", Some(WINDOW));
    served(chain);
    chain.at(3, 0);
    let calls = json!([
        tool_use(
            "toolu_a",
            "files_grep",
            json!({ "pattern": "needle", "prefix": "/shared/" })
        ),
        tool_use("toolu_b", "network_call", pods_get("/v1/pods")),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let (receipt_ask, _) = open_request(chain);
    let refused = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "refused" } });
    answer(
        chain,
        receipt_ask.id,
        Answer::Output(response(400, refused)),
    );
    as_code_before_receipts_left_it(chain, thread);
    chain.at(5, 0);
    let_call_run(chain, "toolu_a");
    chain.at(7, 0);
    let blob = frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .find_map(|body| match body {
            Body::Read { call, blob, .. } if call == "toolu_a" => Some(blob),
            _ => None,
        })
        .expect("the grep's result is a read");
    let (asked, _) = open_request(chain);
    assert!(
        asked.request.parts().contains(&blob),
        "the read's blob is its own request part"
    );
    let messages = sent_messages(chain);
    let answers = after_the_calls(&messages);
    let read = result_of_call(&answers, 0, "toolu_a");
    assert_ne!(read["is_error"], true);
    assert!(read["content"].to_string().contains("read at h"), "{read}");
    let none = result_of_call(&answers, 1, "toolu_b");
    assert_eq!(none["is_error"], true);
}

#[test]
fn calls_a_turn_kept_no_receipt_for_are_answered_before_the_turn_after_it() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "look twice", Some(WINDOW));
    two_calls(chain);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Waiting on both." }]),
        "end_turn",
    );
    as_code_before_receipts_left_it(chain, thread);
    chain.at(5, 0);
    let_call_run(chain, "toolu_a");
    chain.at(7, 0);
    let messages = sent_messages(chain);
    let answers = after_the_calls(&messages);
    assert_eq!(answers.len(), 2, "{answers:?}");
    for (index, call) in ["toolu_a", "toolu_b"].into_iter().enumerate() {
        let none = result_of_call(&answers, index, call);
        assert_eq!(none["is_error"], true);
        assert!(
            none["content"].to_string().contains(KEPT_NO_RESULT),
            "{none}"
        );
    }
    let roles: Vec<&Value> = messages.iter().map(|message| &message["role"]).collect();
    let alternate = roles.windows(2).all(|pair| pair[0] != pair[1]);
    assert!(alternate, "{roles:?}");
}

#[test]
fn a_conversation_sealed_before_pairing_whose_frames_lack_receipts_is_sealed_again_paired() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "look twice", Some(WINDOW));
    two_calls(chain);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Waiting on both." }]),
        "end_turn",
    );
    chain.at(5, 0);
    let_call_run(chain, "toolu_a");
    chain.at(7, 0);
    let first = after_the_calls(&sent_messages(chain));
    let acknowledged = result_of_call(&first, 0, "toolu_a");
    assert!(
        acknowledged["content"]
            .to_string()
            .contains("Accepted as call"),
        "{acknowledged}"
    );
    model_says(
        chain,
        json!([{ "type": "text", "text": "One is in." }]),
        "end_turn",
    );
    assert!(
        thread_row(chain, thread).sealed > 0,
        "the receipts are sealed"
    );
    as_code_before_receipts_left_it(chain, thread);
    chain.at(8, 0);
    let [pods]: [RequestRow; 1] = assigned(chain, "pods").try_into().unwrap();
    answer(
        chain,
        pods.id,
        Answer::Output(response(200, json!({ "pods": [] }))),
    );
    chain.at(10, 0);
    let answers = after_the_calls(&sent_messages(chain));
    for (index, call) in ["toolu_a", "toolu_b"].into_iter().enumerate() {
        let none = result_of_call(&answers, index, call);
        assert!(
            none["content"].to_string().contains(KEPT_NO_RESULT),
            "{none}"
        );
    }
}
