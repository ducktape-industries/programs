//! What llama.cpp's server does its own way: how it says a model's window, its reasoning, a conversation
//! too long for it and a picture its model can't see.
use model_adapter_llamacpp::ModelAdapterLlamacpp as LlamaCpp;
use model_adapter_trait::{Account, Adapter, Answer, Ask, Piece, Told};
use model_wire::{Block, Class, Event, Failure, Model};
use serde_json::{Value, json};

const MODEL: &str = "cadence-9b";

fn read(ask: Ask, status: u16, body: &Value) -> Told {
    LlamaCpp::read(Answer {
        ask,
        account: Account {
            base: "http://127.0.0.1:8080".into(),
            signed_in: false,
        },
        status,
        headers: Vec::new(),
        body: body.to_string().into_bytes(),
        now: 0,
    })
}

#[test]
fn a_models_window_is_what_the_server_was_started_with() {
    let listed = json!({ "object": "list", "data": [
        { "id": MODEL, "object": "model", "meta": { "n_ctx": 131_072, "n_ctx_train": 262_144 } },
    ]});
    let Told::Model(model) = read(Ask::Model { name: MODEL.into() }, 200, &listed) else {
        panic!("a model");
    };
    let model: Model = serde_json::from_slice(&model).unwrap();
    assert_eq!(model.window, Some(131_072));
    assert_eq!(model.provider, "llamacpp");
}

#[test]
fn a_refusal_reads_as_the_class_harness_acts_on() {
    let error = |kind: &str, message: &str| json!({ "error": { "code": 400, "type": kind, "message": message } });
    let too_long = error("exceed_context_size_error", "the request is too long");
    let blind = error(
        "server_error",
        "image input is not supported - hint: mmproj",
    );
    let loading = error("unavailable_error", "Loading model");
    let cases = [
        (400, too_long, Class::Overflow),
        (500, blind, Class::Pictures),
        (503, loading, Class::Overloaded),
        (400, error("invalid_request_error", "no"), Class::Provider),
    ];
    for (status, body, class) in cases {
        let Told::Failed(refused) = read(Ask::Turn, status, &body) else {
            panic!("a failure: {body}");
        };
        let refused: Failure = serde_json::from_slice(&refused).unwrap();
        assert_eq!(refused.class, class, "{body}");
    }
}

#[test]
fn its_reasoning_is_heard_as_reasoning() {
    let chunk = |delta: Value, finish: Option<&str>| json!({ "id": "chatcmpl-1", "model": MODEL, "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] });
    let chunks = [
        chunk(json!({ "reasoning_content": "Look first." }), None),
        chunk(json!({ "content": "Done." }), None),
        chunk(json!({}), Some("stop")),
    ];
    let lines = chunks.iter().map(|chunk| format!("data: {chunk}\n\n"));
    let stream: String = lines.chain(["data: [DONE]\n\n".to_owned()]).collect();
    let heard = LlamaCpp::hear(Piece {
        ask: Ask::Turn,
        model: MODEL.into(),
        state: Vec::new(),
        bytes: stream.into_bytes(),
        last: true,
    });
    let last: Event = serde_json::from_slice(heard.said.last().unwrap()).unwrap();
    let Event::Reply(reply) = last else {
        panic!("it ends in a reply: {last:?}");
    };
    let thought = Block::Reasoning {
        text: "Look first.".into(),
        sealed: None,
    };
    assert_eq!(reply.said.first(), Some(&thought));
}
