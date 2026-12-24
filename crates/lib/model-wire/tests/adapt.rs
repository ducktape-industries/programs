use model_wire::adapt::{
    self, Ask, CLAUDE_AGENT_IDENTITY, Credential, Folding, Provider, Summarizing,
};
use model_wire::{Class, Event, Message, Request, Target, UserBlock, codex};
use serde_json::{Value, json};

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

fn system_of(request: &Request, credential: Credential) -> Vec<String> {
    let spelled = adapt::spell(Provider::Anthropic, &Ask::Turn, request, credential).unwrap();
    let body: serde_json::Value = serde_json::from_slice(&spelled.body).unwrap();
    let blocks = body["system"].as_array().cloned().unwrap_or_default();
    blocks
        .iter()
        .map(|block| block["text"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn an_account_is_its_provider_by_the_host_its_base_calls() {
    let served = |base| Provider::serving(base).map(Provider::word);
    assert_eq!(served("https://api.anthropic.com"), Some("anthropic"));
    assert_eq!(served("https://api.openai.com/v1"), Some("openai"));
    assert_eq!(
        served("https://chatgpt.com/backend-api/codex"),
        Some("openai")
    );
    assert_eq!(
        served("https://generativelanguage.googleapis.com/v1beta"),
        Some("google")
    );
    assert_eq!(served("https://api.anthropic.com.example"), None);
    assert_eq!(served("http://api.anthropic.com"), None);
    assert_eq!(served("https://models.local"), None);
}

#[test]
fn every_provider_is_listed_once_and_named_by_its_word() {
    for provider in Provider::ALL {
        let place = match provider {
            Provider::Anthropic => 0,
            Provider::Codex => 1,
            Provider::Google => 2,
        };
        assert_eq!(Provider::ALL[place], provider);
        assert_eq!(Provider::named(provider.word()), Some(provider));
    }
}

#[test]
fn an_anthropic_turn_on_a_login_is_a_streamed_messages_post_opening_with_the_agent_identity() {
    let spelled = adapt::spell(
        Provider::Anthropic,
        &Ask::Turn,
        &request(Target::Unpinned),
        Credential::Login,
    )
    .unwrap();
    let line = (spelled.head.method.as_str(), spelled.head.target.as_str());
    assert_eq!(line, ("POST", "/v1/messages"));
    assert!(spelled.head.streams);
    let system = system_of(&request(Target::Unpinned), Credential::Login);
    assert_eq!(system, [CLAUDE_AGENT_IDENTITY]);
}

#[test]
fn an_anthropic_turn_on_a_key_sends_only_the_requests_own_system() {
    let asked = Request {
        system: vec!["be brief".into()],
        ..request(Target::Unpinned)
    };
    assert_eq!(system_of(&asked, Credential::Key), ["be brief"]);
}

#[test]
fn a_system_prompt_that_already_opens_with_the_line_carries_it_once() {
    let asked = Request {
        system: vec![format!("{CLAUDE_AGENT_IDENTITY}You are probe.")],
        ..request(Target::Unpinned)
    };
    let system = system_of(&asked, Credential::Login);
    assert_eq!(system, [CLAUDE_AGENT_IDENTITY, "You are probe."]);
}

#[test]
fn the_spelled_request_names_no_account_whatever_its_target() {
    let pinned = Target::Pinned {
        service: "model".into(),
        account: "a".into(),
    };
    let spelled = adapt::spell(
        Provider::Codex,
        &Ask::Turn,
        &request(pinned),
        Credential::Key,
    )
    .unwrap();
    let names_an_account = spelled.head.headers.iter().any(|(_, value)| value == "a");
    assert!(!names_an_account, "{:?}", spelled.head.headers);
}

#[test]
fn an_anthropic_summary_streams_under_the_compaction_beta_and_reads_to_its_compaction() {
    let asked = request(Target::Unpinned);
    let ask = Ask::Summary;
    let spelled = adapt::spell(Provider::Anthropic, &ask, &asked, Credential::Key).unwrap();
    assert!(spelled.head.streams);
    let beta = ("anthropic-beta".to_owned(), "compact-2026-09-04".to_owned());
    assert!(spelled.head.headers.contains(&beta));
    let body: serde_json::Value = serde_json::from_slice(&spelled.body).unwrap();
    assert_eq!(body["stream"], true);
    assert_eq!(body["compaction"]["type"], "summarize");
    let events = [
        r#"{"type":"message_start","message":{"model":"claude-test","content":[],"usage":{"input_tokens":3,"output_tokens":1}}}"#,
        r#"{"type":"ping"}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"compaction","content":"So far."}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"compaction"},"usage":{"output_tokens":7}}"#,
        r#"{"type":"message_stop"}"#,
    ];
    let mut summarizing = Summarizing::new(Provider::Anthropic, Credential::Key, "claude-test");
    let read = events.iter().find_map(|event| summarizing.event(event));
    let summary = read.unwrap().unwrap();
    assert_eq!(summary.text, "So far.");
    let usage = summary.usage.map(|usage| (usage.input, usage.output));
    assert_eq!(usage, Some((3, 7)));
}

#[test]
fn a_summary_the_model_finished_without_is_refused_and_one_that_failed_on_the_way_is_not() {
    let codex = Provider::Codex;
    let google = Provider::Google;
    let filtered = json!({ "incomplete_details": { "reason": "content_filter" } });
    let unnamed = json!({ "incomplete_details": null });
    let failed = json!({ "error": { "code": "timed_out", "message": "no" } });
    let ends = [
        (
            codex,
            json!({ "type": "response.incomplete", "response": filtered }),
            Class::Refused,
        ),
        (
            codex,
            json!({ "type": "response.incomplete", "response": unnamed }),
            Class::Provider,
        ),
        (
            codex,
            json!({ "type": "response.failed", "response": failed }),
            Class::Provider,
        ),
        (
            google,
            json!({ "candidates": [{ "finishReason": "SAFETY" }] }),
            Class::Refused,
        ),
        (
            google,
            json!({ "error": { "status": "ABORTED", "message": "no" } }),
            Class::Provider,
        ),
    ];
    for (provider, event, class) in ends {
        let mut summarizing = Summarizing::new(provider, Credential::Key, "m");
        let read = summarizing.event(&event.to_string()).expect("it ends");
        assert_eq!(read.unwrap_err().class, class, "{event}");
    }
}

#[test]
fn an_openai_model_is_known_without_asking_and_an_anthropic_one_is_asked() {
    let ask = Ask::Model { name: "m".into() };
    assert_eq!(
        adapt::known(Provider::Anthropic, Credential::Login, &ask),
        None
    );
    assert_eq!(adapt::known(Provider::Google, Credential::Key, &ask), None);
    let known = adapt::known(Provider::Codex, Credential::Login, &ask).unwrap();
    let known: model_wire::Model = serde_json::from_slice(&known).unwrap();
    assert_eq!(known.provider, "openai");
}

#[test]
fn a_providers_own_list_is_asked_and_read_as_ids_and_names() {
    let asked = request(Target::Unnamed);
    let anthropic = adapt::head(
        Provider::Anthropic,
        Credential::Key,
        &Ask::Models,
        &asked,
        false,
    )
    .unwrap();
    let spelled = (anthropic.method.as_str(), anthropic.target.as_str());
    assert_eq!(spelled, ("GET", "/v1/models?limit=1000"));
    let openai = adapt::head(
        Provider::Codex,
        Credential::Key,
        &Ask::Models,
        &asked,
        false,
    )
    .unwrap();
    let claimed = codex::CLIENT_VERSION;
    assert_eq!(openai.target, format!("/models?client_version={claimed}"));
    let version = ("version".to_owned(), claimed.to_owned());
    assert_eq!(openai.headers, vec![version.clone()]);
    let turn = adapt::head(Provider::Codex, Credential::Key, &Ask::Turn, &asked, false).unwrap();
    assert!(turn.headers.contains(&version));
    let summary = adapt::head(
        Provider::Codex,
        Credential::Key,
        &Ask::Summary,
        &asked,
        false,
    )
    .unwrap();
    assert!(summary.headers.contains(&version));
    let read = |provider: Provider, body: &str| {
        let read = adapt::read(provider, &Ask::Models, 200, &[], body.as_bytes(), 0);
        let listed: serde_json::Value = serde_json::from_slice(&read.body).unwrap();
        (read.status, listed)
    };
    let claude = read(
        Provider::Anthropic,
        r#"{"data":[{"id":"claude-x","display_name":"Claude X"}]}"#,
    );
    let expected = serde_json::json!([{"id": "claude-x", "name": "Claude X"}]);
    assert_eq!(claude, (200, expected));
    let codex = read(
        Provider::Codex,
        r#"{"models":[{"slug":"gpt-z","visibility":"list"},{"slug":"gpt-y","display_name":"GPT Y","visibility":"list","priority":3},{"slug":"hidden","visibility":"hide","priority":0},{"slug":"gpt-x","display_name":"GPT X","visibility":"list","priority":1}]}"#,
    );
    let expected = serde_json::json!([
        {"id": "gpt-x", "name": "GPT X", "priority": 1},
        {"id": "gpt-y", "name": "GPT Y", "priority": 3},
        {"id": "gpt-z", "name": "gpt-z"}
    ]);
    assert_eq!(codex, (200, expected));
    let keyed = read(Provider::Codex, r#"{"data":[{"id":"gpt-y"}]}"#);
    let expected = serde_json::json!([{"id": "gpt-y", "name": "gpt-y"}]);
    assert_eq!(keyed, (200, expected));
    let (status, _) = read(Provider::Codex, "not json");
    assert_eq!(status, 502);
}

#[test]
fn a_key_account_drops_the_agent_identity_its_prompt_opens_with() {
    let opens = Request {
        system: vec![format!("{CLAUDE_AGENT_IDENTITY}You are tech.")],
        ..request(Target::Unpinned)
    };
    assert_eq!(system_of(&opens, Credential::Key), ["You are tech."]);
    let alone = Request {
        system: vec![CLAUDE_AGENT_IDENTITY.to_owned(), "be brief".to_owned()],
        ..request(Target::Unpinned)
    };
    assert_eq!(system_of(&alone, Credential::Key), ["be brief"]);
    let system = system_of(&alone, Credential::Login);
    assert_eq!(system, [CLAUDE_AGENT_IDENTITY, "be brief"]);
}

#[test]
fn only_a_refusal_of_the_account_itself_says_the_account_was_refused() {
    let organization = br#"{"type":"error","error":{"type":"permission_error","message":"OAuth authentication is currently not allowed for this organization."}}"#;
    let resource = br#"{"type":"error","error":{"type":"permission_error","message":"Your API key does not have permission to use the specified resource."}}"#;
    let unauthorized = br#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
    let said = adapt::account_refused(Provider::Anthropic, 403, organization).unwrap();
    assert!(said.contains("not allowed for this organization"), "{said}");
    assert!(adapt::account_refused(Provider::Anthropic, 401, unauthorized).is_some());
    assert_eq!(
        adapt::account_refused(Provider::Anthropic, 403, resource),
        None
    );
    assert_eq!(
        adapt::account_refused(Provider::Anthropic, 429, organization),
        None
    );
    assert!(adapt::account_refused(Provider::Codex, 401, b"{}").is_some());
    assert_eq!(adapt::account_refused(Provider::Codex, 403, b"{}"), None);
}

struct Wire {
    provider: Provider,
    credential: Credential,
    opening: Vec<Value>,
    thought: fn(&str) -> Value,
}

fn google_thought(text: &str) -> Value {
    let part = json!({ "text": text, "thought": true });
    json!({ "candidates": [{ "content": { "parts": [part] } }] })
}

fn wires_that_think() -> Vec<Wire> {
    let started =
        json!({ "model": "m", "content": [], "usage": { "input_tokens": 1, "output_tokens": 1 } });
    let thinking = json!({ "type": "thinking", "thinking": "", "signature": "" });
    let reasoning = json!({ "type": "reasoning", "id": "rs_1", "summary": [] });
    vec![
        Wire {
            provider: Provider::Anthropic,
            credential: Credential::Key,
            opening: vec![
                json!({ "type": "message_start", "message": started }),
                json!({ "type": "content_block_start", "index": 0, "content_block": thinking }),
            ],
            thought: |text| {
                let delta = json!({ "type": "thinking_delta", "thinking": text });
                json!({ "type": "content_block_delta", "index": 0, "delta": delta })
            },
        },
        Wire {
            provider: Provider::Codex,
            credential: Credential::Key,
            opening: vec![
                json!({ "type": "response.output_item.added", "output_index": 0, "item": reasoning }),
            ],
            thought: |text| {
                json!({
                    "type": "response.reasoning_summary_text.delta",
                    "output_index": 0, "summary_index": 0, "delta": text,
                })
            },
        },
        Wire {
            provider: Provider::Google,
            credential: Credential::Key,
            opening: vec![google_thought("So")],
            thought: google_thought,
        },
        Wire {
            provider: Provider::Google,
            credential: Credential::Login,
            opening: vec![
                json!({ "event_type": "step.start", "index": 0, "step": { "type": "thought" } }),
            ],
            thought: |text| {
                let content = json!({ "type": "text", "text": text });
                let delta = json!({ "type": "thought_summary", "content": content });
                json!({ "event_type": "step.delta", "index": 0, "delta": delta })
            },
        },
    ]
}

#[test]
fn a_piece_that_says_nothing_is_no_event_on_any_wire() {
    for wire in wires_that_think() {
        let name = format!("{} {:?}", wire.provider.word(), wire.credential);
        let mut folding = Folding::new(wire.provider, wire.credential, "model-test");
        for event in &wire.opening {
            folding.event(&event.to_string());
        }
        let silence = folding.event(&(wire.thought)("").to_string());
        assert_eq!(silence, Vec::<Event>::new(), "{name}: silence");
        let words = Event::Delta {
            index: 0,
            text: "Hm.".into(),
        };
        let said = folding.event(&(wire.thought)("Hm.").to_string());
        assert_eq!(said, vec![words], "{name}: words still pass");
    }
}
