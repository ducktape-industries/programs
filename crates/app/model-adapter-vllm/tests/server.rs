//! vLLM's adapter held to a real server: `recorded` has what a vLLM 0.36.0 was asked and what it answered. The
//! adapter writes what was asked, hears each answer and reads each refusal.
use harness_contract::{Flow, Partial, Wire};
use model_adapter_trait::{Account, Adapter, Answer, Ask, Piece, Said, Told};
use model_adapter_vllm::ModelAdapterVllm as Vllm;
use model_wire::{
    Block, Class, Event, Failure, Lane, Message, Model, Reply, Request, Shown, Stop, Tool, Usage,
    UserBlock,
};
use serde_json::{Value, json};

/// One that calls tools and never thinks, and one that thinks: the names the server gave them.
const HELPER: &str = "helper";
const THINKER: &str = "thinker";

const HOURS: &str = "What does the file /shared/hours.md say? Read it.";

macro_rules! recorded {
    ($name:literal) => {
        include_str!(concat!("recorded/", $name))
    };
}

fn account() -> Account {
    Account {
        base: "http://127.0.0.1:8000".into(),
        signed_in: false,
    }
}

fn written(request: Request) -> Value {
    let Ok(Said::Call(call)) = Vllm::write(Ask::Turn, account(), request) else {
        panic!("a turn is a call");
    };
    serde_json::from_slice(&call.body).unwrap()
}

/// What an answer that comes in pieces of `size` bytes says.
fn heard(model: &str, answer: &str, size: usize) -> Vec<Event> {
    let mut pieces = answer.as_bytes().chunks(size).peekable();
    let mut state = Vec::new();
    let mut said = Vec::new();
    while let Some(bytes) = pieces.next() {
        let heard = Vllm::hear(Piece {
            ask: Ask::Turn,
            model: model.into(),
            state,
            bytes: bytes.to_vec(),
            last: pieces.peek().is_none(),
        });
        state = heard.state;
        said.extend(heard.said.iter().map(|said| event(said)));
    }
    said
}

fn event(said: &[u8]) -> Event {
    serde_json::from_slice(said).unwrap()
}

/// What an answer ends in, which harness takes with every event before it.
fn reply(model: &str, answer: &str) -> Reply {
    let mut whole = heard(model, answer, answer.len());
    assert_eq!(heard(model, answer, 100), whole, "however it is cut");
    let mut taken = Partial::new(Wire::Harness);
    for event in &whole {
        assert_eq!(taken.flow, Flow::Open, "ahead of {event:?}");
        harness_contract::fold(&mut taken, event.clone(), |_, input| input);
    }
    assert_eq!(taken.flow, Flow::Ended);
    match whole.pop() {
        Some(Event::Reply(reply)) => reply,
        other => panic!("it ends in a reply: {other:?}"),
    }
}

fn read(ask: Ask, status: u16, body: &str) -> Told {
    Vllm::read(Answer {
        ask,
        account: account(),
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
        now: 0,
    })
}

fn window(listed: &str, name: &str) -> Option<u64> {
    let Told::Model(model) = read(Ask::Model { name: name.into() }, 200, listed) else {
        panic!("a model");
    };
    let model: Model = serde_json::from_slice(&model).unwrap();
    assert_eq!(model.provider, "vllm");
    model.window
}

fn class(status: u16, body: &str) -> Class {
    let Told::Failed(refused) = read(Ask::Turn, status, body) else {
        panic!("a failure: {body}");
    };
    let refused: Failure = serde_json::from_slice(&refused).unwrap();
    refused.class
}

fn says(text: &str) -> UserBlock {
    UserBlock::Text { text: text.into() }
}

fn asks(model: &str, max_tokens: u32, blocks: Vec<UserBlock>) -> Request {
    Request {
        model: model.into(),
        max_tokens,
        messages: vec![Message::User { blocks }],
        ..Request::default()
    }
}

fn asks_for_the_hours() -> Request {
    let schema = json!({
        "type": "object",
        "properties": { "path": { "type": "string" } },
        "required": ["path"],
    });
    let system = "You keep the files of a small team. Read a file with your tool before you say what it holds.";
    Request {
        system: vec![system.into()],
        tools: vec![Tool {
            name: "files_read".into(),
            description: "Reads a file of the network by its path.".into(),
            schema,
        }],
        ..asks(HELPER, 300, vec![says(HOURS)])
    }
}

