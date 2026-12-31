//! Each company's service against what it answered: the refusal of a key it doesn't know, the models it
//! lists, and what is sent to it in the words each model is asked in.
use std::collections::{BTreeMap, BTreeSet};

use model_adapter_hosted::{ModelAdapterHosted, words};
use model_adapter_trait::{
    Account, Adapter, Answer, Ask, Call, Entry, Method, Path, Piece, Request, Said, Told, Way,
};
use model_wire::{
    Block, Event, Lane, Message, Offered, Shown, SummaryEvent, Thinking, Tool, UserBlock,
};
use serde_json::{Value, json};

const REFUSED: &str = include_str!("recorded/refused.json");
const LISTED: &str = include_str!("recorded/listed.json");

fn adapter(word: &str) -> ModelAdapterHosted {
    let program = format!("somebody/model-adapter-{word}");
    ModelAdapterHosted::under(&program).unwrap_or_else(|| panic!("{word} is adapted"))
}

fn account(word: &str) -> Account {
    let way: Way = adapter(word).about().ways[0].read().expect("a way reads");
    Account {
        base: way.base.expect("a company has an address"),
        signed_in: false,
    }
}

fn read(word: &str, ask: Ask, status: u16, body: &str) -> Told {
    adapter(word).read(Answer {
        ask,
        account: account(word),
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
        now: 0,
    })
}

fn listed(word: &str, rows: &Value) -> Vec<String> {
    let body = json!({ "data": rows }).to_string();
    let Told::Models(models) = read(word, Ask::Models, 200, &body) else {
        panic!("{word} lists its models");
    };
    let id = |model: &Vec<u8>| serde_json::from_slice::<Offered>(model).unwrap().id;
    models.iter().map(id).collect()
}

fn asked(word: &str, ask: Ask, request: &Request) -> (Call, Value) {
    let said = adapter(word).write(ask, account(word), request.clone());
    let Ok(Said::Call(call)) = said else {
        panic!("{word} is called");
    };
    let body = match call.body.is_empty() {
        true => Value::Null,
        false => serde_json::from_slice(&call.body).unwrap(),
    };
    (call, body)
}

fn path(call: &Call) -> &str {
    match &call.path {
        Path::OfBase(path) | Path::OfServer(path) => path,
    }
}

fn header<'a>(call: &'a Call, name: &str) -> Option<&'a str> {
    let mut headers = call.headers.iter();
    let (_, value) = headers.find(|(header, _)| header == name)?;
    Some(value)
}

/// A conversation that ran a tool.
fn request(word: &str, model: &str) -> Request {
    let ran = Block::ToolUse {
        id: "toolu_01A09q90qw90lq917835lq9".into(),
        name: "files_read".into(),
        input: r#"{"path":"/notes"}"#.into(),
    };
    let result = UserBlock::Result {
        call: "toolu_01A09q90qw90lq917835lq9".into(),
        failed: false,
        content: vec![Shown::Text {
            text: "Water the plants.".into(),
        }],
    };
    let says = |text: &str| UserBlock::Text { text: text.into() };
    Request {
        model: model.into(),
        max_tokens: 4096,
        thinking: Some(Thinking::High),
        system: vec!["You keep the notes.".into(), "The garden is yours.".into()],
        tools: vec![Tool {
            name: "files_read".into(),
            description: "Reads a file.".into(),
            schema: json!({ "type": "object" }),
        }],
        messages: vec![
            Message::User {
                blocks: vec![says("What is there to do?")],
            },
            Message::Assistant {
                lane: Lane::of(word, model),
                blocks: vec![ran],
            },
            Message::User {
                blocks: vec![result],
            },
        ],
        cache_key: Some("a conversation".into()),
        ..Request::default()
    }
}

#[test]
fn each_company_is_one_program_by_its_own_name() {
    let each: Vec<&str> = words().collect();
    let once: BTreeSet<&str> = each.iter().copied().collect();
    assert_eq!(once.len(), each.len());
    let mut ids = BTreeSet::new();
    for word in each {
        let about = adapter(word).about();
        assert_eq!(about.provider, word);
        let ways: Vec<Way> = about.ways.iter().filter_map(|way| way.read()).collect();
        assert!(!ways.is_empty(), "{word}");
        for way in ways {
            assert!(ids.insert(way.id.clone()), "{} is two ways", way.id);
            let mut base = way.base.unwrap();
            assert!(base.starts_with("https://"), "{base}");
            for (language, says) in way.terms.0.iter() {
                assert!(!language.is_empty() && !says.is_empty());
            }
            let keyed = match way.entry {
                Entry::Key(keyed) => keyed,
                Entry::KeyPage(page) => page.keyed,
                Entry::KeyAt(at) => {
                    for blank in at.blanks.iter().filter_map(|blank| blank.read()) {
                        let left = format!("{{{}}}", blank.name);
                        assert!(base.contains(&left), "{base} leaves {left}");
                        base = base.replace(&left, &blank.example);
                    }
                    at.keyed
                }
                other => panic!("{word} is had by a key: {other:?}"),
            };
            assert!(!base.contains(['{', '}']), "{base}");
            assert!(["authorization", "x-goog-api-key"].contains(&keyed.header.as_str()));
        }
    }
    assert!(ModelAdapterHosted::under("somebody/model-adapter-hosted").is_none());
    assert!(ModelAdapterHosted::under("somebody/openrouter").is_none());
}

