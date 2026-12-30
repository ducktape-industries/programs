//! A reader built before the wire grew: what it passes over in an answer, and what it refuses by
//! name in a request.
use model_wire::{
    Block, Class, Event, Failure, Reply, Request, Stop, SummaryEvent, UserBlock, on_a_line,
    result_of,
};
use serde_json::{Value, json};

fn read<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_str(&value.to_string()).unwrap()
}

fn refusal(value: Value) -> String {
    let read = serde_json::from_str::<Request>(&value.to_string());
    read.unwrap_err().to_string()
}

fn request(more: Value) -> Value {
    let mut request = json!({ "model": "claude-test", "max_tokens": 8, "messages": [] });
    let fields = request.as_object_mut().unwrap();
    fields.extend(more.as_object().unwrap().clone());
    request
}

#[test]
fn an_event_a_block_a_stop_and_a_class_added_later_are_read_past() {
    let event: Event = read(json!({ "chart": { "index": 0, "points": [1, 2] } }));
    assert_eq!(event, Event::Unknown);
    let event: SummaryEvent = read(json!({ "progress": { "share": 40 } }));
    assert_eq!(event, SummaryEvent::Unknown);
    let block: Block = read(json!({ "kind": "chart", "points": [1, 2] }));
    assert_eq!(block, Block::Unknown);
    let failure: Failure = read(json!({ "class": "asleep", "message": "later", "until": 9 }));
    assert_eq!(failure, Failure::new(Class::Unknown, "later"));
    let reply: Reply = read(json!({
        "model": "claude-test",
        "lane": { "provider": "anthropic", "model": "claude-test", "region": "eu" },
        "said": [{ "kind": "chart" }, { "kind": "text", "text": "hi", "tone": "warm" }],
        "stop": "handed_over",
        "usage": { "input": 1, "output": 2, "cache_read": 0, "cache_write": 0, "tools": 4 },
        "cost": 3,
    }));
    let text = Block::Text {
        text: "hi".into(),
        citations: Vec::new(),
    };
    assert_eq!(reply.said, [Block::Unknown, text]);
    assert_eq!(reply.stop, Stop::Unknown);
    assert_eq!(reply.usage.output, 2);
}

#[test]
fn a_whole_turn_says_that_its_agent_took_a_result_by_the_calls_id() {
    let had = Event::Had { call: "c1".into() };
    let said = json!({ "had": { "call": "c1" } });
    assert_eq!(serde_json::to_value(&had).unwrap(), said);
    assert_eq!(read::<Event>(said), had);
    assert!(!had.ends(), "the turn goes on");
}

#[test]
fn a_whole_turn_says_that_its_agent_was_told_a_call_goes_on() {
    let under_way = Event::UnderWay { call: "c1".into() };
    let said = json!({ "under_way": { "call": "c1" } });
    assert_eq!(serde_json::to_value(&under_way).unwrap(), said);
    assert_eq!(read::<Event>(said), under_way);
    assert!(!under_way.ends(), "the turn goes on");
}

#[test]
fn a_result_that_comes_apart_from_its_call_says_which_it_is_of() {
    let asked = on_a_line("{\"command\":\n\"make\"}");
    assert_eq!(
        result_of("c1", "bash", &asked, true),
        "Result of tool call c1 (bash) (failed), which asked {\"command\": \"make\"}:"
    );
    assert_eq!(
        result_of("c1", "bash", "", false),
        "Result of tool call c1 (bash):"
    );
    let long = on_a_line(&"é".repeat(400));
    assert_eq!(long, format!("{}…", "é".repeat(250)));
}

#[test]
fn a_request_asking_what_this_reader_cannot_do_is_refused_by_its_name() {
    let user = |block: Value| {
        let message = json!({ "role": "user", "blocks": [block] });
        request(json!({ "messages": [message] }))
    };
    let asked = [
        (request(json!({ "temperature": 1 })), "temperature"),
        (request(json!({ "server_tools": ["code_run"] })), "code_run"),
        (request(json!({ "thinking": "endless" })), "endless"),
        (
            request(json!({ "target": { "kind": "nearest" } })),
            "nearest",
        ),
        (user(json!({ "kind": "video", "data": "" })), "video"),
        (
            user(json!({ "kind": "text", "text": "hi", "spoken": true })),
            "spoken",
        ),
    ];
    for (value, named) in asked {
        let refusal = refusal(value);
        assert!(refusal.contains(&format!("`{named}`")), "{refusal}");
    }
    let known: Request = read(user(json!({ "kind": "text", "text": "hi" })));
    let model_wire::Message::User { blocks } = &known.messages[0] else {
        panic!("a user's message")
    };
    assert_eq!(blocks, &[UserBlock::Text { text: "hi".into() }]);
}
