use model_wire::adapt::{CLAUDE_AGENT_IDENTITY, GATEWAY_ACCOUNT, GATEWAY_POOL, GATEWAY_PREFER};
use model_wire::{Message, Request, Target, UserBlock};

use crate::program::answer;
use crate::{Ask, Query, Reply};

fn request(target: Target) -> Request {
    Request {
        model: "claude-test".into(),
        max_tokens: 1024,
        messages: vec![Message::User {
            blocks: vec![UserBlock::Text {
                text: "hello".into(),
            }],
        }],
        target,
        ..Request::default()
    }
}

fn whole(request: &Request) -> Vec<u8> {
    serde_json::to_vec(request).unwrap()
}

fn header(request: &Request) -> Vec<u8> {
    let mut open = serde_json::to_value(request).unwrap();
    let fields = open.as_object_mut().unwrap();
    fields.remove("messages");
    fields.remove("target");
    let mut text = open.to_string();
    text.pop();
    text.push_str(",\"messages\":[");
    text.into_bytes()
}

fn head(provider: &str, ask: Ask, request: &Request) -> crate::Head {
    let query = Query::Head {
        provider: provider.into(),
        ask,
        header: header(request),
        sealed: false,
        target: serde_json::to_vec(&request.target).unwrap(),
    };
    match answer(query, |_| unreachable!()).unwrap() {
        Reply::Head(head) => head,
        other => panic!("{other:?}"),
    }
}

fn body(provider: &str, ask: Ask, request: &Request) -> Vec<u8> {
    let query = Query::Body {
        provider: provider.into(),
        ask,
        parts: Vec::new(),
    };
    match answer(query, |_| Ok(whole(request))).unwrap() {
        Reply::Body(body) => body,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_anthropic_turn_is_a_streamed_messages_post_opening_with_the_agent_identity() {
    let asked = request(Target::Unpinned);
    let head = head("anthropic", Ask::Turn, &asked);
    assert_eq!(
        (head.method.as_str(), head.target.as_str()),
        ("POST", "/v1/messages")
    );
    assert!(head.streams);
    let body: serde_json::Value =
        serde_json::from_slice(&body("anthropic", Ask::Turn, &asked)).unwrap();
    assert_eq!(body["system"][0]["text"], CLAUDE_AGENT_IDENTITY);
}

#[test]
fn a_pinned_target_is_the_gateway_account_and_a_preferred_one_may_fall_over() {
    let pinned = Target::Pinned {
        service: "model".into(),
        account: "a".into(),
    };
    let head_pinned = head("openai", Ask::Turn, &request(pinned));
    assert!(
        head_pinned
            .headers
            .contains(&(GATEWAY_ACCOUNT.into(), "a".into()))
    );
    let preferred = Target::Preferred {
        service: "model".into(),
        account: "b".into(),
    };
    let head_preferred = head("openai", Ask::Turn, &request(preferred));
    assert!(
        head_preferred
            .headers
            .contains(&(GATEWAY_PREFER.into(), "b".into()))
    );
}

#[test]
fn the_gateway_names_the_answering_account_and_its_pool_in_harness_words() {
    let query = Query::Budget {
        provider: "anthropic".into(),
        headers: vec![
            (GATEWAY_ACCOUNT.into(), "a".into()),
            (GATEWAY_POOL.into(), "a, b".into()),
        ],
    };
    let Reply::Budget(headers) = answer(query, |_| unreachable!()).unwrap() else {
        panic!()
    };
    assert!(headers.contains(&("x-harness-account".into(), "a".into())));
    assert!(headers.contains(&("x-harness-pool".into(), "a, b".into())));
}

#[test]
fn an_unknown_provider_is_refused_by_name() {
    let query = Query::Body {
        provider: "nobody".into(),
        ask: Ask::Turn,
        parts: Vec::new(),
    };
    let asked = whole(&request(Target::Unpinned));
    let refused = answer(query, |_| Ok(asked)).unwrap_err();
    assert!(refused.to_string().contains("nobody"), "{refused}");
}

#[test]
fn each_event_answers_its_own_lines_and_the_fold_carries_into_the_next_call() {
    let start = br#"event: message_start
data: {"type":"message_start","message":{"model":"claude-test","usage":{"input_tokens":3,"output_tokens":0}}}"#;
    let open = br#"event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#;
    let ping = b"event: ping\ndata: {\"type\":\"ping\"}".to_vec();
    let translate = |fold, events| Query::Translate {
        provider: "anthropic".into(),
        ask: Ask::Turn,
        model: "claude-test".into(),
        fold,
        events,
    };
    let Reply::Translated(first) = answer(
        translate(Vec::new(), vec![start.to_vec(), ping]),
        |_| unreachable!(),
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(first.lines.len(), 2);
    assert!(first.lines[1].is_empty());
    let Reply::Translated(next) = answer(
        translate(first.fold, vec![open.to_vec()]),
        |_| unreachable!(),
    )
    .unwrap() else {
        panic!()
    };
    assert!(String::from_utf8_lossy(&next.lines[0]).contains("\"block\""));
}

#[test]
fn an_openai_model_is_known_without_asking_and_an_anthropic_one_is_asked() {
    let known = |provider: &str| Query::Known {
        provider: provider.into(),
        ask: Ask::Model { name: "m".into() },
    };
    let Reply::Known(asked) = answer(known("anthropic"), |_| unreachable!()).unwrap() else {
        panic!()
    };
    assert_eq!(asked, None);
    let Reply::Known(Some(read)) = answer(known("openai"), |_| unreachable!()).unwrap() else {
        panic!()
    };
    assert_eq!(read.status, 200);
    let model: model_wire::Model = serde_json::from_slice(&read.body).unwrap();
    assert_eq!(model.provider, "openai");
}

#[test]
fn a_providers_own_list_is_asked_and_read_as_ids_and_names() {
    let asked = request(Target::Unnamed);
    let anthropic = head("anthropic", Ask::Models, &asked);
    let spelled = (anthropic.method.as_str(), anthropic.target.as_str());
    assert_eq!(spelled, ("GET", "/v1/models?limit=1000"));
    let openai = head("openai", Ask::Models, &asked);
    assert_eq!(openai.target, "/models?client_version=0.165.0");
    let read = |provider: &str, body: &str| {
        let query = Query::Read {
            provider: provider.into(),
            ask: Ask::Models,
            model: String::new(),
            status: 200,
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
            now: 0,
        };
        let Reply::Read(read) = answer(query, |_| unreachable!()).unwrap() else {
            panic!("a list is read");
        };
        let listed: serde_json::Value = serde_json::from_slice(&read.body).unwrap();
        (read.status, listed)
    };
    let claude = read(
        "anthropic",
        r#"{"data":[{"id":"claude-x","display_name":"Claude X"}]}"#,
    );
    let expected = serde_json::json!([{"id": "claude-x", "name": "Claude X"}]);
    assert_eq!(claude, (200, expected));
    let codex = read(
        "openai",
        r#"{"models":[{"slug":"gpt-x","display_name":"GPT X","visibility":"list"},{"slug":"hidden","visibility":"hide"}]}"#,
    );
    let expected = serde_json::json!([{"id": "gpt-x", "name": "GPT X"}]);
    assert_eq!(codex, (200, expected));
    let keyed = read("openai", r#"{"data":[{"id":"gpt-y"}]}"#);
    let expected = serde_json::json!([{"id": "gpt-y", "name": "gpt-y"}]);
    assert_eq!(keyed, (200, expected));
    let (status, _) = read("openai", "not json");
    assert_eq!(status, 502);
}
