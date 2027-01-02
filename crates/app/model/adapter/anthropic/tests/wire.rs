//! The Anthropic adapter against the streams harness's own Anthropic wire was recorded from: each
//! folds into the reply harness reads today, a request goes out as harness writes it today, and what
//! another model or provider sealed is left out or goes as its words.
use anthropic_messages::{self as anthropic, Ask, Fold, Gather};
use model_adapter_anthropic::ModelAdapterAnthropic as Anthropic;
use model_adapter_trait::events::Fold as _;
use model_adapter_trait::{
    Account, Adapter, Answer, Ask as Asked, Call, Method, Path, Piece, Said, Told, Window,
};
use model_wire::{
    Block, Class, Event, Failure, Lane, Message, PDF, Pictures, Reply, Request, Shown, Stop,
    SummaryEvent, Target, Thinking, Tool, Usage, UserBlock,
};
use serde_json::{Value, json};

const TEXT: &str = include_str!("../../../../harness/src/wire/fixtures/text.jsonl");
const THINKING: &str = include_str!("../../../../harness/src/wire/fixtures/thinking.jsonl");
const TOOL_USE: &str = include_str!("../../../../harness/src/wire/fixtures/tool_use.jsonl");
const ERROR: &str = include_str!("../../../../harness/src/wire/fixtures/error.jsonl");
const SERVER_TOOLS: &str = include_str!("../../../../harness/src/wire/fixtures/server_tools.jsonl");
const CUT_OFF: &str = include_str!("../../../../harness/src/wire/fixtures/cut_off.jsonl");
const MODEL: &str = "claude-sonnet-4-5";
const CHANGED_IN_PLACE: &str = "claude-opus-5-5";

fn folded(fixture: &str) -> Vec<Event> {
    let mut fold = Fold::begun(Lane::of(anthropic::PROVIDER, MODEL));
    let mut events: Vec<Event> = fixture
        .lines()
        .filter(|line| !line.is_empty())
        .flat_map(|line| fold.event(line))
        .collect();
    if !events.iter().any(Event::ends) {
        events.push(fold.cut());
    }
    events
}

fn reply(fixture: &str) -> Reply {
    match folded(fixture).pop() {
        Some(Event::Reply(reply)) => reply,
        other => panic!("the stream ends in a reply: {other:?}"),
    }
}

fn lane() -> Lane {
    Lane::of(anthropic::PROVIDER, MODEL)
}

fn of_the_account(lane: Lane) -> Lane {
    Lane {
        service: Some("models".into()),
        account: Some("claude-a".into()),
        ..lane
    }
}

fn the_account() -> Target {
    Target::Pinned {
        service: "models".into(),
        account: "claude-a".into(),
    }
}

fn usage(output: u64) -> Usage {
    Usage {
        input: 10,
        output,
        cache_read: 0,
        cache_write: 0,
    }
}

fn call(ask: Asked, signed_in: bool, request: &Request) -> Call {
    let account = Account {
        base: "https://api.anthropic.com".into(),
        signed_in,
    };
    match Anthropic.write(ask, account, request.clone()) {
        Ok(Said::Call(call)) => call,
        Ok(Said::Known(_)) => panic!("nothing is known of it unasked"),
        Err(failure) => panic!("it can be asked: {}", failure.message),
    }
}

fn beta(call: &Call) -> Option<&str> {
    let named = call
        .headers
        .iter()
        .find(|(name, _)| name == "anthropic-beta");
    named.map(|(_, value)| value.as_str())
}

fn sent(call: &Call) -> Value {
    serde_json::from_slice(&call.body).unwrap()
}

fn text(text: &str) -> Block {
    Block::Text {
        text: text.into(),
        citations: Vec::new(),
    }
}

#[test]
fn a_text_reply_streams_its_pieces_and_ends_in_the_whole_turn() {
    let events = folded(TEXT);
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
        lane: lane(),
        said: vec![text("Hello, world")],
        stop: Stop::EndTurn,
        usage: usage(5),
        prompt: Some(10),
        context: None,
        stop_details: None,
    };
    assert_eq!(reply(TEXT), whole);
}

#[test]
fn a_reply_that_ran_server_tools_names_the_context_its_last_pass_left() {
    let delta = json!({
        "type": "message_delta",
        "delta": { "stop_reason": "end_turn", "stop_sequence": null },
        "usage": {
            "input_tokens": 21006,
            "output_tokens": 316,
            "iterations": [
                { "type": "message", "input_tokens": 2824, "output_tokens": 104 },
                {
                    "type": "message",
                    "input_tokens": 18182,
                    "output_tokens": 212,
                    "cache_read_input_tokens": 0,
                    "cache_creation_input_tokens": 0
                }
            ]
        }
    });
    let last = TEXT.lines().nth(6).unwrap();
    let fixture = TEXT.replace(last, &delta.to_string());
    let reply = reply(&fixture);
    assert_eq!(reply.context, Some(18182 + 212));
    assert_eq!(
        (reply.usage.input, reply.usage.output),
        (21006, 316),
        "usage stays what the reply cost"
    );
}

#[test]
fn thinking_keeps_its_signature_in_the_reply_and_never_streams_it() {
    let events = folded(THINKING);
    let opened = Block::Reasoning {
        text: String::new(),
        sealed: None,
    };
    assert_eq!(
        events[0],
        Event::Block {
            index: 0,
            block: opened
        }
    );
    let streamed = serde_json::to_string(&events[..events.len() - 1]).unwrap();
    assert!(!streamed.contains("sig1"), "{streamed}");
    let thought = Block::Reasoning {
        text: "let me check".into(),
        sealed: Some("sig1".into()),
    };
    assert_eq!(reply(THINKING).said, [thought, text("ok")]);
}

#[test]
fn a_tool_calls_input_streams_in_pieces_and_ends_whole() {
    let events = folded(TOOL_USE);
    let pieces: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            Event::Delta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(pieces, ["{\"asset\":", "\"USDC\"}"]);
    let reply = reply(TOOL_USE);
    assert_eq!(reply.stop, Stop::ToolUse);
    let call = Block::ToolUse {
        id: "toolu_1".into(),
        name: "get_balance".into(),
        input: json!({ "asset": "USDC" }).to_string(),
    };
    assert_eq!(reply.said, [call]);
}

#[test]
fn a_call_cut_off_keeps_its_input_as_written() {
    let reply = reply(CUT_OFF);
    assert_eq!(reply.stop, Stop::MaxTokens);
    let [Block::ToolUse { input, .. }] = &reply.said[..] else {
        panic!("one call: {:?}", reply.said);
    };
    assert!(input.ends_with("pub fn "), "{input}");
    assert!(serde_json::from_str::<Value>(input).is_err());
}

