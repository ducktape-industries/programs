//! OpenAI's adapter against streams in the shape of its documented Responses events (none is recorded
//! live yet): text, a function call, reasoning summaries, usage with a cached share, a refusal, an
//! incomplete reply, a failure, a stream cut short, and a request and its headers.
use model_adapter_openai::ModelAdapterOpenai as OpenAi;
use model_adapter_trait::events::Fold as _;
use model_adapter_trait::summary::{Metered, Summing};
use model_adapter_trait::{
    Account, Adapter, Answer, Ask, Call, Method, Path, Piece, Said, Told, Window,
};
use model_wire::{
    Block, Class, Event, Lane, Message, PDF, Reply, Request, Shown, Stop, SummaryEvent, Target,
    Thinking, Tool, Usage, UserBlock,
};
use openai_responses::{self as codex, Fold};
use serde_json::{Value, json};

const MODEL: &str = "gpt-test";

fn lines(events: &[Value]) -> Vec<String> {
    events.iter().map(Value::to_string).collect()
}

fn folded(events: &[Value]) -> Vec<Event> {
    let mut fold = Fold::begun(Lane::of(codex::PROVIDER, MODEL));
    let mut out: Vec<Event> = lines(events)
        .iter()
        .flat_map(|line| fold.event(line))
        .collect();
    if !out.iter().any(Event::ends) {
        out.push(fold.cut());
    }
    out
}

fn created() -> Value {
    json!({ "type": "response.created", "response": { "id": "resp_1", "model": MODEL, "status": "in_progress" } })
}

fn usage(input: u64, cached: u64, output: u64) -> Value {
    json!({
        "input_tokens": input,
        "input_tokens_details": { "cached_tokens": cached },
        "output_tokens": output,
        "output_tokens_details": { "reasoning_tokens": 0 },
        "total_tokens": input + output,
    })
}

fn completed(output: Value, usage: Value) -> Value {
    json!({
        "type": "response.completed",
        "response": { "id": "resp_1", "model": MODEL, "status": "completed", "output": output, "usage": usage },
    })
}

fn message_item(text: &str) -> Value {
    json!({
        "type": "message", "id": "msg_1", "role": "assistant", "status": "completed",
        "content": [{ "type": "output_text", "text": text, "annotations": [] }],
    })
}

fn call_item(arguments: &str) -> Value {
    json!({
        "type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "files_read",
        "arguments": arguments, "status": "completed",
    })
}

fn text_stream() -> Vec<Value> {
    let opened = json!({ "type": "message", "id": "msg_1", "role": "assistant", "status": "in_progress", "content": [] });
    vec![
        created(),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": opened }),
        json!({ "type": "response.output_text.delta", "output_index": 0, "content_index": 0, "item_id": "msg_1", "delta": "Hello" }),
        json!({ "type": "response.output_text.delta", "output_index": 0, "content_index": 0, "item_id": "msg_1", "delta": ", world" }),
        json!({ "type": "response.output_item.done", "output_index": 0, "item": message_item("Hello, world") }),
        completed(json!([message_item("Hello, world")]), usage(1000, 800, 5)),
    ]
}

fn text(text: &str) -> Block {
    Block::Text {
        text: text.into(),
        citations: Vec::new(),
    }
}

fn heard(events: &[Value]) -> Vec<Vec<Event>> {
    let mut state = Vec::new();
    let pieces = events.iter().map(|event| {
        let heard = OpenAi.hear(Piece {
            ask: Ask::Turn,
            model: MODEL.into(),
            state: std::mem::take(&mut state),
            bytes: format!("data: {event}\n\n").into_bytes(),
            last: false,
        });
        state = heard.state;
        let said = heard.said.iter();
        said.map(|said| serde_json::from_slice(said).unwrap())
            .collect()
    });
    pieces.collect()
}

#[test]
fn a_call_that_goes_on_in_blanks_after_a_key_ends_dropped_and_nothing_after_it_is_heard() {
    let opened = json!({
        "type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "forge_commit",
        "arguments": "", "status": "in_progress",
    });
    let delta = |text: &str| json!({ "type": "response.function_call_arguments.delta", "output_index": 0, "item_id": "fc_1", "delta": text });
    let wrong_key = delta("{\"edits\":[{\"replace\":\"open: false\",\"open: false))]\"");
    let blanks = delta(&" \n\t\t".repeat(100));
    let mut stream = vec![
        created(),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": opened }),
        wrong_key,
    ];
    stream.extend(vec![blanks; 5]);
    stream.push(completed(json!([call_item("{}")]), usage(1000, 800, 5)));
    let said = heard(&stream);
    assert!(said[3..5].iter().flatten().all(|event| !event.ends()));
    let [Event::Failed(failure)] = said[5].as_slice() else {
        panic!("one failure, not {:?}", said[5]);
    };
    assert_eq!(failure.class, Class::Dropped);
    assert!(said[6..].iter().all(Vec::is_empty));
}