fn is_told_the_hours() -> Request {
    let mut request = asks_for_the_hours();
    let thought = Block::Reasoning {
        text: "I have to read the file.".into(),
        sealed: None,
    };
    let call = Block::ToolUse {
        id: "call-a".into(),
        name: "files_read".into(),
        input: r#"{"path": "/shared/hours.md"}"#.into(),
    };
    let result = UserBlock::Result {
        call: "call-a".into(),
        failed: false,
        content: vec![Shown::Text {
            text: "Open from 9 to 18, closed on Sunday.".into(),
        }],
    };
    request.messages.extend([
        Message::Assistant {
            lane: Lane::of("vllm", HELPER),
            blocks: vec![thought, call],
        },
        Message::User {
            blocks: vec![result],
        },
    ]);
    request
}

#[test]
fn it_writes_what_the_server_was_asked() {
    let dot = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let picture = UserBlock::Image {
        media: "image/png".into(),
        data: dot.into(),
    };
    let cases = [
        (asks_for_the_hours(), recorded!("call.asked")),
        (is_told_the_hours(), recorded!("answered.asked")),
        (
            asks(THINKER, 5, vec![says(HOURS)]),
            recorded!("short.asked"),
        ),
        (
            asks(THINKER, 0, vec![says("What is it?"), picture]),
            recorded!("picture.asked"),
        ),
        (
            asks("other", 5, vec![says(HOURS)]),
            recorded!("no-model.asked"),
        ),
    ];
    for (request, asked) in cases {
        let asked: Value = serde_json::from_str(asked).unwrap();
        assert_eq!(written(request), asked);
    }
}

#[test]
fn a_call_of_a_tool_is_heard_with_what_was_said_beside_it() {
    let reply = reply(HELPER, recorded!("call.answer"));
    let call = Block::ToolUse {
        id: "chatcmpl-tool-8fbdb59d08833ff7".into(),
        name: "files_read".into(),
        input: r#"{"path": "/shared/hours.md"}"#.into(),
    };
    let beside = Block::Text {
        text: "I am reading the file located at /shared/hours.md]".into(),
        citations: Vec::new(),
    };
    assert_eq!(reply.said, [call, beside]);
    assert_eq!(reply.stop, Stop::ToolUse);
    assert_eq!(reply.lane, Lane::of("vllm", HELPER));
    let usage = Usage {
        input: 116,
        output: 27,
        ..Usage::default()
    };
    assert_eq!((reply.usage, reply.prompt), (usage, Some(116)));
}

#[test]
fn an_answer_ends_the_turn_and_one_cut_by_its_length_says_so() {
    let answered = reply(HELPER, recorded!("answered.answer"));
    let [Block::Text { text, .. }] = answered.said.as_slice() else {
        panic!("one text: {:?}", answered.said);
    };
    assert!(text.starts_with("It seems you're asking"), "{text}");
    assert_eq!((answered.stop, answered.usage.output), (Stop::EndTurn, 177));
    let short = reply(THINKER, recorded!("short.answer"));
    let thought = Block::Reasoning {
        text: " Okay, let".into(),
        sealed: None,
    };
    assert_eq!(short.said, [thought]);
    assert_eq!((short.stop, short.usage.output), (Stop::MaxTokens, 5));
}

#[test]
fn a_models_window_is_its_rows_or_that_of_the_model_a_lora_is_loaded_over() {
    let listed = recorded!("models.answer");
    assert_eq!(window(listed, HELPER), Some(4096));
    let mut listed: Value = serde_json::from_str(listed).unwrap();
    let rows = listed["data"].as_array_mut().unwrap();
    rows.push(json!({ "id": "notes", "parent": HELPER, "max_model_len": null }));
    assert_eq!(window(&listed.to_string(), "notes"), Some(4096));
}

#[test]
fn a_refusal_reads_as_the_class_harness_acts_on() {
    assert_eq!(class(400, recorded!("too-long.answer")), Class::Overflow);
    assert_eq!(class(400, recorded!("picture.answer")), Class::Pictures);
    assert_eq!(class(404, recorded!("no-model.answer")), Class::Provider);
}
