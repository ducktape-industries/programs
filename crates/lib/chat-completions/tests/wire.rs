//! A server of chat completions with a way of its own for each thing one may have: words, reasoning, a call
//! of a tool in pieces, usage after the reason it stopped, a refusal and a stream cut short; what a
//! conversation is asked as; and what the server says of its model.
use chat_completions::wire::{self, Wrong};
use chat_completions::{Server, wire::Fold};
use harness_contract::{Flow, Partial, Wire};
use model_adapter_trait::events::Fold as _;
use model_adapter_trait::summary::{Metered, Summing};
use model_adapter_trait::{Account, Answer, Ask, Call, Method, Path, Said, Told};
use model_wire::{
    Block, Class, Event, Lane, Message, PDF, Request, Shown, Stop, SummaryEvent, Thinking, Tool,
    Usage, UserBlock,
};
use serde_json::{Value, json};

const MODEL: &str = "cadence-9b";

enum Desk {}

impl Server for Desk {
    const PROVIDER: &'static str = "desk";
    const NAME: &'static str = "Desk";
    const REASONING: &'static str = "thought";

    fn window(row: &Value, _: &[Value]) -> Option<u64> {
        row["holds"].as_u64()
    }

    fn class(wrong: &Wrong) -> Option<Class> {
        wrong.says(&["too long"]).then_some(Class::Overflow)
    }
}

fn chunk(delta: Value, finish: Option<&str>) -> Value {
    json!({
        "id": "chatcmpl-1",
        "object": "chat.completion.chunk",
        "model": MODEL,
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    })
}

fn used(prompt: u64, cached: u64, output: u64) -> Value {
    json!({
        "id": "chatcmpl-1",
        "model": MODEL,
        "choices": [],
        "usage": {
            "prompt_tokens": prompt,
            "completion_tokens": output,
            "prompt_tokens_details": { "cached_tokens": cached },
        },
    })
}

fn heard(chunks: &[Value], done: bool) -> Vec<Event> {
    let mut fold = Fold::<Desk>::begun(MODEL);
    let lines = chunks.iter().map(Value::to_string);
    let mut events: Vec<Event> = lines.flat_map(|line| fold.event(&line)).collect();
    match done {
        true => events.extend(fold.event("[DONE]")),
        false => events.push(fold.cut()),
    }
    events
}

/// The calls harness runs of an answer, as it takes its events: each as its block ends.
fn runs(events: &[Event]) -> Vec<(String, String)> {
    let mut partial = Partial::new(Wire::Harness);
    let mut ran = Vec::new();
    for event in events {
        assert_eq!(partial.flow, Flow::Open, "ahead of {event:?}: {events:?}");
        harness_contract::fold(&mut partial, event.clone(), |_, input| input);
        let ended = matches!(event, Event::End { .. });
        if let Some(harness_contract::Said::ToolUse { id, input, .. }) = partial.said.last()
            && ended
        {
            ran.push((id.clone(), input.clone()));
        }
    }
    let over = matches!(partial.flow, Flow::Ended | Flow::Failed { .. });
    assert!(over, "{:?}: {events:?}", partial.flow);
    ran
}

fn piece(index: u64, id: Option<&str>, arguments: &str) -> Value {
    let name = id.map(|_| "files_read");
    json!({ "index": index, "id": id, "function": { "name": name, "arguments": arguments } })
}

fn call(ask: Ask, request: &Request) -> Call {
    match chat_completions::write::<Desk>(ask, request.clone()) {
        Ok(Said::Call(call)) => call,
        Ok(Said::Known(_)) => panic!("nothing is known of it unasked"),
        Err(failure) => panic!("it can be asked: {}", failure.message),
    }
}

fn read(ask: Ask, status: u16, body: &str) -> Told {
    let account = Account {
        base: "http://127.0.0.1:8080".into(),
        signed_in: false,
    };
    chat_completions::read::<Desk>(Answer {
        ask,
        account,
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
        now: 0,
    })
}