#[test]
fn searches_fetches_and_citations_come_back_sealed() {
    let said = reply(SERVER_TOOLS).said;
    let [
        Block::ServerToolUse { name, input, .. },
        Block::ServerToolResult { sealed },
        Block::ServerToolUse { .. },
        Block::ServerToolResult { .. },
        Block::Text { text, citations },
    ] = &said[..]
    else {
        panic!("a search, a fetch and cited text: {said:?}");
    };
    assert_eq!(
        (name.as_str(), input.as_str()),
        ("web_search", r#"{"query":"ducktape"}"#)
    );
    let result: Value = serde_json::from_str(sealed).unwrap();
    assert_eq!(result["type"], "web_search_tool_result");
    assert_eq!(text, "Ducktape is a network.");
    let citation: Value = serde_json::from_str(&citations[0]).unwrap();
    assert_eq!(citation["encrypted_index"], "Eo8BCioIAhgB");
}

#[test]
fn an_error_part_way_fails_the_stream_as_overloaded() {
    let failed = Failure::new(
        Class::Overloaded,
        "the model's reply failed as it streamed, overloaded_error: Overloaded",
    );
    assert_eq!(folded(ERROR).pop(), Some(Event::Failed(failed)));
}

#[test]
fn a_stream_that_ends_before_message_stop_is_dropped() {
    let mut fold = Fold::begun(Lane::of(anthropic::PROVIDER, MODEL));
    for line in TEXT.lines().take(5) {
        fold.event(line);
    }
    let Event::Failed(failure) = fold.cut() else {
        panic!("an unfinished stream fails");
    };
    assert_eq!(failure.class, Class::Dropped);
    assert_eq!(
        failure.message,
        "the model's reply ended after 5 events, before the model finished it"
    );
}

#[test]
fn a_delta_for_a_block_not_forming_breaks_the_stream() {
    let delta = json!({
        "type": "content_block_delta",
        "index": 3,
        "delta": { "type": "text_delta", "text": "x" },
    });
    let mut fold = Fold::begun(Lane::of(anthropic::PROVIDER, MODEL));
    let events = fold.event(&delta.to_string());
    let broke = "a text_delta for block 3, which is not the block forming";
    assert_eq!(events, [Event::Failed(Failure::new(Class::Wire, broke))]);
}

#[test]
fn an_overflow_mid_reply_fails_as_overflow() {
    let lines = [
        json!({ "type": "message_start", "message": { "model": MODEL, "usage": {} } }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "model_context_window_exceeded" }, "usage": {} }),
        json!({ "type": "message_stop" }),
    ];
    let mut fold = Fold::begun(Lane::of(anthropic::PROVIDER, MODEL));
    let events: Vec<Event> = lines
        .iter()
        .flat_map(|line| fold.event(&line.to_string()))
        .collect();
    let [Event::Failed(failure)] = &events[..] else {
        panic!("overflow: {events:?}");
    };
    assert_eq!(failure.class, Class::Overflow);
}

#[test]
fn only_the_last_two_nonblank_system_blocks_hold_breakpoints() {
    let mut asked = request(vec![user()]);
    asked.system = ["Opening", "Manual", "Programs", " ", "Conversation", "\n"]
        .map(String::from)
        .into();
    for ask in [Ask::Turn, Ask::Summary] {
        let sent = anthropic::body(&asked, ask);
        let blocks = sent["system"].as_array().unwrap();
        let marked: Vec<_> = blocks
            .iter()
            .filter(|block| block.get("cache_control").is_some())
            .map(|block| block["text"].as_str().unwrap())
            .collect();
        assert_eq!(marked, ["Programs", "Conversation"]);
    }
}

#[test]
fn a_summary_asks_for_the_same_prompt_its_turn_cached() {
    let asked = request(vec![assistant(lane(), said()), user()]);
    let turn = anthropic::body(&asked, Ask::Turn);
    let mut summary = anthropic::body(&asked, Ask::Summary);
    let compaction = summary.as_object_mut().unwrap().remove("compaction");
    assert_eq!(compaction, Some(json!({ "type": "summarize" })));
    assert_eq!(summary, turn);
}

fn tool(name: &str, description: &str) -> Tool {
    Tool {
        name: name.into(),
        description: description.into(),
        schema: json!({ "type": "object" }),
    }
}

#[test]
fn changed_tools_are_told_after_the_message_they_came_with_and_the_first_list_stays() {
    let mut told = user();
    let Message::User { blocks } = &mut told else {
        panic!("a user message");
    };
    blocks.push(UserBlock::Tools {
        defined: vec![tool("files_read", "Read a file whole.")],
        withdrawn: vec!["files_list".into()],
    });
    let mut plain = request(vec![user(), assistant(lane(), vec![text("ok")]), user()]);
    plain.model = CHANGED_IN_PLACE.into();
    let mut asked = plain.clone();
    asked.messages[0] = told;
    let before = call(Asked::Turn, false, &plain);
    assert_eq!(beta(&before), None);
    let before = sent(&before);
    let after = call(Asked::Turn, false, &asked);
    assert_eq!(beta(&after), Some(anthropic::TOOL_CHANGES_BETA));
    let after = sent(&after);
    assert_eq!(after["tools"], before["tools"]);
    let mut messages = after["messages"].as_array().unwrap().clone();
    let changes = messages.remove(1);
    assert_eq!(json!(messages), before["messages"]);
    let definition = json!({
        "name": "files_read",
        "description": "Read a file whole.",
        "input_schema": { "type": "object" },
        "eager_input_streaming": true,
    });
    assert_eq!(
        changes,
        json!({
            "role": "system",
            "content": [
                { "type": "tool_removal", "tool": { "type": "tool_reference", "name": "files_list" } },
                { "type": "tool_addition", "tool": { "type": "tool_definition", "definition": definition } },
            ],
        })
    );
}

#[test]
fn a_model_takes_tool_changes_from_the_version_its_family_first_did() {
    for (model, takes) in [
        ("claude-opus-5-6", true),
        ("claude-opus-4-8-20260701", true),
        ("claude-opus-4-7", false),
        ("claude-opus-4-20250514", false),
        ("claude-fable-5-2", true),
        ("claude-mythos-5", true),
        ("claude-mythos-preview", false),
        ("claude-sonnet-5-5", true),
        ("claude-sonnet-5", false),
        ("claude-haiku-4-5-20251001", false),
        ("gpt-x", false),
    ] {
        assert_eq!(anthropic::takes_tool_changes(model), takes, "{model}");
    }
}

fn request(messages: Vec<Message>) -> Request {
    Request {
        model: MODEL.into(),
        max_tokens: 1024,
        thinking: Some(Thinking::High),
        system: vec!["You keep notes.".into(), "You are tech.".into()],
        tools: vec![Tool {
            name: "files_read".into(),
            description: "Read a file.".into(),
            schema: json!({ "type": "object" }),
        }],
        server_tools: Vec::new(),
        messages,
        target: the_account(),
        ..Request::default()
    }
}

fn assistant(lane: Lane, blocks: Vec<Block>) -> Message {
    let lane = of_the_account(lane);
    Message::Assistant { lane, blocks }
}