#[test]
fn a_key_a_company_does_not_know_is_told_as_one() {
    let refused: BTreeMap<String, Value> = serde_json::from_str(REFUSED).unwrap();
    for (word, answer) in refused {
        let status = answer["status"].as_u64().unwrap().try_into().unwrap();
        let told = read(&word, Ask::Models, status, answer["body"].as_str().unwrap());
        assert!(matches!(told, Told::Refused(_)), "{word}: {told:?}");
    }
}

#[test]
fn a_list_begins_with_the_best_model_and_holds_only_what_converses() {
    let lists: BTreeMap<String, Value> = serde_json::from_str(LISTED).unwrap();
    let firsts = [
        ("huggingface", "moonshotai/Kimi-K3.1-Pro"),
        ("nvidia", "nvidia/nemotron-3.5-super-vl-120b-a12b"),
        ("opencode", "kimi-k3.1-pro"),
        ("opencode-go", "kimi-k3.1-pro"),
        ("openrouter", "moonshotai/kimi-k3.1-pro"),
        ("vercel", "zai/glm-5.4"),
    ];
    for (word, first) in firsts {
        let models = listed(word, &lists[word]);
        assert_eq!(models[0], first, "{word}");
        let elsewise = ["embed", "guard", "image", "transcribe", "-batch", ":batch"];
        for model in &models {
            let converses = !elsewise.iter().any(|does| model.contains(does));
            assert!(converses, "{word} offers {model}");
        }
    }
    let chats = |word: &str| {
        let rows = lists[word].as_array().unwrap().iter();
        rows.filter(|row| row["type"] == "chat").count()
    };
    for word in ["opencode", "opencode-go"] {
        let offered = listed(word, &lists[word]).len();
        assert_eq!(offered, chats(word), "{word} is asked in other words");
    }
}

#[test]
fn a_model_is_asked_in_the_words_its_service_takes_it_in() {
    let takes = [
        (
            "amazon-bedrock",
            "anthropic.claude-opus-5-6",
            "/anthropic/v1/messages",
        ),
        (
            "amazon-bedrock",
            "openai.gpt-6-astra",
            "/openai/v1/responses",
        ),
        (
            "amazon-bedrock",
            "openai.gpt-oss-120b",
            "/v1/chat/completions",
        ),
        ("azure", "gpt-5.5", "/responses"),
        ("azure", "o4-mini", "/responses"),
        ("azure", "grok-4.6", "/chat/completions"),
        ("cloudflare", "@cf/zai-org/glm-5.3", "/v1/chat/completions"),
        ("minimax", "MiniMax-M4", "/anthropic/v1/messages"),
        ("meta", "muse-spark-1.3", "/responses"),
        ("opencode", "claude-opus-5-6", "/anthropic/v1/messages"),
        ("opencode", "gpt-6-sol", "/openai/v1/responses"),
        (
            "opencode",
            "gemini-4-argon",
            "/google/v1beta/models/gemini-4-argon:streamGenerateContent?alt=sse",
        ),
        ("opencode", "minimax-m3", "/openai/v1/chat/completions"),
        ("opencode-go", "minimax-m3", "/anthropic/v1/messages"),
        (
            "openrouter",
            "anthropic/claude-opus-5.6",
            "/chat/completions",
        ),
        (
            "vertex-ai",
            "gemini-4-argon",
            "/models/gemini-4-argon:streamGenerateContent?alt=sse",
        ),
        ("xai", "grok-4.7", "/responses"),
    ];
    for (word, model, at) in takes {
        for ask in [Ask::Turn, Ask::Summary] {
            let (call, _) = asked(word, ask, &request(word, model));
            assert_eq!(path(&call), at, "{word} takes {model}");
            assert!(call.streams && call.method == Method::Post);
            assert_eq!(header(&call, "content-type"), Some("application/json"));
        }
    }
    let (call, _) = asked("opencode-go", Ask::Turn, &request("opencode-go", "glm-5.4"));
    assert_eq!(header(&call, "x-opencode-session"), Some("a conversation"));
}