fn failure(told: Told) -> model_wire::Failure {
    let Told::Failed(failure) = told else {
        panic!("a failure: {told:?}");
    };
    serde_json::from_slice(&failure).unwrap()
}

fn says(text: &str) -> Message {
    let text = text.to_owned();
    Message::User {
        blocks: vec![UserBlock::Text { text }],
    }
}

fn tool(name: &str) -> Tool {
    Tool {
        name: name.into(),
        description: format!("The tool {name}."),
        schema: json!({ "type": "object" }),
    }
}

#[test]
fn reasoning_words_and_a_call_in_pieces_fold_into_one_reply() {
    let named = json!({ "tool_calls": [{ "index": 0, "id": "call-a", "type": "function", "function": { "name": "files_read", "arguments": "{\"path\"" } }] });
    let more = json!({ "tool_calls": [{ "index": 0, "function": { "arguments": ":\"/a\"}" } }] });
    let events = heard(
        &[
            chunk(json!({ "role": "assistant", "content": null }), None),
            chunk(json!({ "thought": "Look " }), None),
            chunk(json!({ "thought": "first." }), None),
            chunk(json!({ "content": "Reading." }), None),
            chunk(named, None),
            chunk(more, None),
            chunk(json!({}), Some("tool_calls")),
            used(100, 60, 20),
        ],
        true,
    );
    let Some(Event::Reply(reply)) = events.last() else {
        panic!("it ends in a reply: {events:?}");
    };
    let said = vec![
        Block::Reasoning {
            text: "Look first.".into(),
            sealed: None,
        },
        Block::Text {
            text: "Reading.".into(),
            citations: Vec::new(),
        },
        Block::ToolUse {
            id: "call-a".into(),
            name: "files_read".into(),
            input: r#"{"path":"/a"}"#.into(),
        },
    ];
    assert_eq!(reply.said, said);
    assert_eq!(reply.stop, Stop::ToolUse);
    assert_eq!(reply.lane, Lane::of("desk", MODEL));
    let usage = Usage {
        input: 40,
        output: 20,
        cache_read: 60,
        cache_write: 0,
    };
    assert_eq!((reply.usage, reply.prompt), (usage, Some(100)));
    let ends = events.iter().filter_map(|event| match event {
        Event::End { index } => Some(*index),
        _ => None,
    });
    assert_eq!(ends.collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(runs(&events), [ran("call-a", r#"{"path":"/a"}"#)]);
}

fn ran(id: &str, input: &str) -> (String, String) {
    (id.to_owned(), input.to_owned())
}

#[test]
fn a_call_ends_as_the_next_block_opens_and_harness_runs_each_once() {
    let events = heard(
        &[
            chunk(
                json!({ "tool_calls": [piece(0, Some("call-a"), "{\"path\":")] }),
                None,
            ),
            chunk(
                json!({ "thought": "Then b.", "tool_calls": [piece(0, None, "\"/a\"}")] }),
                None,
            ),
            chunk(
                json!({ "tool_calls": [piece(1, Some("call-b"), "{}"), piece(2, Some("call-c"), "")] }),
                None,
            ),
            chunk(json!({ "content": "Reading all three." }), None),
            chunk(json!({}), Some("tool_calls")),
        ],
        true,
    );
    let calls = [
        ran("call-a", r#"{"path":"/a"}"#),
        ran("call-b", "{}"),
        ran("call-c", "{}"),
    ];
    assert_eq!(runs(&events), calls);
    let Some(Event::Reply(reply)) = events.last() else {
        panic!("it ends in a reply: {events:?}");
    };
    let kinds = reply.said.iter().map(|block| match block {
        Block::ToolUse { id, .. } => id.as_str(),
        Block::Reasoning { .. } => "thought",
        _ => "text",
    });
    let kinds: Vec<&str> = kinds.collect();
    assert_eq!(kinds, ["call-a", "thought", "call-b", "call-c", "text"]);
    assert_eq!(reply.stop, Stop::ToolUse);
}

#[test]
fn a_call_the_model_did_not_finish_never_runs_and_one_that_ended_before_it_stands() {
    let begun = [
        chunk(
            json!({ "tool_calls": [piece(0, Some("call-a"), "{}")] }),
            None,
        ),
        chunk(
            json!({ "tool_calls": [piece(1, Some("call-b"), "")] }),
            None,
        ),
    ];
    for reason in ["length", "content_filter", "abort", "error", "repetition"] {
        let finish = chunk(json!({}), Some(reason));
        let events = heard(&[begun.as_slice(), &[finish]].concat(), true);
        assert_eq!(runs(&events), [ran("call-a", "{}")], "{reason}");
        match events.last() {
            Some(Event::Reply(reply)) => assert_eq!(reply.said.len(), 1, "{reason}: {reply:?}"),
            Some(Event::Failed(failure)) => assert_eq!(failure.class, Class::Provider, "{reason}"),
            other => panic!("{reason}: {other:?}"),
        }
    }
    assert_eq!(runs(&heard(&begun, false)), [ran("call-a", "{}")]);
}

#[test]
fn more_of_a_call_that_has_ended_is_no_answer_to_read() {
    let events = heard(
        &[
            chunk(
                json!({ "tool_calls": [piece(0, Some("call-a"), "{")] }),
                None,
            ),
            chunk(json!({ "content": "Reading." }), None),
            chunk(json!({ "tool_calls": [piece(0, None, "}")] }), None),
        ],
        false,
    );
    let failed = events.iter().find(|event| event.ends());
    let Some(Event::Failed(failure)) = failed else {
        panic!("it says it failed: {events:?}");
    };
    assert_eq!(failure.class, Class::Wire);
}

#[test]
fn a_reply_ends_by_why_it_stopped_and_one_cut_before_that_is_dropped() {
    let words = || chunk(json!({ "content": "Half" }), None);
    for (reason, stop) in [
        ("stop", Stop::EndTurn),
        ("length", Stop::MaxTokens),
        ("content_filter", Stop::Refusal),
    ] {
        let events = heard(&[words(), chunk(json!({}), Some(reason))], true);
        let Some(Event::Reply(reply)) = events.last() else {
            panic!("{reason}: {events:?}");
        };
        assert_eq!(reply.stop, stop, "{reason}");
    }
    let cut = heard(&[words()], false);
    let Some(Event::Failed(failure)) = cut.last() else {
        panic!("a cut stream fails: {cut:?}");
    };
    assert_eq!(failure.class, Class::Dropped);
    let broke =
        json!({ "error": { "code": 500, "type": "server_error", "message": "out of memory" } });
    let broke = heard(&[words(), broke], false);
    let failed = broke.iter().find(|event| event.ends());
    let Some(Event::Failed(failure)) = failed else {
        panic!("it says it failed: {broke:?}");
    };
    assert_eq!(failure.class, Class::Provider);
}

fn conversation() -> Vec<Message> {
    let used = vec![
        Block::Reasoning {
            text: "Look first.".into(),
            sealed: None,
        },
        Block::Text {
            text: "Reading.".into(),
            citations: Vec::new(),
        },
        Block::ToolUse {
            id: "call-a".into(),
            name: "files_read".into(),
            input: String::new(),
        },
    ];
    let shown = vec![
        Shown::Text {
            text: "It holds a picture.".into(),
        },
        Shown::Image {
            media: "image/png".into(),
            data: "AAAA".into(),
        },
        Shown::Image {
            media: PDF.into(),
            data: "BBBB".into(),
        },
    ];
    let result = UserBlock::Result {
        call: "call-a".into(),
        failed: true,
        content: shown,
    };
    vec![
        says("Read it."),
        Message::Assistant {
            lane: Lane::of("desk", MODEL),
            blocks: used,
        },
        Message::User {
            blocks: vec![result],
        },
    ]
}

#[test]
fn a_conversation_goes_out_as_chat_messages() {
    let asked = Request {
        model: MODEL.into(),
        max_tokens: 512,
        thinking: Some(Thinking::High),
        system: vec!["You keep notes.".into(), "You are cadence.".into()],
        tools: vec![tool("files_read")],
        messages: conversation(),
        ..Request::default()
    };
    let body = wire::body::<Desk>(&asked);
    let picture =
        json!({ "type": "image_url", "image_url": { "url": "data:image/png;base64,AAAA" } });
    let function = json!({ "name": "files_read", "arguments": "{}" });
    let expected = json!({
        "model": MODEL,
        "max_tokens": 512,
        "reasoning_effort": "high",
        "stream": true,
        "stream_options": { "include_usage": true },
        "tools": [{
            "type": "function",
            "function": {
                "name": "files_read",
                "description": "The tool files_read.",
                "parameters": { "type": "object" },
            },
        }],
        "messages": [
            { "role": "system", "content": "You keep notes.\n\nYou are cadence." },
            { "role": "user", "content": "Read it." },
            {
                "role": "assistant",
                "content": "Reading.",
                "thought": "Look first.",
                "tool_calls": [{ "id": "call-a", "type": "function", "function": function }],
            },
            {
                "role": "tool",
                "tool_call_id": "call-a",
                "content": "Error: It holds a picture.\n[a PDF, which this model can't read]",
            },
            { "role": "user", "content": [picture] },
        ],
    });
    assert_eq!(body, expected);
}

#[test]
fn a_summary_is_told_to_the_model_so_that_somebody_always_asks() {
    let summary = Message::Assistant {
        lane: Lane::of("desk", MODEL),
        blocks: vec![Block::Summary {
            text: "They want the boat painted.".into(),
            sealed: None,
        }],
    };
    let sent = |after: &[Message]| {
        let messages = [std::slice::from_ref(&summary), after].concat();
        let asked = Request {
            model: MODEL.into(),
            messages,
            ..Request::default()
        };
        let messages = wire::body::<Desk>(&asked)["messages"].clone();
        let messages = messages.as_array().unwrap().iter();
        let messages = messages.map(|message| {
            let role = message["role"].as_str().unwrap().to_owned();
            (
                role,
                message["content"].as_str().unwrap_or_default().to_owned(),
            )
        });
        messages.collect::<Vec<(String, String)>>()
    };
    let told = |words: &str| ("user".to_owned(), words.to_owned());
    let alone = told("They want the boat painted.");
    assert_eq!(sent(&[]), std::slice::from_ref(&alone));
    assert_eq!(
        sent(&[says("In blue.")]),
        [told("They want the boat painted.\n\nIn blue.")]
    );
    let called = Message::Assistant {
        lane: Lane::of("desk", MODEL),
        blocks: vec![Block::ToolUse {
            id: "call-a".into(),
            name: "files_read".into(),
            input: String::new(),
        }],
    };
    let result = Message::User {
        blocks: vec![UserBlock::Result {
            call: "call-a".into(),
            failed: false,
            content: vec![Shown::Text {
                text: "Blue paint is out.".into(),
            }],
        }],
    };
    let roles = [
        alone,
        ("assistant".to_owned(), String::new()),
        ("tool".to_owned(), "Blue paint is out.".to_owned()),
    ];
    assert_eq!(sent(&[called, result]), roles);
}

#[test]
fn a_model_with_tools_is_never_kept_from_thinking() {
    let mut asked = Request {
        model: MODEL.into(),
        thinking: Some(Thinking::Off),
        messages: vec![says("hi")],
        ..Request::default()
    };
    assert_eq!(wire::body::<Desk>(&asked)["reasoning_effort"], "none");
    asked.tools = vec![tool("files_read")];
    assert!(wire::body::<Desk>(&asked).get("reasoning_effort").is_none());
}

#[test]
fn a_turn_tells_the_tools_as_they_stand_now() {
    let changed = UserBlock::Tools {
        defined: vec![tool("files_write")],
        withdrawn: vec!["files_read".into()],
    };
    let asked = Request {
        model: MODEL.into(),
        tools: vec![tool("files_read"), tool("files_list")],
        messages: vec![
            says("hi"),
            Message::User {
                blocks: vec![changed],
            },
        ],
        ..Request::default()
    };
    let call = call(Ask::Turn, &asked);
    let place = (call.method, call.path, call.streams);
    let completions = Path::OfBase("/v1/chat/completions".into());
    assert_eq!(place, (Method::Post, completions, true));
    let body: Value = serde_json::from_slice(&call.body).unwrap();
    let tools = body["tools"].as_array().unwrap();
    let named = tools.iter().map(|tool| tool["function"]["name"].as_str());
    let named: Vec<&str> = named.flatten().collect();
    assert_eq!(named, ["files_list", "files_write"]);
}

#[test]
fn the_server_says_its_models_and_a_name_it_does_not_know_is_told() {
    let listed = json!({ "object": "list", "data": [
        { "id": MODEL, "object": "model", "holds": 131_072 },
    ]});
    let listed = listed.to_string();
    let Told::Models(models) = read(Ask::Models, 200, &listed) else {
        panic!("a list of models");
    };
    let models: Vec<Value> = models
        .iter()
        .map(|model| serde_json::from_slice(model).unwrap())
        .collect();
    assert_eq!(models, [json!({ "id": MODEL, "name": MODEL })]);
    let named = |name: &str| Ask::Model { name: name.into() };
    let Told::Model(model) = read(named(MODEL), 200, &listed) else {
        panic!("a model");
    };
    let model: model_wire::Model = serde_json::from_slice(&model).unwrap();
    assert_eq!(model.window, Some(131_072));
    let other = failure(read(named("cadence-70b"), 200, &listed));
    assert!(other.message.contains(MODEL), "{}", other.message);
    assert_eq!(other.class, Class::Provider);
    let unread = failure(read(Ask::Models, 200, "[]"));
    assert_eq!(unread.class, Class::Wire);
}

#[test]
fn a_refusal_is_told_in_the_servers_words_and_read_as_what_harness_acts_on() {
    let error = |message: &str| json!({ "error": { "message": message } }).to_string();
    let bare = json!({ "error": "Not now" }).to_string();
    let cases = [
        (
            400,
            error("It is TOO long"),
            Class::Overflow,
            "It is TOO long",
        ),
        (
            400,
            error("no such thing"),
            Class::Provider,
            "no such thing",
        ),
        (503, bare, Class::Overloaded, "Not now"),
        (502, "<html>".to_owned(), Class::Overloaded, "502"),
    ];
    for (status, body, class, words) in cases {
        let refused = failure(read(Ask::Turn, status, &body));
        assert_eq!(refused.class, class, "{body}");
        assert!(refused.message.contains(words), "{}", refused.message);
    }
    let keyless = read(
        Ask::Turn,
        401,
        &json!({ "error": "Unauthorized" }).to_string(),
    );
    let Told::Refused(why) = keyless else {
        panic!("the account is refused: {keyless:?}");
    };
    assert!(why.contains("Unauthorized"), "{why}");
}

#[test]
fn a_summary_is_a_turn_without_tools_and_counts_what_the_server_said() {
    let asked = Request {
        model: MODEL.into(),
        tools: vec![tool("files_read")],
        messages: vec![says("Read it.")],
        compaction_instruction: Some("Keep the names.".into()),
        ..Request::default()
    };
    let body = call(Ask::Summary, &asked).body;
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert!(body.get("tools").is_none());
    let words = json!("Read it.\n\nKeep the names.");
    assert_eq!(body["messages"][0]["content"], words);
    let mut summing = Summing::<Fold<Desk>>::begun(MODEL);
    let chunks = [
        chunk(json!({ "content": "So far." }), None),
        chunk(json!({}), Some("stop")),
        used(9, 0, 3),
    ];
    let lines = chunks.iter().map(Value::to_string);
    let lines = lines.chain(["[DONE]".to_owned()]);
    let said: Vec<SummaryEvent> = lines.flat_map(|line| summing.event(&line)).collect();
    let [SummaryEvent::Summary(summary)] = said.as_slice() else {
        panic!("one summary: {said:?}");
    };
    assert_eq!((summary.text.as_str(), summary.tokens), ("So far.", 3));
    assert_eq!(Fold::<Desk>::begun(MODEL).used(), None);
}
