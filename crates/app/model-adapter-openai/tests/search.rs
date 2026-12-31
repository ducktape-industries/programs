//! OpenAI's hosted search: the request that asks for it, the evidence it returns, and how the
//! conversation goes on from it.
use model_adapter_openai::ModelAdapterOpenai as OpenAi;
use model_adapter_trait::Adapter;
use model_adapter_trait::events::Fold as _;
use model_wire::{Block, Event, Lane, Message, Request, ServerTool, Stop, Target, Tool, UserBlock};
use openai_responses::{self as codex, Fold};
use serde_json::{Value, json};

fn request() -> Request {
    Request {
        model: "gpt-test".into(),
        tools: vec![Tool {
            name: "files_read".into(),
            description: "Read".into(),
            schema: json!({"type":"object"}),
        }],
        server_tools: vec![ServerTool::WebSearch, ServerTool::WebFetch],
        target: Target::Pinned {
            service: "codex".into(),
            account: "a".into(),
        },
        ..Request::default()
    }
}

fn lane() -> Lane {
    Lane {
        provider: codex::PROVIDER.into(),
        model: "gpt-test".into(),
        service: Some("codex".into()),
        account: Some("a".into()),
    }
}

fn reply(items: &[Value]) -> model_wire::Reply {
    let mut fold = Fold::begun(Lane::of(codex::PROVIDER, "gpt-test"));
    let mut events = Vec::new();
    for (index, item) in items.iter().enumerate() {
        events.extend(
            fold.event(
                &json!({
                    "type":"response.output_item.added", "output_index":index,
                    "item":item,
                })
                .to_string(),
            ),
        );
        events.extend(
            fold.event(
                &json!({
                    "type":"response.output_item.done", "output_index":index,
                    "item":item,
                })
                .to_string(),
            ),
        );
    }
    events.extend(
        fold.event(
            &json!({
                "type":"response.completed",
                "response":{"model":"gpt-test","output":items},
            })
            .to_string(),
        ),
    );
    assert!(!events.iter().any(|event| matches!(event, Event::Failed(_))));
    events
        .into_iter()
        .find_map(|event| match event {
            Event::Reply(reply) => Some(reply),
            _ => None,
        })
        .unwrap()
}

fn search(action: Value) -> Value {
    json!({"type":"web_search_call", "id":"ws_1", "status":"completed",
        "action":action, "encrypted_content":"private-search-state"})
}

fn cited() -> Value {
    json!({"type":"message", "role":"assistant", "content":[{
        "type":"output_text", "text":"Result", "annotations":[{
            "type":"url_citation", "start_index":0, "end_index":6,
            "title":"Source title", "url":"https://example.org/source"
        }]
    }]})
}

#[test]
fn search_is_hosted_beside_ordinary_functions_and_only_when_requested() {
    let mut request = request();
    let body = codex::body(&request);
    assert_eq!(
        body["tools"],
        json!([
            {"type":"function", "name":"files_read", "description":"Read",
             "parameters":{"type":"object"}, "strict":false},
            {"type":"web_search"}
        ])
    );
    request.server_tools = vec![ServerTool::WebFetch];
    assert_eq!(codex::body(&request)["tools"], json!([body["tools"][0]]));
    request.server_tools.clear();
    assert_eq!(codex::body(&request)["tools"], json!([body["tools"][0]]));
}

#[test]
fn hosted_search_returns_citations_and_replays_whole_before_continuation() {
    let item = search(json!({"type":"search", "query":"news", "queries":["news"]}));
    let message = cited();
    let reply = reply(&[item.clone(), message.clone()]);
    assert_eq!(reply.stop, Stop::EndTurn);
    assert_eq!(
        reply.said[0],
        Block::ServerToolResult {
            sealed: item.to_string()
        }
    );
    assert_eq!(
        reply.said[1],
        Block::Text {
            text: "Result".into(),
            citations: vec![message["content"][0]["annotations"][0].to_string()],
        }
    );
    let mut request = request();
    request.messages = vec![
        Message::Assistant {
            lane: lane(),
            blocks: reply.said,
        },
        Message::User {
            blocks: vec![UserBlock::Text {
                text: "Continue from the source".into(),
            }],
        },
    ];
    let body = codex::body(&request);
    assert_eq!(body["input"][0], item);
    assert_eq!(body["input"][1]["content"][0], message["content"][0]);
    assert_eq!(
        body["input"][1]["content"],
        json!([
            message["content"][0],
            {"type":"output_text", "text":"Source title https://example.org/source", "annotations":[]}
        ])
    );
    assert_eq!(
        body["input"][2]["content"][0]["text"],
        "Continue from the source"
    );
}