#[test]
fn a_text_reply_streams_its_pieces_and_ends_in_the_whole_turn() {
    let events = folded(&text_stream());
    let streamed = &events[..events.len() - 1];
    let expected = [
        Event::Block {
            index: 0,
            block: text(""),
        },
        Event::Delta {
            index: 0,
            text: "Hello".into(),
        },
        Event::Delta {
            index: 0,
            text: ", world".into(),
        },
        Event::End { index: 0 },
    ];
    assert_eq!(streamed, expected);
    let whole = Reply {
        model: MODEL.into(),
        lane: Lane::of(codex::PROVIDER, MODEL),
        said: vec![text("Hello, world")],
        stop: Stop::EndTurn,
        usage: Usage {
            input: 200,
            output: 5,
            cache_read: 800,
            cache_write: 0,
        },
        prompt: Some(1000),
        context: None,
        stop_details: None,
    };
    assert_eq!(events.last(), Some(&Event::Reply(whole)));
}

#[test]
fn a_function_call_streams_its_arguments_and_ends_the_turn_as_tool_use() {
    let opened = json!({ "type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "files_read", "arguments": "", "status": "in_progress" });
    let stream = vec![
        created(),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": opened }),
        json!({ "type": "response.function_call_arguments.delta", "output_index": 0, "item_id": "fc_1", "delta": "{\"path\":" }),
        json!({ "type": "response.function_call_arguments.delta", "output_index": 0, "item_id": "fc_1", "delta": "\"/a\"}" }),
        json!({ "type": "response.function_call_arguments.done", "output_index": 0, "item_id": "fc_1", "arguments": "{\"path\":\"/a\"}" }),
        json!({ "type": "response.output_item.done", "output_index": 0, "item": call_item("{\"path\":\"/a\"}") }),
        completed(json!([call_item("{\"path\":\"/a\"}")]), usage(10, 0, 5)),
    ];
    let events = folded(&stream);
    let pieces: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::Delta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(pieces, ["{\"path\":", "\"/a\"}"]);
    let Some(Event::Reply(reply)) = events.last() else {
        panic!("a reply: {events:?}");
    };
    assert_eq!(reply.stop, Stop::ToolUse);
    let call = Block::ToolUse {
        id: "call_1".into(),
        name: "files_read".into(),
        input: "{\"path\":\"/a\"}".into(),
    };
    assert_eq!(reply.said, [call]);
}

#[test]
fn reasoning_summaries_stream_as_reasoning_with_their_parts_apart() {
    let opened = json!({ "type": "reasoning", "id": "rs_1", "summary": [] });
    let done = json!({
        "type": "reasoning", "id": "rs_1",
        "summary": [{ "type": "summary_text", "text": "First." }, { "type": "summary_text", "text": "Second." }],
    });
    let delta = |part: u64, text: &str| json!({ "type": "response.reasoning_summary_text.delta", "output_index": 0, "item_id": "rs_1", "summary_index": part, "delta": text });
    let stream = vec![
        created(),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": opened }),
        delta(0, "First."),
        delta(1, "Second."),
        json!({ "type": "response.output_item.done", "output_index": 0, "item": done }),
        completed(json!([]), usage(10, 0, 5)),
    ];
    let events = folded(&stream);
    let streamed: String = events
        .iter()
        .filter_map(|event| match event {
            Event::Delta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(streamed, "First.\n\nSecond.");
    let Some(Event::Reply(reply)) = events.last() else {
        panic!("a reply: {events:?}");
    };
    let thought = Block::Reasoning {
        text: "First.\n\nSecond.".into(),
        sealed: None,
    };
    assert_eq!(reply.said, [thought]);
}

#[test]
fn an_incomplete_reply_stops_at_max_tokens_and_a_failure_reads_by_its_code() {
    let incomplete = json!({
        "type": "response.incomplete",
        "response": { "model": MODEL, "status": "incomplete", "incomplete_details": { "reason": "max_output_tokens" }, "usage": usage(10, 0, 5) },
    });
    let Some(Event::Reply(reply)) = folded(&[created(), incomplete]).pop() else {
        panic!("an incomplete reply still answers");
    };
    assert_eq!(reply.stop, Stop::MaxTokens);
    let filtered = json!({
        "type": "response.incomplete",
        "response": { "model": MODEL, "status": "incomplete", "incomplete_details": { "reason": "content_filter" }, "usage": usage(10, 0, 5) },
    });
    let Some(Event::Reply(reply)) = folded(&[created(), filtered]).pop() else {
        panic!("a filtered reply still answers");
    };
    assert_eq!(reply.stop, Stop::Refusal);
    assert_eq!(reply.stop_details.as_deref(), Some("content_filter"));
    let failed = |code: &str| {
        json!({
            "type": "response.failed",
            "response": { "status": "failed", "error": { "code": code, "message": "no" } },
        })
    };
    let classes = [
        ("context_length_exceeded", Class::Overflow),
        ("rate_limit_exceeded", Class::Limited),
        ("server_error", Class::Overloaded),
        ("invalid_prompt", Class::Refused),
        ("image_content_policy_violation", Class::Pictures),
    ];
    for (code, class) in classes {
        let Some(Event::Failed(failure)) = folded(&[created(), failed(code)]).pop() else {
            panic!("{code} fails");
        };
        assert_eq!(failure.class, class, "{code}");
    }
}

#[test]
fn a_nested_stream_error_preserves_its_code_and_message() {
    let classes = [
        ("context_length_exceeded", Class::Overflow),
        ("rate_limit_exceeded", Class::Limited),
        ("server_error", Class::Overloaded),
        ("unknown_failure", Class::Provider),
    ];
    for (code, class) in classes {
        let event = json!({
            "type": "error",
            "error": { "type": "invalid_request_error", "code": code, "message": "the provider's explanation" },
        });
        let Some(Event::Failed(failure)) = folded(&[event]).pop() else {
            panic!("{code} fails");
        };
        assert_eq!(failure.class, class, "{code}");
        assert!(failure.message.contains(code));
        assert!(failure.message.contains("the provider's explanation"));
    }
}

#[test]
fn flat_stream_errors_keep_their_fields_and_empty_errors_stay_unclassified() {
    for nested in [None, Some(Value::Null), Some(json!("not an error object"))] {
        let mut event = json!({ "type": "error", "code": "server_error", "message": "try later" });
        if let Some(nested) = nested {
            event["error"] = nested;
        }
        let Some(Event::Failed(failure)) = folded(&[event]).pop() else {
            panic!("the event fails");
        };
        assert_eq!(failure.class, Class::Overloaded);
        assert!(failure.message.contains("server_error: try later"));
    }
    for event in [
        json!({ "type": "error" }),
        json!({ "type": "error", "error": {} }),
    ] {
        let Some(Event::Failed(failure)) = folded(&[event]).pop() else {
            panic!("the event fails");
        };
        assert_eq!(failure.class, Class::Provider);
    }
}

#[test]
fn a_stream_cut_short_is_dropped() {
    let stream = text_stream();
    let events = folded(&stream[..4]);
    let Some(Event::Failed(failure)) = events.last() else {
        panic!("a cut stream fails");
    };
    assert_eq!(failure.class, Class::Dropped);
}

#[test]
fn a_request_goes_out_under_the_codex_surfaces_rules() {
    let request = Request {
        model: MODEL.into(),
        max_tokens: 1024,
        thinking: Some(Thinking::High),
        system: vec!["You keep notes.".into()],
        tools: vec![Tool {
            name: "files_read".into(),
            description: "Read a file.".into(),
            schema: json!({ "type": "object" }),
        }],
        server_tools: Vec::new(),
        messages: vec![
            Message::User {
                blocks: vec![UserBlock::Text { text: "hi".into() }],
            },
            Message::Assistant {
                lane: Lane::of("anthropic", "claude"),
                blocks: vec![
                    Block::Reasoning {
                        text: "thought".into(),
                        sealed: Some("sig".into()),
                    },
                    Block::ToolUse {
                        id: "call_1".into(),
                        name: "files_read".into(),
                        input: "{\"path\":\"/a\"}".into(),
                    },
                ],
            },
            Message::User {
                blocks: vec![UserBlock::Result {
                    call: "call_1".into(),
                    failed: false,
                    content: vec![Shown::Text {
                        text: "read".into(),
                    }],
                }],
            },
        ],
        cache_key: Some("thread-7".into()),
        ..Request::default()
    };
    let body = codex::body(&request);
    assert_eq!(body["instructions"], codex::INSTRUCTIONS);
    assert_eq!(body["input"][0]["content"][0]["text"], "You keep notes.");
    assert_eq!(
        (body["store"].clone(), body["stream"].clone()),
        (json!(false), json!(true))
    );
    assert!(body.get("max_output_tokens").is_none());
    assert_eq!(body["reasoning"]["effort"], "high");
    assert_eq!(body["include"], json!(["reasoning.encrypted_content"]));
    assert_eq!(body["prompt_cache_key"], "thread-7");
    assert_eq!(body["tools"][0]["type"], "function");
    assert_eq!(body["tools"][0]["parameters"], json!({ "type": "object" }));
    let kinds: Vec<Value> = body["input"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| json!([item["type"], item["role"]]))
        .collect();
    let expected = [
        json!(["message", "developer"]),
        json!(["message", "user"]),
        json!(["function_call", null]),
        json!(["function_call_output", null]),
    ];
    assert_eq!(kinds, expected);
    let input = &body["input"];
    assert!(
        !body.to_string().contains("thought") && !body.to_string().contains("sig"),
        "another provider's reasoning never goes out, as words or sealed"
    );
    assert_eq!(input[3]["output"], "read");
}

#[test]
fn each_thinking_level_goes_out_as_openais_effort_of_that_name() {
    for (level, effort) in [
        (Thinking::Off, "minimal"),
        (Thinking::Low, "low"),
        (Thinking::Medium, "medium"),
        (Thinking::High, "high"),
        (Thinking::Xhigh, "xhigh"),
        (Thinking::Max, "max"),
    ] {
        let request = Request {
            model: MODEL.into(),
            thinking: Some(level),
            ..Request::default()
        };
        assert_eq!(codex::body(&request)["reasoning"]["effort"], effort);
    }
}

#[test]
fn a_keyed_request_names_its_key_in_each_header_the_codex_cli_sends_for_its_session() {
    let keyed = Request {
        model: MODEL.into(),
        cache_key: Some("979".into()),
        ..Request::default()
    };
    let unkeyed = Request {
        model: MODEL.into(),
        ..Request::default()
    };
    let named = |headers: Vec<(String, String)>, name: &str| -> Option<String> {
        headers
            .into_iter()
            .find(|(header, _)| header == name)
            .map(|(_, value)| value)
    };
    for name in ["session-id", "thread-id", "x-client-request-id"] {
        assert_eq!(
            named(codex::headers(&keyed), name).as_deref(),
            Some("979"),
            "{name}"
        );
        assert_eq!(named(codex::headers(&unkeyed), name), None, "{name}");
    }
    assert_eq!(
        named(codex::headers(&keyed), "openai-beta").as_deref(),
        Some("responses=experimental")
    );
    assert_eq!(
        named(codex::headers(&unkeyed), "version").as_deref(),
        Some(codex::CLIENT_VERSION)
    );
}

#[test]
fn a_refusal_reads_as_the_class_harness_acts_on() {
    let headers = [("retry-after".to_owned(), "30".to_owned())];
    let limited = codex::refused(429, &headers, br#"{"detail":"Usage limit reached"}"#, 1000);
    assert_eq!((limited.class, limited.reset), (Class::Limited, Some(1030)));
    assert_eq!(
        limited.message,
        "the model answered 429: Usage limit reached"
    );
    let overflow = br#"{"error":{"code":"context_length_exceeded","message":"too long"}}"#;
    assert_eq!(codex::refused(400, &[], overflow, 0).class, Class::Overflow);
    assert_eq!(codex::refused(400, &[], b"{}", 0).class, Class::Provider);
    let words =
        br#"{"error":{"type":"invalid_request_error","param":"input[3].output","message":"no"}}"#;
    assert_eq!(codex::refused(400, &[], words, 0).class, Class::Refused);
    let model = br#"{"error":{"type":"invalid_request_error","param":"model","message":"no"}}"#;
    assert_eq!(codex::refused(400, &[], model, 0).class, Class::Provider);
    let reached = br#"{"error":{"type":"usage_limit_reached","message":"limit","resets_at":5000}}"#;
    let reached = codex::refused(429, &headers, reached, 1000);
    assert_eq!((reached.class, reached.reset), (Class::Limited, Some(5000)));
}

#[test]
fn a_place_a_plan_leaves_empty_is_no_limit() {
    let empty = [
        ("x-codex-primary-used-percent", "11"),
        ("x-codex-primary-window-minutes", "10080"),
        ("x-codex-secondary-used-percent", "0"),
    ];
    let zeros = [
        ("x-codex-secondary-window-minutes", "0"),
        ("x-codex-secondary-reset-at", "0"),
    ];
    let names = |told: &[(&str, &str)]| -> Vec<String> {
        let headers: Vec<(String, String)> = told
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        let windows = codex::limits(&headers).into_iter();
        windows.map(|window| window.name).collect()
    };
    assert_eq!(names(&empty), ["seven_day"]);
    assert_eq!(names(&[&empty[..], &zeros[..]].concat()), ["seven_day"]);
    let unused = [("x-codex-secondary-window-minutes", "300")];
    assert_eq!(
        names(&[&empty[..], &unused[..]].concat()),
        ["seven_day", "five_hour"]
    );
}

#[test]
fn a_codex_answer_keeps_every_window_and_its_429_names_the_full_one() {
    let headers: Vec<(String, String)> = [
        ("x-codex-primary-used-percent", "100"),
        ("x-codex-primary-window-minutes", "300"),
        ("x-codex-primary-reset-at", "4000"),
        ("x-codex-secondary-used-percent", "20"),
        ("x-codex-secondary-window-minutes", "10080"),
        ("x-codex-secondary-reset-at", "9000"),
        ("x-codex-spark-primary-used-percent", "7"),
        ("retry-after", "30"),
    ]
    .iter()
    .map(|(name, value)| (name.to_string(), value.to_string()))
    .collect();
    let windows = codex::limits(&headers);
    let named: Vec<&str> = windows.iter().map(|window| window.name.as_str()).collect();
    assert_eq!(named, ["five_hour", "seven_day", "codex-spark/primary"]);
    let limited = codex::refused(429, &headers, br#"{"detail":"Usage limit reached"}"#, 1000);
    assert_eq!(limited.limit.as_deref(), Some("five_hour"));
    assert_eq!(limited.reset, Some(4000));
}

#[test]
fn a_refusal_streams_its_words_and_ends_the_turn_refused() {
    let opened = json!({ "type": "message", "id": "msg_1", "role": "assistant", "status": "in_progress", "content": [] });
    let refused = json!({
        "type": "message", "id": "msg_1", "role": "assistant", "status": "completed",
        "content": [{ "type": "refusal", "refusal": "I can't help with that." }],
    });
    let delta = |text: &str| json!({ "type": "response.refusal.delta", "output_index": 0, "content_index": 0, "item_id": "msg_1", "delta": text });
    let streamed = vec![
        created(),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": opened.clone() }),
        json!({ "type": "response.content_part.added", "output_index": 0, "content_index": 0, "item_id": "msg_1", "part": { "type": "refusal", "refusal": "" } }),
        delta("I can't"),
        delta(" help with that."),
        json!({ "type": "response.refusal.done", "output_index": 0, "content_index": 0, "item_id": "msg_1", "refusal": "I can't help with that." }),
        json!({ "type": "response.output_item.done", "output_index": 0, "item": refused.clone() }),
        completed(json!([refused.clone()]), usage(10, 0, 5)),
    ];
    let events = folded(&streamed);
    let pieces: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::Delta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(pieces, ["I can't", " help with that."]);
    let Some(Event::Reply(reply)) = events.last() else {
        panic!("a reply: {events:?}");
    };
    assert_eq!(reply.stop, Stop::Refusal);
    assert_eq!(reply.said, [text("I can't help with that.")]);
    let whole_only = vec![
        created(),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": opened }),
        json!({ "type": "response.output_item.done", "output_index": 0, "item": refused.clone() }),
        completed(json!([refused]), usage(10, 0, 5)),
    ];
    let Some(Event::Reply(reply)) = folded(&whole_only).pop() else {
        panic!("a reply");
    };
    assert_eq!(reply.stop, Stop::Refusal);
}

#[test]
fn reasoning_keeps_its_encrypted_item_and_goes_back_whole_to_the_same_model() {
    let done = json!({
        "type": "reasoning", "id": "rs_1", "encrypted_content": "gAAAA-sealed",
        "summary": [{ "type": "summary_text", "text": "Plan." }],
    });
    let stream = vec![
        created(),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": { "type": "reasoning", "id": "rs_1", "summary": [] } }),
        json!({ "type": "response.output_item.done", "output_index": 0, "item": done.clone() }),
        json!({ "type": "response.output_item.added", "output_index": 1, "item": call_item("") }),
        json!({ "type": "response.output_item.done", "output_index": 1, "item": call_item("{}") }),
        completed(json!([done.clone(), call_item("{}")]), usage(10, 0, 5)),
    ];
    let Some(Event::Reply(reply)) = folded(&stream).pop() else {
        panic!("a reply");
    };
    let Block::Reasoning { text, sealed } = &reply.said[0] else {
        panic!("reasoning first: {:?}", reply.said);
    };
    assert_eq!(text, "Plan.");
    let sealed: Value = serde_json::from_str(sealed.as_deref().unwrap()).unwrap();
    assert_eq!(sealed, done);
    let lane = Lane {
        service: Some("zk-codex".into()),
        account: Some("codex-a".into()),
        ..reply.lane.clone()
    };
    let request = |model: &str, target: Target| Request {
        model: model.into(),
        max_tokens: 1024,
        messages: vec![Message::Assistant {
            lane: lane.clone(),
            blocks: reply.said.clone(),
        }],
        target,
        ..Request::default()
    };
    let pinned = Target::Pinned {
        service: "zk-codex".into(),
        account: "codex-a".into(),
    };
    let same = codex::body(&request(MODEL, pinned));
    assert_eq!(same["input"][0], done);
    assert_eq!(same["input"][1]["type"], "function_call");
}

#[test]
fn the_codex_windows_read_with_their_share_and_reset() {
    let headers: Vec<(String, String)> = [
        ("x-codex-primary-used-percent", "12.5"),
        ("x-codex-primary-window-minutes", "300"),
        ("x-codex-primary-reset-at", "1792524600"),
        ("x-codex-secondary-used-percent", "100"),
        ("x-codex-secondary-window-minutes", "10080"),
        ("x-codex-secondary-reset-at", "1793084311"),
        ("x-codex-other-primary-used-percent", "7"),
        ("x-codex-other-primary-window-minutes", "90"),
        ("x-codex-other-primary-reset-at", "1792520000"),
    ]
    .iter()
    .map(|(name, value)| (name.to_string(), value.to_string()))
    .collect();
    let window = |name: &str, used: u64, reset: u64| Window {
        name: name.into(),
        used,
        reset,
    };
    let expected = vec![
        window("five_hour", 125_000, 1_792_524_600_000),
        window("seven_day", 1_000_000, 1_793_084_311_000),
        window("codex-other/90_minutes", 70_000, 1_792_520_000_000),
    ];
    assert_eq!(codex::limits(&headers), expected);
}

#[test]
fn a_refusal_that_is_no_json_names_its_page() {
    let page = b"<!DOCTYPE html>\n<html><head>\n<title>Just a\n  moment...</title></head><body>challenge</body></html>";
    let failure = codex::refused(403, &[], page, 0);
    assert_eq!(failure.message, "the model answered 403: Just a moment...");
    let plain = codex::refused(502, &[], b"\n  upstream connect error\nmore", 0);
    assert_eq!(plain.message, "the model answered 502");
    let long = format!("<html><body>{}</body></html>", "x".repeat(1 << 20));
    let long = codex::refused(403, &[], long.as_bytes(), 0);
    assert_eq!(long.message, "the model answered 403");
    assert_eq!(
        codex::refused(403, &[], b"", 0).message,
        "the model answered 403"
    );
    assert_eq!(
        codex::refused(403, &[], b"{}", 0).message,
        "the model answered 403"
    );
}

#[test]
fn a_refusal_in_another_json_shape_reads_its_words_or_names_its_keys() {
    let refused = |body: &str| codex::refused(403, &[], body.as_bytes(), 0).message;
    assert_eq!(
        refused(r#"{"error":"forbidden"}"#),
        "the model answered 403: forbidden"
    );
    assert_eq!(
        refused(r#"{"message":"not allowed here"}"#),
        "the model answered 403: not allowed here"
    );
    assert_eq!(
        refused(r#"{"detail":{"code":"x"},"status":403}"#),
        "the model answered 403 in JSON of keys detail, status"
    );
    assert_eq!(
        refused(r#"{"error":{"code":"blocked","message":"no"}}"#),
        "the model answered 403, blocked: no"
    );
    assert_eq!(
        refused(r#"{"error":{"code":"blocked"}}"#),
        "the model answered 403, blocked"
    );
    assert_eq!(refused("{}"), "the model answered 403");
    assert_eq!(refused("[1,2]"), "the model answered 403");
}

#[test]
fn calls_whose_arguments_come_only_whole_stream_them_before_each_ends() {
    let call = |n: u64, call: &str, path: &str, arguments: &str| {
        json!({
            "type": "function_call", "id": format!("fc_{n}"), "call_id": call, "name": "files_read",
            "arguments": arguments.replace("PATH", path), "status": "completed",
        })
    };
    let both = [
        (
            "call_ca2730a7fcd64d959188234363d81508",
            "/shared/notes/hello.txt",
        ),
        (
            "call_921ad19d7621476c9b70559fad54b4bd",
            "/shared/notes/world.txt",
        ),
    ];
    let mut stream = vec![created()];
    for (n, (id, path)) in both.iter().enumerate() {
        let n = n as u64;
        let whole = call(n, id, path, r#"{"path": "PATH"}"#);
        stream.push(json!({ "type": "response.output_item.added", "output_index": n, "item": call(n, id, path, "") }));
        stream.push(json!({
            "type": "response.function_call_arguments.done", "output_index": n,
            "item_id": format!("fc_{n}"), "arguments": whole["arguments"],
        }));
        stream
            .push(json!({ "type": "response.output_item.done", "output_index": n, "item": whole }));
    }
    let output: Vec<Value> = (0..2)
        .map(|n| {
            call(
                n,
                both[n as usize].0,
                both[n as usize].1,
                r#"{"path": "PATH"}"#,
            )
        })
        .collect();
    stream.push(completed(json!(output), usage(121, 0, 59)));

    let mut streamed = vec![String::new(); 2];
    let mut ended = Vec::new();
    let mut said = Vec::new();
    for event in folded(&stream) {
        match event {
            Event::Delta { index, text } => streamed[index as usize].push_str(&text),
            Event::End { index } => ended.push((index, streamed[index as usize].clone())),
            Event::Reply(reply) => said = reply.said,
            _ => {}
        }
    }
    let inputs: Vec<String> = said
        .iter()
        .filter_map(|block| match block {
            Block::ToolUse { input, .. } => Some(input.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        inputs,
        [
            r#"{"path": "/shared/notes/hello.txt"}"#,
            r#"{"path": "/shared/notes/world.txt"}"#
        ]
    );
    assert_eq!(
        ended,
        [(0, inputs[0].clone()), (1, inputs[1].clone())],
        "each call's arguments are streamed whole before its block ends, as the reply says them"
    );
}

#[test]
fn text_streamed_in_full_gets_nothing_more_at_its_end() {
    let stream = [
        created(),
        json!({ "type": "response.output_item.added", "output_index": 0, "item": message_item("") }),
        json!({ "type": "response.output_text.delta", "output_index": 0, "delta": "Hel" }),
        json!({ "type": "response.output_text.delta", "output_index": 0, "delta": "lo" }),
        json!({ "type": "response.output_item.done", "output_index": 0, "item": message_item("Hello") }),
        completed(json!([message_item("Hello")]), usage(1, 0, 1)),
    ];
    let deltas: Vec<String> = folded(&stream)
        .into_iter()
        .filter_map(|event| match event {
            Event::Delta { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, ["Hel", "lo"]);
}

fn account(signed_in: bool) -> Account {
    Account {
        base: "https://chatgpt.com/backend-api/codex".into(),
        signed_in,
    }
}

fn hello() -> Request {
    Request {
        model: MODEL.into(),
        max_tokens: 1024,
        messages: vec![Message::User {
            blocks: vec![UserBlock::Text {
                text: "hello".into(),
            }],
        }],
        ..Request::default()
    }
}

fn call(ask: Ask) -> Call {
    match OpenAi.write(ask, account(true), hello()) {
        Ok(Said::Call(call)) => call,
        Ok(Said::Known(_)) => panic!("nothing is known of it unasked"),
        Err(failure) => panic!("it can be asked: {}", failure.message),
    }
}

fn read(ask: Ask, status: u16, body: &[u8]) -> Told {
    OpenAi.read(Answer {
        ask,
        account: account(true),
        status,
        headers: Vec::new(),
        body: body.to_vec(),
        now: 0,
    })
}

#[test]
fn each_ask_goes_to_its_place_on_the_accounts_own_server() {
    let version = ("version".to_owned(), codex::CLIENT_VERSION.to_owned());
    for ask in [Ask::Turn, Ask::Summary] {
        let call = call(ask);
        let place = (call.method, call.path, call.streams);
        let responses = Path::OfBase("/responses".into());
        assert_eq!(place, (Method::Post, responses, true));
        assert!(call.headers.contains(&version));
    }
    let listed = call(Ask::Models);
    let path = format!("/models?client_version={}", codex::CLIENT_VERSION);
    assert_eq!(listed.path, Path::OfBase(path));
    assert_eq!(listed.headers, [version]);
    for ask in [Ask::Usage, Ask::Login] {
        let usage = Path::OfServer("/backend-api/wham/usage".into());
        assert_eq!(call(ask.clone()).path, usage);
        assert!(OpenAi.write(ask, account(false), hello()).is_err());
    }
}

#[test]
fn a_model_is_known_without_asking() {
    let ask = Ask::Model { name: "m".into() };
    let Ok(Said::Known(Told::Model(known))) = OpenAi.write(ask, account(true), hello()) else {
        panic!("OpenAI is not asked");
    };
    let known: model_wire::Model = serde_json::from_slice(&known).unwrap();
    assert_eq!((known.provider.as_str(), known.window), ("openai", None));
}

fn listed(told: Told) -> Value {
    let Told::Models(models) = told else {
        panic!("a list of models: {told:?}");
    };
    let models = models.iter().map(|model| serde_json::from_slice(model));
    Value::Array(models.collect::<Result<_, _>>().unwrap())
}

#[test]
fn its_models_are_listed_as_openai_ranks_them_without_those_it_hides() {
    let ranked = json!({ "models": [
        { "slug": "gpt-z", "visibility": "list" },
        { "slug": "gpt-y", "display_name": "GPT Y", "visibility": "list", "priority": 3 },
        { "slug": "hidden", "visibility": "hide", "priority": 0 },
        { "slug": "gpt-x", "display_name": "GPT X", "visibility": "list", "priority": 1 },
    ]});
    let ranked = read(Ask::Models, 200, ranked.to_string().as_bytes());
    let expected = json!([
        { "id": "gpt-x", "name": "GPT X", "priority": 1 },
        { "id": "gpt-y", "name": "GPT Y", "priority": 3 },
        { "id": "gpt-z", "name": "gpt-z" },
    ]);
    assert_eq!(listed(ranked), expected);
    let by_key = read(Ask::Models, 200, br#"{"data":[{"id":"gpt-y"}]}"#);
    assert_eq!(listed(by_key), json!([{ "id": "gpt-y", "name": "gpt-y" }]));
    let unread = read(Ask::Models, 200, b"not json");
    assert!(matches!(unread, Told::Failed(_)), "{unread:?}");
}

#[test]
fn a_login_says_its_limits_and_whose_it_is() {
    let usage = json!({
        "email": "mina@example.org",
        "rate_limit": {
            "primary_window": { "used_percent": 12, "limit_window_seconds": 18_000, "reset_at": 1_792_524_600 },
        },
        "additional_rate_limits": [{
            "name": "spark",
            "rate_limit": { "primary_window": { "used_percent": 7, "limit_window_seconds": 604_800, "reset_at": 9 } },
        }],
    });
    let usage = usage.to_string();
    let Told::Usage(windows) = read(Ask::Usage, 200, usage.as_bytes()) else {
        panic!("the login's limits");
    };
    let own = Window {
        name: "five_hour".into(),
        used: 120_000,
        reset: 1_792_524_600_000,
    };
    assert!(windows.contains(&own), "{windows:?}");
    assert_eq!(windows.len(), 2);
    let login = Told::Login("mina@example.org".into());
    assert_eq!(read(Ask::Login, 200, usage.as_bytes()), login);
}

#[test]
fn only_a_refused_key_or_login_says_the_account_was_refused() {
    let refused = read(Ask::Turn, 401, b"{}");
    assert!(matches!(refused, Told::Refused(_)), "{refused:?}");
    let forbidden = read(Ask::Turn, 403, b"{}");
    assert!(matches!(forbidden, Told::Failed(_)), "{forbidden:?}");
}

#[test]
fn a_summary_openai_finished_without_is_refused_and_one_that_failed_on_the_way_is_not() {
    let filtered = json!({ "incomplete_details": { "reason": "content_filter" } });
    let unnamed = json!({ "incomplete_details": null });
    let failed = json!({ "error": { "code": "timed_out", "message": "no" } });
    let ends = [
        ("response.incomplete", filtered, Class::Refused),
        ("response.incomplete", unnamed, Class::Provider),
        ("response.failed", failed, Class::Provider),
    ];
    for (kind, response, class) in ends {
        let event = json!({ "type": kind, "response": response }).to_string();
        let said = Summing::<Fold>::begun(Lane::of(codex::PROVIDER, MODEL)).event(&event);
        let [SummaryEvent::Failed(failure)] = said.as_slice() else {
            panic!("it ends in a failure: {said:?}");
        };
        assert_eq!(failure.class, class, "{event}");
    }
}

#[test]
fn a_summary_counts_what_openai_reported_whole_and_makes_up_nothing() {
    let used = |input, output, cache_read| Usage {
        input,
        output,
        cache_read,
        cache_write: 0,
    };
    let cached = json!({ "input_tokens": 10, "output_tokens": 7, "input_tokens_details": { "cached_tokens": 3 } });
    for (usage, expected) in [
        (json!({}), None),
        (json!({ "output_tokens": 7 }), None),
        (
            json!({ "input_tokens": 0, "output_tokens": 0 }),
            Some(Usage::default()),
        ),
        (cached, Some(used(7, 7, 3))),
    ] {
        let mut fold = Fold::begun(Lane::of(codex::PROVIDER, "requested-alias"));
        assert_eq!(fold.used(), None);
        let done = json!({ "model": "reported-model", "usage": usage });
        let done = json!({ "type": "response.completed", "response": done });
        let said = fold.event(&done.to_string());
        let replied = said
            .iter()
            .any(|event| matches!(event, Event::Reply(reply) if reply.model == "reported-model"));
        assert!(replied, "{said:?}");
        assert_eq!(fold.used(), expected);
    }
}

#[test]
fn a_pdf_goes_as_a_file_and_a_refusal_that_names_one_is_over_the_requests_pictures() {
    let mut asked = hello();
    let pdf = UserBlock::Image {
        media: PDF.into(),
        data: "JVBERi0xLjc=".into(),
    };
    asked.messages = vec![Message::User { blocks: vec![pdf] }];
    let file = json!({
        "type": "input_file",
        "filename": "document.pdf",
        "file_data": "data:application/pdf;base64,JVBERi0xLjc=",
    });
    assert_eq!(codex::body(&asked)["input"][0]["content"][0], file);
    let refused = json!({ "error": {
        "type": "invalid_request_error",
        "code": "invalid_value",
        "message": "Invalid 'input[1].content[1]': 'input_file' is not supported.",
    }});
    let refused = codex::refused(400, &[], refused.to_string().as_bytes(), 0);
    assert_eq!(refused.class, Class::Pictures);
    let streamed = json!({ "type": "response.failed", "response": { "error": {
        "code": "invalid_value",
        "message": "The PDF could not be read.",
    }}});
    let events = Fold::begun(Lane::of(codex::PROVIDER, MODEL)).event(&streamed.to_string());
    let Some(Event::Failed(failure)) = events.last() else {
        panic!("the reply fails: {events:?}");
    };
    assert_eq!(failure.class, Class::Pictures);
}

#[test]
fn a_summary_begun_as_the_bare_turn_still_finishes_without_inventing_counts() {
    let events = lines(&text_stream());
    let mut turn = Fold::begun(Lane::of(codex::PROVIDER, MODEL));
    for event in &events[..3] {
        turn.event(event);
    }
    let state = serde_json::to_value(&turn).unwrap();
    assert_eq!(state["events"], 3);
    assert_eq!(state["streamed"]["0"], "Hello");
    assert!(state.get("summary").is_none());
    let bytes = serde_json::to_vec(&state).unwrap();
    let mut summary: Summing<Fold> = serde_json::from_slice(&bytes).unwrap();
    let SummaryEvent::Failed(failure) = summary.clone().cut() else {
        panic!("an unfinished answer")
    };
    assert_eq!(
        failure.message,
        "the model's reply ended after 3 events, before the model finished it"
    );
    let said: Vec<_> = events[3..]
        .iter()
        .flat_map(|line| summary.event(line))
        .collect();
    let [SummaryEvent::Summary(answer)] = said.as_slice() else {
        panic!("a completed summary: {said:?}")
    };
    assert_eq!(answer.text, "Hello, world");
}