fn said() -> Vec<Block> {
    vec![
        Block::Reasoning {
            text: "let me check".into(),
            sealed: Some("sig1".into()),
        },
        Block::Redacted {
            sealed: "opaque".into(),
        },
        Block::ServerToolUse {
            id: "srvtoolu_1".into(),
            name: "web_search".into(),
            input: r#"{"query":"x"}"#.into(),
        },
        Block::ServerToolResult {
            sealed: json!({ "type": "web_search_tool_result", "tool_use_id": "srvtoolu_1" })
                .to_string(),
        },
        Block::Text {
            text: "cited".into(),
            citations: vec![json!({ "encrypted_index": "e" }).to_string()],
        },
        Block::ToolUse {
            id: "toolu_1".into(),
            name: "files_read".into(),
            input: r#"{"path":"/a"}"#.into(),
        },
    ]
}

fn user() -> Message {
    Message::User {
        blocks: vec![
            UserBlock::Result {
                call: "toolu_1".into(),
                failed: false,
                content: vec![Shown::Text {
                    text: "read".into(),
                }],
            },
            UserBlock::Text {
                text: "next".into(),
            },
        ],
    }
}

#[test]
fn a_turn_goes_out_as_harness_writes_it_today() {
    let body = anthropic::body(&request(vec![assistant(lane(), said()), user()]), Ask::Turn);
    let expected = json!({
        "model": MODEL,
        "max_tokens": 1024,
        "thinking": { "type": "adaptive", "display": "summarized" },
        "output_config": { "effort": "high" },
        "tools": [{
            "name": "files_read",
            "description": "Read a file.",
            "input_schema": { "type": "object" },
            "eager_input_streaming": true,
            "cache_control": { "type": "ephemeral", "ttl": "1h" },
        }],
        "system": [
            { "type": "text", "text": "You keep notes.", "cache_control": { "type": "ephemeral", "ttl": "1h" } },
            { "type": "text", "text": "You are tech.", "cache_control": { "type": "ephemeral", "ttl": "1h" } },
        ],
        "messages": [
            {
                "role": "assistant",
                "content": [
                    { "type": "thinking", "thinking": "let me check", "signature": "sig1" },
                    { "type": "redacted_thinking", "data": "opaque" },
                    { "type": "server_tool_use", "id": "srvtoolu_1", "name": "web_search", "input": { "query": "x" } },
                    { "type": "web_search_tool_result", "tool_use_id": "srvtoolu_1" },
                    { "type": "text", "text": "cited", "citations": [{ "encrypted_index": "e" }] },
                    { "type": "tool_use", "id": "toolu_1", "name": "files_read", "input": { "path": "/a" } },
                ],
            },
            {
                "role": "user",
                "content": [
                    { "type": "tool_result", "tool_use_id": "toolu_1", "is_error": false, "content": "read" },
                    { "type": "text", "text": "next", "cache_control": { "type": "ephemeral", "ttl": "1h" } },
                ],
            },
        ],
        "stream": true,
    });
    assert_eq!(body, expected);
}

fn blank_texts(value: &Value) -> usize {
    match value {
        Value::Array(items) => items.iter().map(blank_texts).sum(),
        Value::Object(fields) => {
            let text = fields.get("text").and_then(Value::as_str);
            let blank = fields.get("type") == Some(&json!("text"))
                && text.is_some_and(|text| text.trim().is_empty());
            usize::from(blank) + fields.values().map(blank_texts).sum::<usize>()
        }
        _ => 0,
    }
}

#[test]
fn a_blank_text_never_goes_out_as_a_text_block() {
    for blank in ["", "\n", " \t\n"] {
        let said = vec![
            text("Ask it in a messenger. "),
            Block::Text {
                text: blank.into(),
                citations: vec![json!({ "encrypted_index": "e" }).to_string()],
            },
            text(blank),
            Block::ToolUse {
                id: "toolu_1".into(),
                name: "files_read".into(),
                input: r#"{"path":"/a"}"#.into(),
            },
        ];
        let picture = Shown::Image {
            media: "image/png".into(),
            data: "AAAA".into(),
        };
        let nothing = Shown::Text { text: blank.into() };
        let heard = Message::User {
            blocks: vec![
                UserBlock::Result {
                    call: "toolu_1".into(),
                    failed: false,
                    content: vec![nothing.clone(), picture.clone()],
                },
                UserBlock::Result {
                    call: "toolu_2".into(),
                    failed: true,
                    content: vec![nothing.clone(), nothing, picture],
                },
                UserBlock::Text { text: blank.into() },
            ],
        };
        let mut asked = request(vec![assistant(lane(), said), heard]);
        asked.system.push(blank.into());
        let body = anthropic::body(&asked, Ask::Turn);
        assert_eq!(blank_texts(&body), 0, "{blank:?} in {body}");
        let content = &body["messages"][0]["content"];
        assert_eq!(content[0]["text"], "Ask it in a messenger. ");
        assert_eq!(content[1]["type"], "tool_use");
    }
}

#[test]
fn a_turn_that_wrote_only_a_blank_line_after_its_thinking_goes_back_as_one_anthropic_takes() {
    let thought = Block::Reasoning {
        text: "let me check".into(),
        sealed: Some("sig1".into()),
    };
    let redacted = Block::Redacted {
        sealed: "opaque".into(),
    };
    let call = Block::ToolUse {
        id: "toolu_1".into(),
        name: "files_read".into(),
        input: "{}".into(),
    };
    let sent = |said: Vec<Block>| {
        let next = Message::User {
            blocks: vec![UserBlock::Text {
                text: "next".into(),
            }],
        };
        let mut sent = sent_turn(vec![assistant(lane(), said), next]);
        sent["messages"][0].take()
    };
    let nothing = json!([{ "type": "text", "text": "(nothing)" }]);
    assert_eq!(sent(vec![text("\n")])["content"], nothing);
    let only_thought = vec![thought.clone(), redacted, text("\n")];
    assert_eq!(sent(only_thought)["content"], nothing);
    let thought_on = vec![text("Done."), thought.clone(), text("\n")];
    assert_eq!(kinds(&sent(thought_on)), ["text"]);
    let called = vec![thought, text("\n"), call];
    assert_eq!(kinds(&sent(called)), ["thinking", "tool_use"]);
}

#[test]
fn what_anthropic_sealed_or_cited_reads_as_words_to_anyone_else() {
    let plain: Vec<_> = said().iter().map(|block| Anthropic.plain(block)).collect();
    let words: Vec<Option<&str>> = plain.iter().map(|plain| plain.words.as_deref()).collect();
    let expected = [
        None,
        None,
        Some("Web search for: x"),
        Some("Search results:"),
        Some("cited"),
        None,
    ];
    assert_eq!(words, expected);
    let answers = plain.iter().filter_map(|plain| plain.answers.as_deref());
    assert_eq!(answers.collect::<Vec<_>>(), ["srvtoolu_1"]);
}

#[test]
fn a_failed_fetch_is_not_a_page() {
    let failed = json!({
        "type":"web_fetch_tool_result", "tool_use_id":"srvtoolu_2",
        "content":{"type":"web_fetch_tool_result_error", "error_code":"url_not_allowed"}
    });
    let block = Block::ServerToolResult {
        sealed: failed.to_string(),
    };
    let plain = Anthropic.plain(&block);
    assert_eq!(
        plain.words.as_deref(),
        Some("The request failed: url_not_allowed")
    );
    assert_eq!(plain.answers.as_deref(), Some("srvtoolu_2"));
}

