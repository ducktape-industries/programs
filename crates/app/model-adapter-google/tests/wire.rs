//! The Google adapter against chunks in the shape of Gemini's documented `streamGenerateContent`
//! answers: streamed thought and text, a signed function call, usage with an implicit cached share,
//! a refusal, a stream cut short, and a request's body under Gemini's rules.
use gemini_generate::{self as google, Fold};
use model_adapter_google::ModelAdapterGoogle as Google;
use model_adapter_trait::events::Fold as _;
use model_adapter_trait::summary::Summing;
use model_adapter_trait::{Account, Adapter, Answer, Ask, Call, Method, Path, Said, Told};
use model_wire::{
    Block, Class, Event, Lane, Message, PDF, Request, ServerTool, Shown, Stop, SummaryEvent,
    Target, Thinking, Tool, UserBlock,
};
use serde_json::{Value, json};

const MODEL: &str = "gemini-test";

fn folded(chunks: &[Value]) -> Vec<Event> {
    let mut fold = Fold::begun(Lane::of(google::PROVIDER, MODEL));
    let mut out: Vec<Event> = chunks
        .iter()
        .flat_map(|chunk| fold.event(&chunk.to_string()))
        .collect();
    if !out.iter().any(Event::ends) {
        out.push(fold.cut());
    }
    out
}

fn chunk(parts: Value, finish: Option<&str>) -> Value {
    let mut candidate = json!({ "content": { "role": "model", "parts": parts } });
    if let Some(reason) = finish {
        candidate["finishReason"] = json!(reason);
    }
    json!({
        "candidates": [candidate],
        "modelVersion": "gemini-test-001",
        "responseId": "r1",
        "usageMetadata": {
            "promptTokenCount": 1000,
            "cachedContentTokenCount": 800,
            "candidatesTokenCount": 20,
            "thoughtsTokenCount": 30,
        },
    })
}

fn reply(events: &[Event]) -> model_wire::Reply {
    match events.last() {
        Some(Event::Reply(reply)) => reply.clone(),
        other => panic!("no reply: {other:?}"),
    }
}

fn lane() -> Lane {
    Lane {
        service: Some("google".into()),
        account: Some("gemini-key-15-1".into()),
        ..Lane::of(google::PROVIDER, MODEL)
    }
}

fn pinned() -> Target {
    Target::Pinned {
        service: "google".into(),
        account: "gemini-key-15-1".into(),
    }
}

fn account() -> Account {
    Account {
        base: "https://generativelanguage.googleapis.com/v1beta".into(),
        signed_in: false,
    }
}

fn call(ask: Ask, request: &Request) -> Call {
    match Google.write(ask, account(), request.clone()) {
        Ok(Said::Call(call)) => call,
        Ok(Said::Known(_)) => panic!("nothing is known of it unasked"),
        Err(failure) => panic!("it can be asked: {}", failure.message),
    }
}

fn read(ask: Ask, status: u16, body: &[u8]) -> Told {
    Google.read(Answer {
        ask,
        account: account(),
        status,
        headers: Vec::new(),
        body: body.to_vec(),
        now: 0,
    })
}

fn body(request: &Request) -> Value {
    let call = call(Ask::Turn, request);
    let path = "/models/gemini-test:streamGenerateContent?alt=sse";
    assert_eq!(call.path, Path::OfBase(path.into()));
    assert!(call.streams);
    serde_json::from_slice(&call.body).unwrap()
}

