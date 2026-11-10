use model_wire::adapt::{self, Ask, CLAUDE_AGENT_IDENTITY, Credential, Folding, Provider};
use model_wire::{Message, Request, Target, UserBlock};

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
fn the_budget_names_the_answering_account_and_its_pool_in_harness_words() {
    let pool = Some(vec!["a".to_owned(), "b".to_owned()]);
    let headers = adapt::budget(Provider::Anthropic, &[], Some("a".into()), pool);
    assert!(headers.contains(&("x-harness-account".into(), "a".into())));
    assert!(headers.contains(&("x-harness-pool".into(), "a, b".into())));
}

#[test]
fn each_event_folds_into_its_own_lines_and_the_fold_carries_across_calls() {
    let start = br#"event: message_start
data: {"type":"message_start","message":{"model":"claude-test","usage":{"input_tokens":3,"output_tokens":0}}}"#;
    let open = br#"event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#;
    let ping = b"event: ping\ndata: {\"type\":\"ping\"}".to_vec();
    let folding = Folding::new(Provider::Anthropic, "claude-test");
    let first = adapt::translate(
        Provider::Anthropic,
        &Ask::Turn,
        folding,
        &[start.to_vec(), ping],
    );
    assert_eq!(first.lines.len(), 2);
    assert!(first.lines[1].is_empty());
    let next = adapt::translate(
        Provider::Anthropic,
        &Ask::Turn,
        first.folding,
        &[open.to_vec()],
    );
    assert!(next.lines[0].contains("\"block\""), "{:?}", next.lines);
}

#[test]
fn an_openai_model_is_known_without_asking_and_an_anthropic_one_is_asked() {
    let ask = Ask::Model { name: "m".into() };
    assert_eq!(adapt::known(Provider::Anthropic, &ask), None);
    let known = adapt::known(Provider::Codex, &ask).unwrap();
    assert_eq!(known.provider, "openai");
}

#[test]
fn a_providers_own_list_is_asked_and_read_as_ids_and_names() {
    let asked = request(Target::Unnamed);
    let anthropic = adapt::head(Provider::Anthropic, &Ask::Models, &asked, false).unwrap();
    let spelled = (anthropic.method.as_str(), anthropic.target.as_str());
    assert_eq!(spelled, ("GET", "/v1/models?limit=1000"));
    let openai = adapt::head(Provider::Codex, &Ask::Models, &asked, false).unwrap();
    assert_eq!(openai.target, "/models?client_version=0.165.0");
    let read = |provider: Provider, body: &str| {
        let read = adapt::read(provider, &Ask::Models, "", 200, &[], body.as_bytes(), 0);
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
        r#"{"models":[{"slug":"gpt-x","display_name":"GPT X","visibility":"list"},{"slug":"hidden","visibility":"hide"}]}"#,
    );
    let expected = serde_json::json!([{"id": "gpt-x", "name": "GPT X"}]);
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