#[test]
fn a_refusal_reads_as_the_class_harness_acts_on() {
    let error = |kind: &str, message: &str| {
        json!({ "type": "error", "error": { "type": kind, "message": message } }).to_string()
    };
    let classes = [
        (
            400,
            error("invalid_request_error", "prompt is too long: 1 > 0"),
            Class::Overflow,
        ),
        (
            400,
            error("invalid_request_error", "image exceeds 5 MB"),
            Class::Pictures,
        ),
        (
            413,
            error("request_too_large", "too large"),
            Class::Pictures,
        ),
        (400, error("invalid_request_error", "bad"), Class::Provider),
        (
            400,
            error(
                "invalid_request_error",
                "messages.3.content.0: unexpected `tool_use_id` found in `tool_result` blocks",
            ),
            Class::Refused,
        ),
        (
            400,
            error(
                "invalid_request_error",
                "Output blocked by content filtering policy",
            ),
            Class::Refused,
        ),
        (
            400,
            error(
                "invalid_request_error",
                "Your credit balance is too low to access the Anthropic API",
            ),
            Class::Provider,
        ),
        (
            529,
            error("overloaded_error", "Overloaded"),
            Class::Overloaded,
        ),
    ];
    for (status, body, class) in classes {
        let failure = anthropic::refused(status, &[], body.as_bytes(), 0);
        assert_eq!(failure.class, class, "{body}");
    }
    let headers = [("retry-after".to_owned(), "30".to_owned())];
    let limited = anthropic::refused(
        429,
        &headers,
        error("rate_limit_error", "x").as_bytes(),
        1000,
    );
    assert_eq!(
        (limited.class, limited.reset, limited.limit),
        (Class::Limited, Some(1030), None)
    );
    assert_eq!(
        limited.message,
        "the model answered 429, rate_limit_error: x"
    );
}

fn gathered(events: &[Value]) -> Result<model_wire::Summarized, Failure> {
    let mut gather = Gather::begun(Lane::of(anthropic::PROVIDER, MODEL));
    let read = events
        .iter()
        .flat_map(|event| gather.event(&event.to_string()))
        .next();
    match read.unwrap_or_else(|| gather.cut()) {
        SummaryEvent::Summary(summary) => Ok(summary),
        SummaryEvent::Failed(failure) => Err(failure),
        other => panic!("a summary or a failure, not {other:?}"),
    }
}

fn summary_stream(opened: Value, grown: Option<Value>, stop_reason: &str) -> Vec<Value> {
    let mut events = vec![
        json!({ "type": "message_start", "message": { "model": MODEL, "content": [], "usage": { "input_tokens": 110_000, "output_tokens": 1 } } }),
        json!({ "type": "ping" }),
        json!({ "type": "content_block_start", "index": 0, "content_block": opened }),
    ];
    let delta = |delta: Value| json!({ "type": "content_block_delta", "index": 0, "delta": delta });
    events.extend(grown.map(delta));
    events.extend([
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": stop_reason }, "usage": { "output_tokens": 42, "iterations": [{ "type": "compaction", "output_tokens": 42 }] } }),
        json!({ "type": "message_stop" }),
    ]);
    events
}

#[test]
fn a_summary_carried_whole_in_its_block_start_reads_back_as_its_compaction() {
    let opened = json!({ "type": "compaction", "content": "We did things." });
    let summary = gathered(&summary_stream(opened, None, "compaction")).unwrap();
    assert_eq!(summary.text, "We did things.");
    assert_eq!(summary.tokens, 42);
}

#[test]
fn a_summary_that_records_tool_changes_goes_back_as_its_words_beside_the_tools_sent_after_it() {
    let recorded = |changes: Value| {
        let opened = json!({ "type": "compaction", "content": null, "tool_changes": null });
        let grown = json!({
            "type": "compaction_delta",
            "content": "We did things.",
            "signature": "sig",
            "tool_changes": changes,
        });
        gathered(&summary_stream(opened, Some(grown), "compaction")).unwrap()
    };
    let old = json!({ "name": "files_read", "description": "Read.", "input_schema": {} });
    let summary = recorded(json!([
        { "type": "tool_removal", "tool": { "type": "tool_reference", "name": "files_list" } },
        { "type": "tool_addition", "tool": { "type": "tool_definition", "definition": old } },
    ]));
    assert_eq!(summary.text, "We did things.");
    let block = Block::Summary {
        text: summary.text,
        sealed: summary.sealed,
    };
    let mut asked = request(vec![assistant(summary.lane, vec![block]), user()]);
    asked.tools = vec![tool("files_read", "Read a file whole.")];
    let call = call(Asked::Turn, false, &asked);
    assert_eq!(beta(&call), None);
    let body = sent(&call);
    let words = json!([{ "type": "text", "text": "We did things." }]);
    assert_eq!(body["messages"][0]["content"], words);
    assert_eq!(body["tools"][0]["description"], "Read a file whole.");
    let sealed = json!({ "type": "compaction", "content": "We did things.", "signature": "sig" });
    assert_eq!(recorded(json!([])).sealed, Some(sealed.to_string()));
}

#[test]
fn a_summary_cut_off_errored_or_not_summarized_fails_with_its_class() {
    let opened = json!({ "type": "compaction", "content": "We did things." });
    let mut cut = summary_stream(opened, None, "compaction");
    cut.pop();
    assert_eq!(gathered(&cut).unwrap_err().class, Class::Dropped);
    let error = json!({ "type": "overloaded_error", "message": "Overloaded" });
    let overloaded = json!({ "type": "error", "error": error });
    assert_eq!(
        gathered(&[overloaded]).unwrap_err().class,
        Class::Overloaded
    );
    for kind in ["timeout_error", "authentication_error", "permission_error"] {
        let error = json!({ "type": kind, "message": "no" });
        let failed = json!({ "type": "error", "error": error });
        let failure = gathered(&[failed]).unwrap_err();
        assert_eq!(failure.class, Class::Provider, "{kind}");
    }
    let answered = summary_stream(json!({ "type": "text", "text": "hi" }), None, "end_turn");
    assert_eq!(gathered(&answered).unwrap_err().class, Class::Refused);
    let called = summary_stream(json!({ "type": "text", "text": "" }), None, "tool_use");
    assert_eq!(gathered(&called).unwrap_err().class, Class::Dropped);
}

#[test]
fn a_summary_the_model_refused_names_what_the_provider_said_of_it() {
    let opened = json!({ "type": "text", "text": "" });
    let mut refused = summary_stream(opened, None, "refusal");
    let details = json!({ "type": "refusal", "category": "cyber", "explanation": "x" });
    refused[4]["delta"]["stop_details"] = details.clone();
    let failure = gathered(&refused).unwrap_err();
    assert_eq!(failure.class, Class::Refused);
    assert_eq!(
        failure.message,
        format!(
            "the model did not summarize the thread: it stopped with refusal, stop details {details}"
        )
    );
}