#[test]
fn streamed_thought_and_text_fold_into_reasoning_then_text_with_cached_usage() {
    let events = folded(&[
        chunk(json!([{ "text": "Thinking ", "thought": true }]), None),
        chunk(json!([{ "text": "it over", "thought": true }]), None),
        chunk(json!([{ "text": "Hello " }]), None),
        chunk(
            json!([{ "text": "there", "thoughtSignature": "sig-t" }]),
            Some("STOP"),
        ),
    ]);
    let reply = reply(&events);
    assert_eq!(reply.stop, Stop::EndTurn);
    assert_eq!(reply.model, "gemini-test-001");
    assert_eq!(reply.lane, Lane::of(google::PROVIDER, MODEL));
    assert_eq!(
        reply.said,
        vec![
            Block::Reasoning {
                text: "Thinking it over".into(),
                sealed: None,
            },
            Block::Text {
                text: "Hello there".into(),
                citations: Vec::new(),
            },
            google::sealed_signature("sig-t"),
        ]
    );
    assert_eq!(reply.usage.input, 200);
    assert_eq!(reply.usage.cache_read, 800);
    assert_eq!(reply.usage.output, 50);
    assert_eq!(reply.prompt, Some(1000));
    let deltas: String = events
        .iter()
        .filter_map(|event| match event {
            Event::Delta { index: 1, text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, "Hello there");
}

#[test]
fn a_signed_function_call_is_a_tool_use_after_its_signature_and_stops_for_tools() {
    let call = json!([{
        "functionCall": { "name": "files_read", "args": { "path": "/a" }, "id": "c1" },
        "thoughtSignature": "sig-a",
    }, {
        "functionCall": { "name": "files_read", "args": { "path": "/b" } },
    }]);
    let reply = reply(&folded(&[chunk(call, Some("STOP"))]));
    assert_eq!(reply.stop, Stop::ToolUse);
    assert_eq!(reply.said[0], google::sealed_signature("sig-a"));
    assert_eq!(
        reply.said[1],
        Block::ToolUse {
            id: "c1".into(),
            name: "files_read".into(),
            input: r#"{"path":"/a"}"#.into(),
        }
    );
    let Block::ToolUse { id, .. } = &reply.said[2] else {
        panic!("no second call");
    };
    assert!(id.starts_with(google::MADE_ID));
}

#[test]
fn a_call_goes_back_with_its_signature_on_its_own_part_and_its_result_by_name_and_id() {
    let request = Request {
        model: MODEL.into(),
        max_tokens: 4096,
        thinking: Some(Thinking::High),
        system: vec!["be brief".into()],
        tools: vec![Tool {
            name: "files_read".into(),
            description: "read".into(),
            schema: json!({ "type": "object", "$defs": {} }),
        }],
        server_tools: vec![ServerTool::WebSearch],
        target: pinned(),
        messages: vec![
            Message::User {
                blocks: vec![UserBlock::Text { text: "go".into() }],
            },
            Message::Assistant {
                lane: lane(),
                blocks: vec![
                    Block::Reasoning {
                        text: "thought words".into(),
                        sealed: None,
                    },
                    google::sealed_signature("sig-a"),
                    Block::ToolUse {
                        id: "c1".into(),
                        name: "files_read".into(),
                        input: r#"{"path":"/a"}"#.into(),
                    },
                    Block::ToolUse {
                        id: format!("{}r1-1", google::MADE_ID),
                        name: "files_read".into(),
                        input: r#"{"path":"/b"}"#.into(),
                    },
                ],
            },
            Message::User {
                blocks: vec![
                    UserBlock::Result {
                        call: "c1".into(),
                        failed: false,
                        content: vec![Shown::Text { text: "A".into() }],
                    },
                    UserBlock::Result {
                        call: format!("{}r1-1", google::MADE_ID),
                        failed: true,
                        content: vec![Shown::Text {
                            text: "gone".into(),
                        }],
                    },
                ],
            },
        ],
        ..Request::default()
    };
    let body = body(&request);
    assert_eq!(body["systemInstruction"]["parts"][0]["text"], "be brief");
    assert_eq!(body["generationConfig"]["maxOutputTokens"], 4096);
    assert_eq!(
        body["generationConfig"]["thinkingConfig"]["thinkingLevel"],
        "high"
    );
    let declared = &body["tools"][0]["functionDeclarations"][0];
    assert_eq!(declared["parametersJsonSchema"]["$defs"], json!({}));
    assert_eq!(body["tools"][1], json!({ "googleSearch": {} }));
    assert_eq!(body["toolConfig"]["includeServerSideToolInvocations"], true);
    let contents = body["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 3);
    let model = contents[1]["parts"].as_array().unwrap();
    assert_eq!(model.len(), 2);
    assert_eq!(model[0]["thoughtSignature"], "sig-a");
    assert_eq!(model[0]["functionCall"]["id"], "c1");
    assert_eq!(model[0]["functionCall"]["args"]["path"], "/a");
    assert!(model[1].get("thoughtSignature").is_none());
    assert!(model[1]["functionCall"].get("id").is_none());
    let answers = contents[2]["parts"].as_array().unwrap();
    assert_eq!(answers[0]["functionResponse"]["name"], "files_read");
    assert_eq!(answers[0]["functionResponse"]["id"], "c1");
    assert_eq!(answers[0]["functionResponse"]["response"]["output"], "A");
    assert_eq!(answers[1]["functionResponse"]["response"]["error"], "gone");
}

#[test]
fn a_thinking_level_gemini_lacks_goes_out_as_its_nearest() {
    for (level, sent) in [
        (Thinking::Off, "low"),
        (Thinking::Low, "low"),
        (Thinking::Medium, "medium"),
        (Thinking::High, "high"),
        (Thinking::Xhigh, "high"),
        (Thinking::Max, "high"),
    ] {
        let request = Request {
            model: MODEL.into(),
            thinking: Some(level),
            target: pinned(),
            ..Request::default()
        };
        assert_eq!(
            body(&request)["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            sent
        );
    }
}

#[test]
fn a_call_whose_seal_was_left_out_goes_with_the_skip_signature() {
    let request = Request {
        model: MODEL.into(),
        max_tokens: 1024,
        target: Target::Unpinned,
        messages: vec![
            Message::User {
                blocks: vec![UserBlock::Text { text: "go".into() }],
            },
            Message::Assistant {
                lane: lane(),
                blocks: vec![Block::ToolUse {
                    id: "c1".into(),
                    name: "files_read".into(),
                    input: "{}".into(),
                }],
            },
        ],
        ..Request::default()
    };
    let body = body(&request);
    let part = &body["contents"][1]["parts"][0];
    assert_eq!(part["thoughtSignature"], google::SKIP_SIGNATURE);
    assert!(body.get("tools").is_none());
}

#[test]
fn a_safety_stop_is_a_refusal_and_a_cut_stream_is_dropped() {
    let refused = reply(&folded(&[chunk(json!([]), Some("SAFETY"))]));
    assert_eq!(refused.stop, Stop::Refusal);
    assert_eq!(refused.stop_details.as_deref(), Some("SAFETY"));
    let mut worded = chunk(json!([]), Some("IMAGE_SAFETY"));
    worded["candidates"][0]["finishMessage"] = json!("Unable to show the generated image.");
    assert_eq!(
        reply(&folded(&[worded])).stop_details.as_deref(),
        Some("IMAGE_SAFETY: Unable to show the generated image.")
    );
    let cut = folded(&[chunk(json!([{ "text": "half" }]), None)]);
    let Some(Event::Failed(failure)) = cut.last() else {
        panic!("no failure");
    };
    assert_eq!(failure.class, Class::Dropped);
    let max = reply(&folded(&[chunk(
        json!([{ "text": "x" }]),
        Some("MAX_TOKENS"),
    )]));
    assert_eq!(max.stop, Stop::MaxTokens);
}

#[test]
fn refusals_read_googles_status_and_retry_delay() {
    let limited = json!({ "error": {
        "code": 429, "status": "RESOURCE_EXHAUSTED", "message": "quota",
        "details": [
            { "@type": "type.googleapis.com/google.rpc.QuotaFailure",
              "violations": [{ "quotaId": "GenerateRequestsPerDayPerProjectPerModel-FreeTier" }] },
            { "@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": "30s" },
        ],
    }});
    let failure = google::refused(429, &[], limited.to_string().as_bytes(), 1000);
    assert_eq!(failure.class, Class::Limited);
    assert_eq!(failure.reset, Some(1030));
    assert_eq!(
        failure.limit.as_deref(),
        Some("GenerateRequestsPerDayPerProjectPerModel-FreeTier")
    );
    let key = json!({ "error": {
        "code": 400, "status": "INVALID_ARGUMENT", "message": "API key not valid.",
        "details": [{ "reason": "API_KEY_INVALID" }],
    }});
    assert!(google::refuses_account(400, key.to_string().as_bytes()));
    let refused = read(Ask::Models, 400, key.to_string().as_bytes());
    assert!(matches!(refused, Told::Refused(_)), "{refused:?}");
    assert!(!google::refuses_account(400, b"{}"));
    let long = json!({ "error": {
        "status": "INVALID_ARGUMENT",
        "message": "The input token count exceeds the maximum number of tokens allowed.",
    }});
    let overflow = google::refused(400, &[], long.to_string().as_bytes(), 0);
    assert_eq!(overflow.class, Class::Overflow);
}

#[test]
fn the_list_offers_the_generating_models_and_a_model_reads_its_window() {
    let listed = json!({ "models": [
        { "name": "models/gemini-4-argon", "displayName": "Gemini 4 Argon",
          "supportedGenerationMethods": ["generateContent", "countTokens"] },
        { "name": "models/embedding-9", "supportedGenerationMethods": ["embedContent"] },
    ]});
    let Told::Models(offered) = read(Ask::Models, 200, listed.to_string().as_bytes()) else {
        panic!("a list of models");
    };
    let [offered] = offered.as_slice() else {
        panic!("one model, not {}", offered.len());
    };
    let offered: Value = serde_json::from_slice(offered).unwrap();
    let argon = json!({ "id": "gemini-4-argon", "name": "Gemini 4 Argon" });
    assert_eq!(offered, argon);
    let ask = Ask::Model {
        name: "gemini-4-argon".into(),
    };
    let model = json!({ "name": "models/gemini-4-argon", "inputTokenLimit": 1048576 });
    let Told::Model(read) = read(ask.clone(), 200, model.to_string().as_bytes()) else {
        panic!("a model");
    };
    let read: Value = serde_json::from_slice(&read).unwrap();
    assert_eq!(read["window"], 1_048_576);
    let call = call(ask, &Request::default());
    let path = Path::OfBase("/models/gemini-4-argon".into());
    assert_eq!((call.method, call.path), (Method::Get, path));
}

#[test]
fn google_generate_content_image_generation_skips_thought_images_and_tags_mask() {
    use model_wire::{Image, ImageMask, Offered, ServerTool};
    let request = Request {
        model: google::DEFAULT_IMAGE_MODEL.into(),
        messages: vec![Message::User {
            blocks: vec![
                UserBlock::Image {
                    media: "image/png".into(),
                    data: "AAAA".into(),
                },
                UserBlock::Text {
                    text: "Draw a duck.".into(),
                },
            ],
        }],
        server_tools: vec![ServerTool::ImageGeneration(Box::new(Image {
            size: Some("1024x1024".into()),
            background: Some("opaque".into()),
            input_image_mask: Some(ImageMask {
                media: "image/png".into(),
                data: "MMMM".into(),
                ..ImageMask::default()
            }),
            ..Image::default()
        }))],
        ..Request::default()
    };
    let sent = google::body(&request);
    assert!(sent["generationConfig"].get("maxOutputTokens").is_none());
    assert_eq!(
        sent["generationConfig"]["responseModalities"],
        json!(["IMAGE", "TEXT"])
    );
    assert_eq!(
        sent["generationConfig"]["imageConfig"],
        json!({ "aspectRatio": "1:1", "background": "OPAQUE" })
    );
    let parts = sent["contents"][0]["parts"].as_array().unwrap();
    assert_eq!(
        parts[0]["imageMetadata"],
        json!({ "referenceType": "BASE_IMAGE" })
    );
    assert_eq!(
        parts[2]["imageMetadata"],
        json!({ "referenceType": "MASK" })
    );

    let events = folded(&[chunk(
        json!([
            { "inlineData": { "mimeType": "image/png", "data": "SKIP" }, "thought": true },
            { "inlineData": { "mimeType": "image/png", "data": "iVBORw0KGgo=" } },
        ]),
        Some("STOP"),
    )]);
    let opened_image = events.iter().find_map(|event| match event {
        Event::Block {
            block: Block::Image { data, .. },
            ..
        } => Some(data.as_str()),
        _ => None,
    });
    assert_eq!(opened_image, Some(""));
    let r = reply(&events);
    let images: Vec<&str> = r
        .said
        .iter()
        .filter_map(|block| match block {
            Block::Image { data, .. } => Some(data.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(images, vec!["iVBORw0KGgo="]);

    let offered = vec![
        Offered {
            id: "gemini-2.5-flash-image".into(),
            name: "Nano Banana".into(),
            priority: None,
            draws: true,
        },
        Offered {
            id: google::DEFAULT_IMAGE_MODEL.into(),
            name: "Nano Banana 3".into(),
            priority: None,
            draws: true,
        },
    ];
    let drawn_with = Google.draws(offered, None);
    assert_eq!(drawn_with.as_deref(), Ok(google::DEFAULT_IMAGE_MODEL));
    assert!(Google.draws(Vec::new(), None).is_err());
}

#[test]
fn an_image_part_without_a_media_type_fails_as_wire_error() {
    let events = folded(&[chunk(
        json!([{ "inlineData": { "data": "iVBORw0KGgo=" } }]),
        Some("STOP"),
    )]);
    let ends: Vec<&Event> = events.iter().filter(|event| event.ends()).collect();
    assert_eq!(ends.len(), 1);
    let Some(Event::Failed(failure)) = ends.first() else {
        panic!("expected failure: {events:?}");
    };
    assert_eq!(failure.class, Class::Wire);
    assert!(
        failure.message.contains("media type"),
        "{}",
        failure.message
    );
}

#[test]
fn a_summary_google_finished_without_is_refused_and_one_that_failed_on_the_way_is_not() {
    let ends = [
        (
            json!({ "candidates": [{ "finishReason": "SAFETY" }] }),
            Class::Refused,
        ),
        (
            json!({ "error": { "status": "ABORTED", "message": "no" } }),
            Class::Provider,
        ),
    ];
    for (event, class) in ends {
        let said =
            Summing::<Fold>::begun(Lane::of(google::PROVIDER, MODEL)).event(&event.to_string());
        let [SummaryEvent::Failed(failure)] = said.as_slice() else {
            panic!("it ends in a failure: {said:?}");
        };
        assert_eq!(failure.class, class, "{event}");
    }
}

#[test]
fn a_pdf_goes_inline_and_a_refusal_that_names_one_is_over_the_requests_pictures() {
    let pdf = UserBlock::Image {
        media: PDF.into(),
        data: "JVBERi0xLjc=".into(),
    };
    let asked = Request {
        model: MODEL.into(),
        messages: vec![Message::User { blocks: vec![pdf] }],
        ..Request::default()
    };
    let inline = json!({ "inlineData": { "mimeType": PDF, "data": "JVBERi0xLjc=" } });
    assert_eq!(body(&asked)["contents"][0]["parts"][0], inline);
    let refused = json!({ "error": {
        "status": "INVALID_ARGUMENT",
        "message": "The document has no pages.",
    }});
    let refused = google::refused(400, &[], refused.to_string().as_bytes(), 0);
    assert_eq!(refused.class, Class::Pictures);
}

#[test]
fn another_account_gets_the_search_terms_without_the_call_or_signature() {
    let sealed = json!({"toolCall": {"toolType":"GOOGLE_SEARCH", "args":{"queries":["pond", "lake"]}}, "thoughtSignature":"private"});
    let block = Block::ServerToolResult {
        sealed: sealed.to_string(),
    };
    let words = Google.plain(&block).words.unwrap();
    assert_eq!(words, "Earlier use of GOOGLE_SEARCH: queries: pond, lake");
}

#[test]
fn a_summary_counts_each_character_across_parts_but_only_one_provider_event() {
    let mut summary = Summing::<Fold>::begun(Lane::of(google::PROVIDER, MODEL));
    let parts =
        json!([{"thought": true, "text": "go"}, {"text": "답"}, {"text": " ".repeat(1001)}]);
    assert!(summary.event(&chunk(parts, None).to_string()).is_empty());
    let state = serde_json::to_vec(&summary).unwrap();
    let mut summary: Summing<Fold> = serde_json::from_slice(&state).unwrap();
    let SummaryEvent::Failed(why) = summary.cut() else {
        panic!("no finish yet")
    };
    assert_eq!(
        why.message,
        "summary: provider events=1, characters=1004, trailing blanks=1001"
    );
}