#[test]
fn a_service_is_sent_nothing_only_the_models_maker_knows() {
    let (call, body) = asked(
        "opencode",
        Ask::Turn,
        &request("opencode", "claude-opus-5-6"),
    );
    assert_eq!(header(&call, "anthropic-version"), Some("2023-06-01"));
    let sent = body.to_string();
    assert!(!sent.contains("ttl") && !sent.contains("eager_input_streaming"));
    assert_eq!(body["output_config"]["effort"], "high");
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");

    let (_, body) = asked("minimax", Ask::Turn, &request("minimax", "MiniMax-M4"));
    assert!(body.get("thinking").is_none() && body.get("output_config").is_none());

    let (_, body) = asked("xai", Ask::Turn, &request("xai", "grok-4.7"));
    for ours in ["instructions", "tool_choice", "parallel_tool_calls"] {
        assert!(body.get(ours).is_none(), "{ours}");
    }
    let mut hardest = request("xai", "grok-4.7");
    hardest.thinking = Some(Thinking::Max);
    let (_, body) = asked("xai", Ask::Turn, &hardest);
    assert_eq!(body["reasoning"]["effort"], "high");
    hardest.model = "gpt-5.5".into();
    let (_, body) = asked("azure", Ask::Turn, &hardest);
    assert_eq!(body["reasoning"]["effort"], "max");
}

#[test]
fn claude_is_asked_for_a_summary_with_its_tools_named_and_none_to_call() {
    let (_, body) = asked(
        "opencode",
        Ask::Summary,
        &request("opencode", "claude-opus-5-6"),
    );
    assert_eq!(body["tools"][0]["name"], "files_read");
    assert_eq!(body["tool_choice"]["type"], "none");
    let (_, body) = asked("minimax", Ask::Summary, &request("minimax", "MiniMax-M4"));
    assert!(body.get("tools").is_none() && body.get("tool_choice").is_none());
}

#[test]
fn how_to_think_is_said_as_each_service_takes_it() {
    let body = |word: &str, model: &str, thinking: Thinking| {
        let request = Request {
            thinking: Some(thinking),
            ..request(word, model)
        };
        asked(word, Ask::Turn, &request).1
    };
    let deepseek = body("deepseek", "deepseek-v4-pro", Thinking::Max);
    assert_eq!(deepseek["thinking"]["type"], "enabled");
    assert_eq!(deepseek["reasoning_effort"], "max");
    assert_eq!(deepseek["messages"][2]["reasoning_content"], "");
    let zai = body("zai", "glm-5.4", Thinking::Off);
    let kept = json!({ "type": "disabled", "clear_thinking": false });
    assert_eq!(zai["thinking"], kept);
    let qwen = body("qwen", "qwen4-max", Thinking::Low);
    assert_eq!(qwen["enable_thinking"], true);
    let together = body("together", "moonshotai/Kimi-K3.1-Pro", Thinking::Off);
    assert_eq!(together["reasoning"]["enabled"], false);
    let openrouter = body("openrouter", "anthropic/claude-opus-5.6", Thinking::Xhigh);
    assert_eq!(openrouter["reasoning"]["effort"], "xhigh");
    assert_eq!(openrouter["cache_control"]["type"], "ephemeral");
    let vercel = body("vercel", "zai/glm-5.4", Thinking::Medium);
    assert_eq!(vercel["reasoning"]["effort"], "medium");
    let groq = body("groq", "qwen/qwen3.8-27b", Thinking::High);
    assert!(groq.get("reasoning_effort").is_none());
}

