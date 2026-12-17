//! A turn the model refuses is asked once more, told to its conversation alone, and a second
//! refusal in a row gives its input up as a final error, which the room it lives in hears.
use super::*;

const EXPLANATION: &str = "This request was declined because it could enable cyber harm.";

fn refused(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let body = json!({
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "model": "claude-test",
        "content": [{ "type": "text", "text": "Here is how to brea" }],
        "stop_reason": "refusal",
        "stop_details": { "type": "refusal", "category": "cyber", "explanation": EXPLANATION },
        "usage": { "input_tokens": 10, "output_tokens": 5 },
    });
    answer(chain, &request, Answer::Output(response(200, body)));
}

fn says_what_the_provider_said(detail: &str) {
    assert!(detail.contains("stop reason refusal"), "{detail}");
    assert!(detail.contains("\"category\":\"cyber\""), "{detail}");
    assert!(detail.contains(EXPLANATION), "{detail}");
    assert!(detail.contains("it said: Here is how to brea"), "{detail}");
}

fn room_notice(chain: &MockChain, thread: u64, height: u64) -> Option<::conversations::Notice> {
    let message_id = format!("harness-refused-{thread}-{height}");
    let asked = ::conversations::Query::MessageById { message_id };
    let ::conversations::Reply::Message(line) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("MessageById answers a message")
    };
    line.and_then(|line| line.notice().cloned())
}

fn final_error(world: &World, thread: u64) -> String {
    let asked = Query::FinalErrors {
        agent: world.agent,
        page: PageRequest::default(),
    };
    let Reply::FinalErrors(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].thread, thread);
    page.items[0].text.clone()
}

fn turns(chain: &MockChain, thread: u64) -> usize {
    let turn = |body: &Body| matches!(body, Body::Turn { .. });
    frames(chain, thread)
        .iter()
        .filter(|body| turn(body))
        .count()
}

#[test]
fn a_refused_turn_is_asked_again_without_what_it_said_and_told_to_its_conversation_alone() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    refused(chain);
    assert_eq!(
        room_notice(chain, thread, 3),
        None,
        "the turn goes on by itself, so its room is told nothing"
    );
    let told = notices(chain, thread);
    let asked_again = told
        .iter()
        .find(|text| text.ends_with("harness asks it once more"))
        .expect("the conversation is told");
    says_what_the_provider_said(asked_again);
    assert_eq!(turns(chain, thread), 0, "the refused turn is not kept");
    chain.at(4, 0);
    let sent = serde_json::to_string(&sent_messages(chain)).unwrap();
    assert!(sent.contains("hello"), "{sent}");
    assert!(!sent.contains("how to brea"), "{sent}");
    let answered = json!([{ "type": "text", "text": "hello back" }]);
    model_says(chain, answered, "end_turn");
    chain.at(5, 0);
    assert_eq!(turns(chain, thread), 1);
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
    assert!(called(chain).is_empty());
}

#[test]
fn a_second_refusal_gives_the_input_up_as_a_final_error_and_the_room_hears_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    refused(chain);
    chain.at(4, 0);
    refused(chain);
    assert_eq!(
        room_notice(chain, thread, 3),
        None,
        "the first was asked again"
    );
    let notice = room_notice(chain, thread, 4).expect("the room hears it");
    assert_eq!(notice.kind, "turn");
    assert_eq!(notice.group, format!("refused {thread}"));
    assert_eq!(notice.status, ::conversations::message::Status::Failed);
    assert!(notice.concerns.is_empty(), "no person is told");
    let detail = notice.detail;
    says_what_the_provider_said(&detail);
    assert!(
        detail.contains("again after harness asked it once more"),
        "{detail}"
    );
    chain.at(6, 0);
    assert!(called(chain).is_empty(), "no third ask");
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
    let error = final_error(&world, thread);
    assert!(error.contains(EXPLANATION), "{error}");
    world.post(ADA, "general", "m2", &format!("<@{}> next", world.agent));
    chain.at(7, 0);
    let sent = serde_json::to_string(&sent_messages(chain)).unwrap();
    assert!(sent.contains("next"), "{sent}");
}