#[test]
fn search_actions_and_optional_metadata_survive_without_becoming_client_calls() {
    let items = vec![
        json!({"type":"web_search_call", "action":{"type":"search", "queries":["a","b"]}}),
        search(json!({"type":"open_page", "url":"https://example.org"})),
        search(json!({"type":"find_in_page", "url":"https://example.org", "pattern":"word"})),
    ];
    let reply = reply(&items);
    assert_eq!(reply.stop, Stop::EndTurn);
    let mut request = request();
    request.messages = vec![Message::Assistant {
        lane: lane(),
        blocks: reply.said,
    }];
    assert_eq!(codex::body(&request)["input"], json!(items));
    let Message::Assistant { blocks, .. } = &request.messages[0] else {
        panic!()
    };
    let words = blocks
        .iter()
        .filter_map(|block| OpenAi.plain(block).words)
        .collect::<Vec<_>>()
        .join("\n");
    for detail in ["a, b", "https://example.org", "word"] {
        assert!(words.contains(detail), "{words}");
    }
    assert!(!words.contains(['[', '{']), "{words}");
}

#[test]
fn what_openai_searched_and_cited_reads_as_words_to_anyone_else() {
    let reply = reply(&[search(json!({"type":"search", "query":"news"})), cited()]);
    let plain = reply.said.iter().map(|block| OpenAi.plain(block));
    let words: Vec<String> = plain.filter_map(|plain| plain.words).collect();
    let words = words.join("\n");
    assert!(words.contains("news"), "{words}");
    assert!(words.contains("Source title"), "{words}");
    assert!(words.contains("https://example.org/source"), "{words}");
    for sealed in ["private-search-state", "url_citation", "web_search_call"] {
        assert!(!words.contains(sealed), "{words}");
    }
}

#[test]
fn citations_from_multiple_text_parts_follow_the_joined_text() {
    let mut item = cited();
    item["content"].as_array_mut().unwrap().insert(
        0,
        json!({"type":"output_text", "text":"Prefix ", "annotations":[]}),
    );
    let reply = reply(&[item]);
    let Block::Text { text, citations } = &reply.said[0] else {
        panic!("text")
    };
    assert_eq!(text, "Prefix Result");
    let citation: Value = serde_json::from_str(&citations[0]).unwrap();
    assert_eq!(citation["start_index"], 7);
    assert_eq!(citation["end_index"], 13);
    let original = json!({"type":"output_text", "text":text, "annotations":[citation]});
    let mut request = request();
    request.messages = vec![Message::Assistant {
        lane: lane(),
        blocks: reply.said,
    }];
    let body = codex::body(&request);
    assert_eq!(body["input"][0]["content"][0], original);
    assert_eq!(body["input"][0]["content"][1]["annotations"], json!([]));
}

#[test]
fn retained_sources_are_separate_deduplicated_text_without_changing_annotations() {
    let mut item = cited();
    let annotation = item["content"][0]["annotations"][0].clone();
    item["content"][0]["annotations"] = json!([
        annotation, annotation,
        {"type":"url_citation", "title":"No address"},
        {"type":"url_citation", "url":"https://example.org/other"}
    ]);
    let reply = reply(&[item.clone()]);
    let mut request = request();
    request.messages = vec![Message::Assistant {
        lane: lane(),
        blocks: reply.said,
    }];
    assert_eq!(
        codex::body(&request)["input"][0]["content"],
        json!([
            item["content"][0],
            {"type":"output_text", "text":"Source title https://example.org/source\nhttps://example.org/other", "annotations":[]}
        ])
    );
}

#[test]
fn a_text_nobody_cited_in_goes_as_its_words_alone() {
    let mut request = request();
    request.messages = vec![Message::Assistant {
        lane: lane(),
        blocks: vec![Block::Text {
            text: "Uncited".into(),
            citations: vec![],
        }],
    }];
    assert_eq!(
        codex::body(&request)["input"],
        json!([{"type":"message", "role":"assistant", "content":[
            {"type":"output_text", "text":"Uncited", "annotations":[]}
        ]}])
    );
}

#[test]
fn ordinary_function_calls_still_end_as_client_tool_use_beside_search() {
    let call =
        json!({"type":"function_call", "call_id":"call_1", "name":"files_read", "arguments":"{}"});
    let reply = reply(&[search(json!({"type":"search", "query":"news"})), call]);
    assert_eq!(reply.stop, Stop::ToolUse);
    assert!(matches!(reply.said[1], Block::ToolUse { .. }));
}