#[test]
fn mistral_is_sent_the_ids_of_calls_as_it_takes_them() {
    let (_, body) = asked(
        "mistral",
        Ask::Turn,
        &request("mistral", "mistral-large-latest"),
    );
    let id = body["messages"][2]["tool_calls"][0]["id"].as_str().unwrap();
    assert!(id.len() == 9 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    assert_eq!(body["messages"][3]["tool_call_id"], id);
    assert!(body.get("stream_options").is_none());
}

#[test]
fn a_list_of_another_shape_is_read_as_any_other() {
    let window = |value: &str| json!([{ "property_id": "context_window", "value": value }]);
    let rows = json!({ "result": [
        { "name": "@cf/openai/gpt-oss-120b", "properties": window("128000") },
        { "name": "@cf/zai-org/glm-4.7-flash", "properties": window("131072") },
        { "name": "@cf/zai-org/glm-5.3", "properties": [] },
    ]});
    let Told::Models(models) = read("cloudflare", Ask::Models, 200, &rows.to_string()) else {
        panic!("Cloudflare lists its models");
    };
    let first: Offered = serde_json::from_slice(&models[0]).unwrap();
    assert_eq!(
        (models.len(), first.id.as_str()),
        (3, "@cf/zai-org/glm-5.3")
    );
    let name = "@cf/zai-org/glm-4.7-flash".to_owned();
    let told = read("cloudflare", Ask::Model { name }, 200, &rows.to_string());
    let Told::Model(model) = told else {
        panic!("Cloudflare tells of a model: {told:?}");
    };
    let model: Value = serde_json::from_slice(&model).unwrap();
    assert_eq!(model["window"], 131_072);

    let row =
        |id: &str, chats: bool| json!({ "id": id, "capabilities": { "chat_completion": chats } });
    let azure = json!([
        row("gpt-4.1-2025-04-14", true),
        row("gpt-5.5-2026-04-23", true),
        row("gpt-5.5-2026-06-01", true),
        row("text-embedding-3-large", false),
    ]);
    assert_eq!(listed("azure", &azure), ["gpt-5.5", "gpt-4.1"]);
}

#[test]
fn a_service_that_lists_nothing_is_tried_with_the_key_and_offers_what_is_known() {
    let (call, _) = asked("vertex-ai", Ask::Models, &Request::default());
    assert_eq!(path(&call), "/models/gemini-4-argon:countTokens");
    assert!(!call.streams && call.method == Method::Post);
    let Told::Models(models) = read("vertex-ai", Ask::Models, 200, r#"{"totalTokens":1}"#) else {
        panic!("a key it takes offers the models");
    };
    let first: Offered = serde_json::from_slice(&models[0]).unwrap();
    assert_eq!(first.id, "gemini-4-argon");
    let wrong = json!({ "error": {
        "code": 400,
        "message": "API key not valid. Please pass a valid API key.",
        "status": "INVALID_ARGUMENT",
    }});
    let told = read("vertex-ai", Ask::Models, 400, &wrong.to_string());
    assert!(matches!(told, Told::Refused(_)), "{told:?}");
}

#[test]
fn an_answer_is_heard_in_the_words_it_was_asked_in() {
    let lines = [
        r#"data: {"type":"message_start","message":{"id":"m1","model":"MiniMax-M4","usage":{"input_tokens":9,"output_tokens":1}}}"#,
        r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done."}}"#,
        r#"data: {"type":"content_block_stop","index":0}"#,
        r#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":3}}"#,
        r#"data: {"type":"message_stop"}"#,
    ];
    let piece = |ask: Ask| Piece {
        ask,
        model: "MiniMax-M4".into(),
        state: Vec::new(),
        bytes: (lines.join("\n\n") + "\n\n").into_bytes(),
        last: true,
    };
    let heard = adapter("minimax").hear(piece(Ask::Turn));
    let last: Event = serde_json::from_slice(heard.said.last().unwrap()).unwrap();
    let Event::Reply(reply) = last else {
        panic!("a turn ends in its reply: {last:?}");
    };
    assert_eq!(reply.lane.provider, "minimax");
    let heard = adapter("minimax").hear(piece(Ask::Summary));
    let last: SummaryEvent = serde_json::from_slice(heard.said.last().unwrap()).unwrap();
    assert!(matches!(last, SummaryEvent::Summary(_)), "{last:?}");
}

#[test]
fn a_broken_summary_counts_words_in_the_opening_block_as_well_as_deltas() {
    for (model, first, second) in [
        (
            "claude-opus-5-6",
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":"답 "}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"\n"}}),
        ),
        (
            "minimax-m3",
            json!({"choices":[{"delta":{"content":"답 "}}]}),
            json!({"choices":[{"delta":{"content":"\n"}}]}),
        ),
    ] {
        let heard = adapter("opencode").hear(Piece {
            ask: Ask::Summary,
            model: model.into(),
            state: Vec::new(),
            bytes: format!("data: {first}\n\ndata: {second}\n\n").into_bytes(),
            last: true,
        });
        let last: SummaryEvent = serde_json::from_slice(heard.said.last().unwrap()).unwrap();
        let SummaryEvent::Failed(why) = last else {
            panic!("{model} has not finished");
        };
        assert_eq!(
            why.message, "summary: provider events=2, characters=3, trailing blanks=2",
            "{model}"
        );
    }
}