#[test]
fn a_streamed_summary_reads_back_its_compaction_block_and_its_words() {
    let opened = json!({ "type": "compaction", "content": null });
    let grown = json!({ "type": "compaction_delta", "content": "We did things." });
    let summary = gathered(&summary_stream(opened, Some(grown), "compaction")).unwrap();
    assert_eq!(summary.lane, lane());
    assert_eq!(summary.text, "We did things.");
    assert_eq!(summary.tokens, 42);
    let usage = summary.usage.map(|usage| (usage.input, usage.output));
    assert_eq!(usage, Some((110_000, 42)));
    let sealed = json!({ "type": "compaction", "content": "We did things." }).to_string();
    assert_eq!(summary.sealed, Some(sealed));
}

#[test]
fn a_turn_after_this_providers_compaction_asks_under_the_compaction_beta() {
    let summary = Message::Assistant {
        lane: of_the_account(lane()),
        blocks: vec![Block::Summary {
            text: "so far".into(),
            sealed: Some(r#"{"type":"compaction","content":"so far"}"#.into()),
        }],
    };
    let hi = Message::User {
        blocks: vec![UserBlock::Text { text: "hi".into() }],
    };
    let request = |messages: Vec<Message>| Request {
        model: MODEL.into(),
        max_tokens: 1024,
        messages,
        target: the_account(),
        ..Request::default()
    };
    let beta = |request: &Request, ask: Asked| {
        let call = call(ask, false, request);
        beta(&call).map(str::to_owned)
    };
    let beta_named = Some(anthropic::COMPACTION_BETA.to_owned());
    let fresh = request(vec![hi.clone()]);
    assert_eq!(beta(&fresh, Asked::Turn), None);
    assert_eq!(beta(&fresh, Asked::Summary), beta_named);
    let summarized = request(vec![summary, hi.clone()]);
    let body = anthropic::body(&summarized, Ask::Turn);
    assert_eq!(body["messages"][0]["content"][0]["type"], "compaction");
    assert_eq!(beta(&summarized, Asked::Turn), beta_named);
    let unsealed = Block::Summary {
        text: "so far".into(),
        sealed: None,
    };
    let foreign = request(vec![assistant(lane(), vec![unsealed]), hi]);
    let body = anthropic::body(&foreign, Ask::Turn);
    assert_eq!(body["messages"][0]["content"][0]["type"], "text");
    assert_eq!(beta(&foreign, Asked::Turn), None);
    let mut both = summarized;
    both.model = CHANGED_IN_PLACE.into();
    let withdrawn = vec!["files_list".into()];
    both.messages.push(Message::User {
        blocks: vec![UserBlock::Tools {
            defined: Vec::new(),
            withdrawn,
        }],
    });
    let betas = [anthropic::COMPACTION_BETA, anthropic::TOOL_CHANGES_BETA].join(",");
    assert_eq!(beta(&both, Asked::Turn), Some(betas));
    assert_eq!(
        anthropic::model_headers(),
        [(
            "anthropic-version".to_owned(),
            anthropic::VERSION.to_owned()
        )]
    );
}

fn in_words() -> Value {
    json!({ "type": "adaptive", "display": "summarized" })
}

#[test]
fn each_thinking_level_goes_out_as_anthropics_effort_of_that_name() {
    for (level, effort) in [
        (Thinking::Low, "low"),
        (Thinking::Medium, "medium"),
        (Thinking::High, "high"),
        (Thinking::Xhigh, "xhigh"),
        (Thinking::Max, "max"),
    ] {
        let mut thinks = request(vec![user()]);
        thinks.thinking = Some(level);
        let body = anthropic::body(&thinks, Ask::Turn);
        assert_eq!(body["thinking"], in_words());
        assert_eq!(body["output_config"], json!({ "effort": effort }));
        assert_eq!(json!(level), effort);
    }
}

#[test]
fn a_model_told_no_level_is_asked_for_its_thinking_in_words_only_where_it_thinks_unasked() {
    for (model, thinks) in [
        ("claude-opus-5-6", true),
        ("claude-sonnet-5", true),
        ("claude-sonnet-5-20260630", true),
        ("claude-haiku-5-5", true),
        ("claude-fable-5-2", true),
        ("claude-opus-4-8", false),
        ("claude-sonnet-4-6", false),
        ("claude-haiku-4-5-20251001", false),
        ("claude-mythos-preview", false),
        ("claude-test", false),
    ] {
        for level in [None, Some(Thinking::Off)] {
            let mut asked = request(vec![user()]);
            asked.model = model.into();
            asked.thinking = level;
            for ask in [Ask::Turn, Ask::Summary] {
                let body = anthropic::body(&asked, ask);
                let expected = thinks.then(in_words);
                assert_eq!(body.get("thinking"), expected.as_ref(), "{model}");
                assert_eq!(body.get("output_config"), None, "{model}");
            }
        }
    }
}

#[test]
fn a_models_record_carries_anthropics_picture_limits() {
    let model = anthropic::model(&json!({ "max_input_tokens": 1000000 }));
    let pictures = Pictures {
        most_base64: 5 * 1024 * 1024,
        most_side: 8000,
    };
    assert_eq!(
        (model.window, model.pictures),
        (Some(1_000_000), Some(pictures))
    );
}

#[test]
fn the_unified_windows_read_with_their_share_and_reset() {
    let headers: Vec<(String, String)> = [
        ("anthropic-ratelimit-unified-5h-utilization", "0.53"),
        ("anthropic-ratelimit-unified-5h-reset", "1792362000"),
        ("anthropic-ratelimit-unified-5h-status", "allowed"),
        ("anthropic-ratelimit-unified-7d-utilization", "0.27"),
        ("anthropic-ratelimit-unified-7d-reset", "1793048400"),
        ("anthropic-ratelimit-unified-1d-utilization", "0.1"),
        ("anthropic-ratelimit-unified-7d_oi-utilization", "0.3"),
        ("anthropic-ratelimit-unified-7d_oi-reset", "1793048400"),
        ("anthropic-ratelimit-unified-7d_sonnet-utilization", "0.2"),
        ("anthropic-ratelimit-unified-status", "allowed_warning"),
        ("anthropic-organization-id", "org-a"),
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
        window("five_hour", 530_000, 1_792_362_000_000),
        window("seven_day", 270_000, 1_793_048_400_000),
        window("unified/1d", 100_000, 0),
        window("seven_day_fable", 300_000, 1_793_048_400_000),
        window("seven_day_sonnet", 200_000, 0),
    ];
    assert_eq!(anthropic::limits(&headers), expected);
}

#[test]
fn a_refusal_that_is_no_json_names_its_page() {
    let page = b"<!DOCTYPE html>\n<html><head>\n<title>Just a\n  moment...</title></head><body>challenge</body></html>";
    let failure = anthropic::refused(403, &[], page, 0);
    assert_eq!(failure.message, "the model answered 403: Just a moment...");
    let plain = anthropic::refused(502, &[], b"\n  upstream connect error\nmore", 0);
    assert_eq!(plain.message, "the model answered 502");
    let long = format!("<html><body>{}</body></html>", "x".repeat(1 << 20));
    let long = anthropic::refused(403, &[], long.as_bytes(), 0);
    assert_eq!(long.message, "the model answered 403");
    assert_eq!(
        anthropic::refused(403, &[], b"", 0).message,
        "the model answered 403"
    );
    assert_eq!(
        anthropic::refused(403, &[], b"{}", 0).message,
        "the model answered 403"
    );
}

fn deferred_fetch() -> Message {
    assistant(
        lane(),
        vec![
            Block::ToolUse {
                id: "toolu_1".into(),
                name: "files_read".into(),
                input: r#"{"path":"/a"}"#.into(),
            },
            Block::ServerToolUse {
                id: "srvtoolu_1".into(),
                name: "web_fetch".into(),
                input: r#"{"url":"https://example.com"}"#.into(),
            },
        ],
    )
}

fn answered(failed: bool, content: Vec<Shown>) -> Message {
    Message::User {
        blocks: vec![UserBlock::Result {
            call: "toolu_1".into(),
            failed,
            content,
        }],
    }
}

fn sent_turn(messages: Vec<Message>) -> Value {
    let asked = request(messages);
    sent(&call(Asked::Turn, false, &asked))
}

fn kinds(message: &Value) -> Vec<&str> {
    let blocks = message["content"].as_array().unwrap();
    blocks
        .iter()
        .filter_map(|block| block["type"].as_str())
        .collect()
}

#[test]
fn the_answer_to_a_turn_whose_server_tool_was_deferred_holds_only_tool_results() {
    let read = vec![Shown::Text {
        text: "read".into(),
    }];
    let answer = Message::User {
        blocks: vec![
            UserBlock::Result {
                call: "toolu_1".into(),
                failed: false,
                content: read,
            },
            UserBlock::Text {
                text: "noted".into(),
            },
        ],
    };
    let sent = sent_turn(vec![deferred_fetch(), answer]);
    let answer = &sent["messages"][1];
    assert_eq!(kinds(answer), ["tool_result"]);
    let result = &answer["content"][0];
    assert_eq!(
        result["content"],
        json!([
            { "type": "text", "text": "read" },
            { "type": "text", "text": "noted" }
        ])
    );
    assert!(result["cache_control"].is_object());
}

#[test]
fn a_failed_result_behind_a_deferred_server_tool_keeps_its_words_and_leaves_its_image_out() {
    let broke = vec![
        Shown::Text {
            text: "broke".into(),
        },
        Shown::Image {
            media: "image/png".into(),
            data: "AAAA".into(),
        },
    ];
    let messages = vec![deferred_fetch(), answered(true, broke)];
    let sent = sent_turn(messages);
    let answer = &sent["messages"][1];
    assert_eq!(kinds(answer), ["tool_result"]);
    let result = &answer["content"][0];
    assert_eq!(result["is_error"], true);
    assert_eq!(kinds(result), ["text", "text"]);
    assert_eq!(result["content"][0]["text"], "broke");
    assert!(result["cache_control"].is_object());
}

#[test]
fn a_failed_results_image_behind_a_deferred_server_tool_stays_a_note_in_its_own_result() {
    let two_calls = assistant(
        lane(),
        vec![
            Block::ToolUse {
                id: "toolu_1".into(),
                name: "files_read".into(),
                input: "{}".into(),
            },
            Block::ToolUse {
                id: "toolu_2".into(),
                name: "files_read".into(),
                input: "{}".into(),
            },
            Block::ServerToolUse {
                id: "srvtoolu_1".into(),
                name: "web_fetch".into(),
                input: "{}".into(),
            },
        ],
    );
    let screenshot = vec![
        Shown::Text {
            text: "broke".into(),
        },
        Shown::Image {
            media: "image/png".into(),
            data: "AAAA".into(),
        },
    ];
    let fine = vec![Shown::Text {
        text: "fine".into(),
    }];
    let results = Message::User {
        blocks: vec![
            UserBlock::Result {
                call: "toolu_1".into(),
                failed: true,
                content: screenshot,
            },
            UserBlock::Result {
                call: "toolu_2".into(),
                failed: false,
                content: fine,
            },
        ],
    };
    let sent = sent_turn(vec![two_calls, results]);
    let answer = &sent["messages"][1];
    assert_eq!(kinds(answer), ["tool_result", "tool_result"]);
    let failed = &answer["content"][0];
    assert_eq!(failed["tool_use_id"], "toolu_1");
    assert_eq!(kinds(failed), ["text", "text"]);
    assert_eq!(failed["content"][0]["text"], "broke");
    let succeeded = &answer["content"][1];
    assert_eq!(succeeded["tool_use_id"], "toolu_2");
    assert_eq!(succeeded["content"], "fine");
}

fn recorded(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let pairs = pairs.iter();
    pairs
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

fn names(windows: &[Window]) -> Vec<&str> {
    windows.iter().map(|window| window.name.as_str()).collect()
}

#[test]
fn every_plans_429_keeps_each_window_and_names_the_one_that_was_hit() {
    let body = r#"{"type":"error","error":{"type":"rate_limit_error","message":"limited"}}"#;
    let pro_or_max = recorded(&[
        ("anthropic-ratelimit-unified-status", "rejected"),
        ("anthropic-ratelimit-unified-5h-status", "rejected"),
        ("anthropic-ratelimit-unified-5h-utilization", "1.0"),
        ("anthropic-ratelimit-unified-5h-reset", "1791814800"),
        ("anthropic-ratelimit-unified-7d-status", "allowed"),
        ("anthropic-ratelimit-unified-7d-utilization", "0.14"),
        ("anthropic-ratelimit-unified-7d-reset", "1792180800"),
        (
            "anthropic-ratelimit-unified-representative-claim",
            "five_hour",
        ),
        ("anthropic-ratelimit-unified-reset", "1791814800"),
        ("anthropic-ratelimit-unified-overage-status", "rejected"),
        ("retry-after", "344"),
    ]);
    let ultra_verified = recorded(&[
        ("anthropic-ratelimit-unified-status", "rejected"),
        ("anthropic-ratelimit-unified-7d-status", "rejected"),
        ("anthropic-ratelimit-unified-7d-utilization", "1.0"),
        ("anthropic-ratelimit-unified-7d-reset", "1797847200"),
        ("anthropic-ratelimit-unified-7d_oi-status", "allowed"),
        ("anthropic-ratelimit-unified-7d_oi-utilization", "0.25"),
        ("anthropic-ratelimit-unified-7d_oi-reset", "1797847200"),
        (
            "anthropic-ratelimit-unified-representative-claim",
            "seven_day",
        ),
        ("anthropic-ratelimit-unified-overage-status", "rejected"),
    ]);
    let ultra_unverified = recorded(&[
        ("anthropic-ratelimit-unified-status", "rejected"),
        ("anthropic-ratelimit-unified-5h-status", "allowed"),
        ("anthropic-ratelimit-unified-5h-utilization", "0.3"),
        ("anthropic-ratelimit-unified-5h-reset", "1791814800"),
        ("anthropic-ratelimit-unified-7d-status", "rejected"),
        ("anthropic-ratelimit-unified-7d-utilization", "1.0"),
        ("anthropic-ratelimit-unified-7d-reset", "1792180800"),
        ("anthropic-ratelimit-unified-reset", "1792180800"),
    ]);
    let claimed_only = recorded(&[
        ("anthropic-ratelimit-unified-status", "rejected"),
        (
            "anthropic-ratelimit-unified-representative-claim",
            "seven_day_opus",
        ),
        ("anthropic-ratelimit-unified-reset", "1792180800"),
        ("retry-after", "60"),
    ]);
    let claimed_for_fable = recorded(&[
        ("anthropic-ratelimit-unified-status", "rejected"),
        (
            "anthropic-ratelimit-unified-representative-claim",
            "seven_day_overage_included",
        ),
        ("anthropic-ratelimit-unified-reset", "1792180800"),
    ]);
    let cases = [
        (
            &pro_or_max,
            vec!["five_hour", "seven_day"],
            "five_hour",
            1791814800,
        ),
        (
            &ultra_verified,
            vec!["seven_day", "seven_day_fable"],
            "seven_day",
            1797847200,
        ),
        (
            &ultra_unverified,
            vec!["five_hour", "seven_day"],
            "seven_day",
            1792180800,
        ),
        (&claimed_only, vec![], "seven_day_opus", 1792180800),
        (&claimed_for_fable, vec![], "seven_day_fable", 1792180800),
    ];
    for (headers, windows, hit, reset) in cases {
        assert_eq!(names(&anthropic::limits(headers)), windows);
        let failure = anthropic::refused(429, headers, body.as_bytes(), 1000);
        assert_eq!(failure.class, Class::Limited);
        assert_eq!(failure.limit.as_deref(), Some(hit), "{headers:?}");
        assert_eq!(failure.reset, Some(reset), "{headers:?}");
    }
    let overloaded = anthropic::refused(529, &pro_or_max, body.as_bytes(), 1000);
    assert_eq!((overloaded.reset, overloaded.limit), (Some(1344), None));
}

fn hello(system: &[&str]) -> Request {
    Request {
        model: MODEL.into(),
        max_tokens: 1024,
        system: system.iter().map(|text| text.to_string()).collect(),
        messages: vec![Message::User {
            blocks: vec![UserBlock::Text {
                text: "hello".into(),
            }],
        }],
        ..Request::default()
    }
}

fn system_of(signed_in: bool, system: &[&str]) -> Vec<String> {
    let body = sent(&call(Asked::Turn, signed_in, &hello(system)));
    let blocks = body["system"].as_array().cloned().unwrap_or_default();
    blocks
        .iter()
        .map(|block| block["text"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_logins_prompt_opens_once_with_the_agent_identity_and_a_keys_never_does() {
    let identity = anthropic::AGENT_IDENTITY;
    let run_on = format!("{identity}You are tech.");
    assert_eq!(system_of(true, &[]), [identity]);
    assert_eq!(system_of(true, &[&run_on]), [identity, "You are tech."]);
    let apart = [identity, "be brief"];
    assert_eq!(system_of(true, &apart), apart);
    assert_eq!(system_of(false, &["be brief"]), ["be brief"]);
    assert_eq!(system_of(false, &[&run_on]), ["You are tech."]);
    assert_eq!(system_of(false, &apart), ["be brief"]);
}

#[test]
fn each_ask_goes_to_its_place_on_the_accounts_own_server() {
    let place = |ask: Asked| {
        let call = call(ask, true, &hello(&[]));
        (call.method, call.path, call.streams)
    };
    let of_base = |path: &str| Path::OfBase(path.into());
    let of_server = |path: &str| Path::OfServer(path.into());
    let turn = (Method::Post, of_base("/v1/messages"), true);
    assert_eq!(place(Asked::Turn), turn);
    assert_eq!(place(Asked::Summary), turn);
    let model = Asked::Model {
        name: "claude-x".into(),
    };
    assert_eq!(
        place(model),
        (Method::Get, of_base("/v1/models/claude-x"), false)
    );
    let listed = (Method::Get, of_base("/v1/models?limit=1000"), false);
    assert_eq!(place(Asked::Models), listed);
    let usage = (Method::Get, of_server("/api/oauth/usage"), false);
    assert_eq!(place(Asked::Usage), usage);
    let login = (Method::Get, of_server("/api/oauth/profile"), false);
    assert_eq!(place(Asked::Login), login);
    let key = Account {
        base: "https://api.anthropic.com".into(),
        signed_in: false,
    };
    assert!(
        Anthropic
            .write(Asked::Usage, key, Request::default())
            .is_err()
    );
}

fn read(ask: Asked, status: u16, body: &[u8]) -> Told {
    Anthropic.read(Answer {
        ask,
        account: Account {
            base: "https://api.anthropic.com".into(),
            signed_in: true,
        },
        status,
        headers: Vec::new(),
        body: body.to_vec(),
        now: 0,
    })
}

fn told(told: Told) -> Value {
    match told {
        Told::Model(model) => serde_json::from_slice(&model).unwrap(),
        Told::Models(models) => {
            let models = models.iter().map(|model| serde_json::from_slice(model));
            Value::Array(models.collect::<Result<_, _>>().unwrap())
        }
        other => panic!("a model or a list of them, not {other:?}"),
    }
}

#[test]
fn a_login_says_its_models_its_limits_and_whose_it_is() {
    let listed = br#"{"data":[{"id":"claude-x","display_name":"Claude X"}]}"#;
    let listed = told(read(Asked::Models, 200, listed));
    assert_eq!(listed, json!([{ "id": "claude-x", "name": "Claude X" }]));
    let usage = json!({
        "five_hour": { "utilization": 12.5, "resets_at": "2026-12-28T05:00:00Z" },
        "seven_day_opus": { "utilization": 3, "resets_at": null },
        "extra": null,
    });
    let used = |name: &str, used: u64, reset: u64| Window {
        name: name.into(),
        used,
        reset,
    };
    let expected = vec![
        used("five_hour", 125_000, 1_798_434_000_000),
        used("seven_day_opus", 30_000, 0),
    ];
    let usage = usage.to_string();
    assert_eq!(
        read(Asked::Usage, 200, usage.as_bytes()),
        Told::Usage(expected)
    );
    let profile = br#"{"account":{"email":"mina@example.org"}}"#;
    let login = Told::Login("mina@example.org".into());
    assert_eq!(read(Asked::Login, 200, profile), login);
    let unnamed = read(Asked::Login, 200, b"{}");
    assert!(matches!(unnamed, Told::Failed(_)), "{unnamed:?}");
}

#[test]
fn a_limit_only_the_rows_of_its_usage_tell_is_read_by_the_name_its_headers_give_it() {
    let usage = json!({
        "five_hour": { "utilization": 9, "resets_at": "2026-12-28T05:00:00Z" },
        "seven_day": null,
        "seven_day_opus": null,
        "limits": [
            { "kind": "session", "percent": 9, "resets_at": "2026-12-28T05:00:00Z" },
            { "kind": "weekly_all", "percent": 68, "resets_at": "2026-12-28T05:00:00Z" },
            {
                "kind": "weekly_scoped",
                "percent": 100,
                "resets_at": "2026-12-28T05:00:00Z",
                "scope": { "model": { "id": null, "display_name": "Fable" }, "surface": null },
            },
            { "kind": "monthly_all", "percent": 4, "resets_at": null, "scope": null },
            {
                "kind": "monthly_scoped",
                "percent": 5,
                "scope": { "surface": { "display_name": "Claude Design" } },
            },
            { "kind": "weekly_scoped", "percent": null },
        ],
    });
    let Told::Usage(windows) = read(Asked::Usage, 200, usage.to_string().as_bytes()) else {
        panic!("the login's limits");
    };
    let mut windows: Vec<(&str, u64, u64)> = windows
        .iter()
        .map(|window| (window.name.as_str(), window.used, window.reset))
        .collect();
    windows.sort_unstable();
    let morning = 1_798_434_000_000;
    let told = [
        ("five_hour", 90_000, morning),
        ("monthly_all", 40_000, 0),
        ("monthly_scoped_claude_design", 50_000, 0),
        ("seven_day", 680_000, morning),
        ("seven_day_fable", 1_000_000, morning),
    ];
    assert_eq!(windows, told);
}

#[test]
fn only_a_refusal_of_the_account_itself_says_the_account_was_refused() {
    let refused = |kind: &str, message: &str| {
        json!({ "type": "error", "error": { "type": kind, "message": message } }).to_string()
    };
    let organization = refused(
        "permission_error",
        "OAuth authentication is currently not allowed for this organization.",
    );
    let resource = refused(
        "permission_error",
        "Your API key does not have permission to use the specified resource.",
    );
    let unauthorized = refused("authentication_error", "invalid x-api-key");
    let said = read(Asked::Turn, 403, organization.as_bytes());
    let Told::Refused(said) = said else {
        panic!("the account is refused: {said:?}");
    };
    assert!(said.contains("not allowed for this organization"), "{said}");
    let said = read(Asked::Models, 401, unauthorized.as_bytes());
    assert!(matches!(said, Told::Refused(_)), "{said:?}");
    for (status, body) in [(403, &resource), (429, &organization)] {
        let said = read(Asked::Turn, status, body.as_bytes());
        assert!(matches!(said, Told::Failed(_)), "{status}: {said:?}");
    }
}

#[test]
fn an_answer_heard_in_pieces_says_what_it_says_whole() {
    let stream: String = TEXT
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| format!("data: {line}\n\n"))
        .collect();
    let mut state = Vec::new();
    let mut heard = Vec::new();
    let pieces: Vec<&[u8]> = stream.as_bytes().chunks(17).collect();
    for (at, bytes) in pieces.iter().enumerate() {
        let said = Anthropic.hear(Piece {
            ask: Asked::Turn,
            model: MODEL.into(),
            state,
            bytes: bytes.to_vec(),
            last: at + 1 == pieces.len(),
        });
        state = said.state;
        let said = said.said.iter().map(|event| serde_json::from_slice(event));
        heard.extend(said.collect::<Result<Vec<Event>, _>>().unwrap());
    }
    assert_eq!(heard, folded(TEXT));
}

#[test]
fn a_pdf_goes_as_a_document_alone_or_in_a_tools_result() {
    let data = "JVBERi0xLjc=";
    let source = json!({ "type": "base64", "media_type": PDF, "data": data });
    let mut asked = hello(&[]);
    asked.messages = vec![Message::User {
        blocks: vec![
            UserBlock::Image {
                media: PDF.into(),
                data: data.into(),
            },
            UserBlock::Text {
                text: "What does it say?".into(),
            },
        ],
    }];
    let body = anthropic::body(&asked, Ask::Turn);
    let document = json!({ "type": "document", "source": source });
    assert_eq!(body["messages"][0]["content"][0], document);
    let used = Block::ToolUse {
        id: "toolu_1".into(),
        name: "screenshot".into(),
        input: "{}".into(),
    };
    let shown = Shown::Image {
        media: PDF.into(),
        data: data.into(),
    };
    asked.messages = vec![assistant(lane(), vec![used]), answered(false, vec![shown])];
    let body = anthropic::body(&asked, Ask::Turn);
    assert_eq!(body["messages"][1]["content"][0]["content"][0], document);
    let refused = json!({ "error": {
        "type": "invalid_request_error",
        "message": "messages.0.content.1.document.source.base64.data: A maximum of 100 PDF pages may be provided.",
    }});
    let refused = anthropic::refused(400, &[], refused.to_string().as_bytes(), 0);
    assert_eq!(refused.class, Class::Pictures);
}

#[test]
fn a_summary_counts_what_anthropic_reported_whole_and_makes_up_nothing() {
    let used = |input, output, cache_read, cache_write| {
        Some(Usage {
            input,
            output,
            cache_read,
            cache_write,
        })
    };
    let usage = json!({ "input_tokens": 12, "output_tokens": 3, "cache_read_input_tokens": 9, "cache_creation_input_tokens": 4 });
    assert_eq!(anthropic::summary_usage(&usage), used(12, 3, 9, 4));
    let compaction = json!([{ "type": "compaction", "output_tokens": 7 }]);
    let alone = json!({ "iterations": compaction });
    assert_eq!(anthropic::summary_usage(&alone), None);
    assert_eq!(anthropic::summary_usage(&json!({})), None);
    let mut both = json!({
        "iterations": [
            { "input_tokens": 10, "output_tokens": 2 },
            { "input_tokens": 4, "output_tokens": 3, "cache_read_input_tokens": 5 },
        ],
    });
    assert_eq!(anthropic::summary_usage(&both), used(14, 5, 5, 0));
    both["input_tokens"] = json!(0);
    both["output_tokens"] = json!(0);
    assert_eq!(anthropic::summary_usage(&both), used(14, 5, 5, 0));
    both["iterations"] = compaction;
    both["input_tokens"] = json!(99);
    assert_eq!(anthropic::summary_usage(&both).unwrap().input, 99);
}

#[test]
fn a_summarys_instruction_reaches_anthropics_own_summary_and_no_turn() {
    let instruction = " \nKeep \"decisions\" — 雪\n ";
    let asked = Request {
        compaction_instruction: Some(instruction.into()),
        ..hello(&[])
    };
    let summary = anthropic::body(&asked, Ask::Summary);
    let instructions =
        format!("{instruction}\n\nDo not call tools; respond with the summary text only.");
    let compaction = json!({ "type": "summarize", "instructions": instructions });
    assert_eq!(summary["compaction"], compaction);
    let turn = anthropic::body(&asked, Ask::Turn);
    assert!(turn.get("compaction").is_none());
    assert!(turn.get("compaction_instruction").is_none());
    let default = anthropic::body(&hello(&[]), Ask::Summary);
    assert_eq!(default["compaction"], json!({ "type": "summarize" }));
}
