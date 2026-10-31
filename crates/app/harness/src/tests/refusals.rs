//! A turn the model refuses is told in the room the conversation lives in and asked once more, and
//! a second refusal in a row gives its input up to the manager.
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
    answer(chain, request.id, Answer::Output(response(200, body)));
}

fn says_what_the_provider_said(detail: &str) {
    assert!(detail.contains("stop reason refusal"), "{detail}");
    assert!(detail.contains("\"category\":\"cyber\""), "{detail}");
    assert!(detail.contains(EXPLANATION), "{detail}");
    assert!(detail.contains("it said: Here is how to brea"), "{detail}");
}

fn room_notice(
    chain: &MockChain,
    thread: u64,
    height: u64,
    status: chat::message::Status,
) -> String {
    let message_id = format!("harness-refused-{thread}-{height}");
    let asked = chat::Query::MessageById { message_id };
    let chat::Reply::Message(Some(line)) = chain.query(chat::PROGRAM, &asked).unwrap() else {
        panic!("the room has the refusal notice")
    };
    let notice = line.notice().expect("the refusal line is a notice");
    assert_eq!(notice.kind, "turn");
    assert_eq!(notice.group, format!("refused {thread}"));
    assert_eq!(notice.status, status);
    notice.detail.clone()
}

fn manager_notice(world: &World) -> String {
    let chain = &world.chain;
    let asked = abi::role::identity::Query::OfProgram(PROGRAM.into());
    let abi::role::identity::Reply::Account(Some(account)) =
        chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    let roots = chat::Query::Roots {
        channel_id: chat::dm_channel_id(account, world.ada),
        viewer: vec![],
        page: PageRequest::default(),
    };
    let chat::Reply::Roots(page) = chain.query(chat::PROGRAM, &roots).unwrap() else {
        panic!()
    };
    page.items[0].notice().unwrap().detail.clone()
}

fn turns(chain: &MockChain, thread: u64) -> usize {
    let turn = |body: &Body| matches!(body, Body::Turn { .. });
    frames(chain, thread)
        .iter()
        .filter(|body| turn(body))
        .count()
}

#[test]
fn a_refused_turn_is_told_in_its_room_and_asked_again_without_what_it_said() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    refused(chain);
    let detail = room_notice(chain, thread, 3, chat::message::Status::Note);
    says_what_the_provider_said(&detail);
    let told = notices(chain, thread);
    assert!(told.contains(&detail), "{told:?}");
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
    assert!(assigned(chain, SERVICE).is_empty());
}

#[test]
fn a_second_refusal_gives_the_input_up_to_its_manager_and_the_room_hears_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    refused(chain);
    chain.at(4, 0);
    refused(chain);
    let detail = room_notice(chain, thread, 4, chat::message::Status::Failed);
    says_what_the_provider_said(&detail);
    assert!(
        detail.contains("again after harness asked it once more"),
        "{detail}"
    );
    chain.at(6, 0);
    assert!(assigned(chain, SERVICE).is_empty(), "no third ask");
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
    let report = manager_notice(&world);
    assert!(report.contains(&format!("thread {thread}")), "{report}");
    assert!(report.contains(EXPLANATION), "{report}");
    world.post(ADA, "general", "m2", &format!("<@{}> next", world.agent));
    chain.at(7, 0);
    let sent = serde_json::to_string(&sent_messages(chain)).unwrap();
    assert!(sent.contains("next"), "{sent}");
}
