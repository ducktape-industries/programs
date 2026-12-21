//! The Interactions adapter for a Google AI Ultra plan sign-in, against step events in the shape the
//! Interactions API streams: a signed thought, text, a function call, usage, an unfinished interaction,
//! a stream cut short, a request's body as typed steps, and the plan's models answered without asking.
use model_wire::adapt::{self, Ask, Credential, Provider};
use model_wire::interactions::{self, Fold};
use model_wire::{
    Block, Class, Event, Lane, Message, Request, Shown, Stop, Target, Thinking, Tool, UserBlock,
    google,
};
use serde_json::{Value, json};

const MODEL: &str = "gemini-4-neon";

fn folded(events: &[Value]) -> Vec<Event> {
    let mut fold = Fold::new(MODEL);
    let mut out: Vec<Event> = events
        .iter()
        .flat_map(|event| fold.event(&event.to_string()))
        .collect();
    out.extend(fold.event("[DONE]"));
    out.extend(fold.end());
    out
}

fn completed(status: &str) -> Value {
    json!({
        "event_type": "interaction.completed",
        "interaction": {
            "id": "i1",
            "status": status,
            "usage": {
                "total_input_tokens": 1000,
                "total_cached_tokens": 800,
                "total_output_tokens": 20,
                "total_thought_tokens": 30,
            },
        },
    })
}

fn reply(events: &[Event]) -> model_wire::Reply {
    match events.last() {
        Some(Event::Reply(reply)) => reply.clone(),
        other => panic!("no reply: {other:?}"),
    }
}

#[test]
fn a_signed_thought_text_and_a_call_fold_into_blocks_and_a_tool_use_reply() {
    let events = folded(&[
        json!({ "event_type": "step.start", "index": 0, "step": { "type": "thought" } }),
        json!({ "event_type": "step.delta", "index": 0, "delta": { "type": "thought_summary", "content": { "type": "text", "text": "Thinking." } } }),
        json!({ "event_type": "step.delta", "index": 0, "delta": { "type": "thought_signature", "signature": "sig" } }),
        json!({ "event_type": "step.stop", "index": 0 }),
        json!({ "event_type": "step.start", "index": 1, "step": { "type": "model_output" } }),
        json!({ "event_type": "step.delta", "index": 1, "delta": { "type": "text", "text": "Hel" } }),
        json!({ "event_type": "step.delta", "index": 1, "delta": { "type": "text", "text": "lo" } }),
        json!({ "event_type": "step.stop", "index": 1 }),
        json!({ "event_type": "step.start", "index": 2, "step": { "type": "function_call", "id": "c1", "name": "read" } }),
        json!({ "event_type": "step.delta", "index": 2, "delta": { "type": "arguments_delta", "arguments": "{\"path\":" } }),
        json!({ "event_type": "step.delta", "index": 2, "delta": { "type": "arguments_delta", "arguments": "\"a\"}" } }),
        json!({ "event_type": "step.stop", "index": 2 }),
        completed("requires_action"),
    ]);
    let opened: Vec<&Block> = events
        .iter()
        .filter_map(|event| match event {
            Event::Block { block, .. } => Some(block),
            _ => None,
        })
        .collect();
    let unsigned = Block::Reasoning {
        text: String::new(),
        sealed: None,
    };
    assert_eq!(opened[0], &unsigned);
    let reply = reply(&events);
    assert_eq!(reply.stop, Stop::ToolUse);
    assert_eq!(reply.lane, Lane::of(google::PROVIDER, MODEL));
    let signed = json!({ "thoughtSignature": "sig" }).to_string();
    assert_eq!(
        reply.said,
        vec![
            Block::Reasoning {
                text: "Thinking.".into(),
                sealed: Some(signed),
            },
            Block::Text {
                text: "Hello".into(),
                citations: Vec::new(),
            },
            Block::ToolUse {
                id: "c1".into(),
                name: "read".into(),
                input: "{\"path\":\"a\"}".into(),
            },
        ]
    );
    assert_eq!(
        (
            reply.usage.input,
            reply.usage.output,
            reply.usage.cache_read
        ),
        (200, 50, 800)
    );
    assert_eq!(reply.prompt, Some(1000));
}

#[test]
fn a_completed_interaction_ends_the_turn_an_incomplete_one_ran_out_and_a_failed_one_fails() {
    let text = [
        json!({ "event_type": "step.start", "index": 0, "step": { "type": "model_output" } }),
        json!({ "event_type": "step.delta", "index": 0, "delta": { "type": "text", "text": "Done." } }),
    ];
    let ended = |status: &str| folded(&[text.to_vec(), vec![completed(status)]].concat());
    assert_eq!(reply(&ended("completed")).stop, Stop::EndTurn);
    assert_eq!(reply(&ended("incomplete")).stop, Stop::MaxTokens);
    let failed = ended("failed");
    let Some(Event::Failed(failure)) = failed.last() else {
        panic!("no failure: {failed:?}");
    };
    assert_eq!(failure.class, Class::Provider);
    let ends = failed.iter().filter(|event| event.ends()).count();
    assert_eq!(ends, 1);
}

#[test]
fn a_stream_cut_short_or_an_error_event_fails_the_turn() {
    let cut = folded(&[
        json!({ "event_type": "step.start", "index": 0, "step": { "type": "model_output" } }),
    ]);
    let Some(Event::Failed(failure)) = cut.last() else {
        panic!("no failure: {cut:?}");
    };
    assert_eq!(failure.class, Class::Dropped);
    let exhausted = folded(&[json!({
        "event_type": "error",
        "error": { "status": "RESOURCE_EXHAUSTED", "message": "quota" },
    })]);
    let Some(Event::Failed(failure)) = exhausted.last() else {
        panic!("no failure: {exhausted:?}");
    };
    assert_eq!(failure.class, Class::Limited);
}

fn conversation() -> Request {
    let lane = Lane {
        service: Some("google".into()),
        account: Some("ultra".into()),
        ..Lane::of(google::PROVIDER, MODEL)
    };
    let signed = json!({ "thoughtSignature": "sig" }).to_string();
    Request {
        model: MODEL.into(),
        max_tokens: 900,
        thinking: Some(Thinking::High),
        system: vec!["Be brief.".into(), "Use tools.".into()],
        tools: vec![Tool {
            name: "read".into(),
            description: "Read a file.".into(),
            schema: json!({ "type": "object" }),
        }],
        messages: vec![
            Message::User {
                blocks: vec![UserBlock::Text {
                    text: "Read a.".into(),
                }],
            },
            Message::Assistant {
                lane: lane.clone(),
                blocks: vec![
                    Block::Reasoning {
                        text: "Plan.".into(),
                        sealed: Some(signed),
                    },
                    Block::Text {
                        text: "Reading.".into(),
                        citations: Vec::new(),
                    },
                    Block::ToolUse {
                        id: "c1".into(),
                        name: "read".into(),
                        input: "{\"path\":\"a\"}".into(),
                    },
                ],
            },
            Message::User {
                blocks: vec![
                    UserBlock::Result {
                        call: "c1".into(),
                        failed: false,
                        content: vec![Shown::Text {
                            text: "alpha".into(),
                        }],
                    },
                    UserBlock::Text {
                        text: "Now b.".into(),
                    },
                ],
            },
            Message::Assistant {
                lane,
                blocks: vec![Block::ToolUse {
                    id: "c2".into(),
                    name: "read".into(),
                    input: "{\"path\":\"b\"}".into(),
                }],
            },
        ],
        target: Target::Pinned {
            service: "google".into(),
            account: "ultra".into(),
        },
        ..Request::default()
    }
}

#[test]
fn a_conversation_is_sent_as_typed_steps_with_unsigned_calls_marked_to_skip_the_check() {
    let body = interactions::body(&conversation());
    assert_eq!(body["model"], MODEL);
    assert_eq!(body["store"], false);
    assert_eq!(body["stream"], true);
    assert_eq!(body["system_instruction"], "Be brief.\n\nUse tools.");
    assert_eq!(
        body["generation_config"],
        json!({ "max_output_tokens": 900, "thinking_summaries": "auto", "thinking_level": "high" })
    );
    assert_eq!(
        body["tools"],
        json!([{ "type": "function", "name": "read", "description": "Read a file.", "parameters": { "type": "object" } }])
    );
    let steps = json!([
        { "type": "user_input", "content": [{ "type": "text", "text": "Read a." }] },
        { "type": "thought", "signature": "sig", "summary": [{ "type": "text", "text": "Plan." }] },
        { "type": "model_output", "content": [{ "type": "text", "text": "Reading." }] },
        { "type": "function_call", "id": "c1", "name": "read", "arguments": { "path": "a" } },
        { "type": "function_result", "call_id": "c1", "name": "read", "result": "alpha" },
        { "type": "user_input", "content": [{ "type": "text", "text": "Now b." }] },
        { "type": "thought", "signature": google::SKIP_SIGNATURE },
        { "type": "function_call", "id": "c2", "name": "read", "arguments": { "path": "b" } },
    ]);
    assert_eq!(body["input"], steps);
}

#[test]
fn a_plan_login_asks_the_interactions_api_and_a_key_asks_generate_content() {
    let asked = conversation();
    let login = adapt::spell(Provider::Google, &Ask::Turn, &asked, Credential::Login).unwrap();
    assert_eq!(login.head.target, interactions::TURN);
    assert!(login.head.streams);
    let sent: Value = serde_json::from_slice(&login.body).unwrap();
    assert_eq!(sent["store"], false);
    let key = adapt::spell(Provider::Google, &Ask::Turn, &asked, Credential::Key).unwrap();
    assert_eq!(key.head.target, google::turn_path(MODEL));
}

#[test]
fn a_plan_logins_models_are_answered_without_asking() {
    let listed = adapt::known(Provider::Google, Credential::Login, &Ask::Models).unwrap();
    let listed: Value = serde_json::from_slice(&listed).unwrap();
    let ids: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|offered| offered["id"].as_str())
        .collect();
    let plan: Vec<&str> = interactions::MODELS.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, plan);
    let ask = Ask::Model { name: MODEL.into() };
    let model = adapt::known(Provider::Google, Credential::Login, &ask).unwrap();
    let model: model_wire::Model = serde_json::from_slice(&model).unwrap();
    assert_eq!(model.provider, google::PROVIDER);
    assert_eq!(
        adapt::known(Provider::Google, Credential::Key, &Ask::Models),
        None
    );
}

#[test]
fn google_image_generation_builds_response_format_mask_annotations_and_folds_image_events() {
    use model_wire::{Image, ImageMask, ServerTool};
    let request = Request {
        model: google::DEFAULT_IMAGE_MODEL.into(),
        messages: vec![Message::User {
            blocks: vec![
                UserBlock::Image {
                    media: "image/png".into(),
                    data: "AAAA".into(),
                },
                UserBlock::Text {
                    text: "Draw a rubber duck.".into(),
                },
            ],
        }],
        server_tools: vec![ServerTool::ImageGeneration(Box::new(Image {
            size: Some("2K".into()),
            aspect_ratio: Some("16:9".into()),
            background: Some("transparent".into()),
            output_format: Some("png".into()),
            input_image_mask: Some(ImageMask {
                media: "image/png".into(),
                data: "MMMM".into(),
            }),
            ..Image::default()
        }))],
        ..Request::default()
    };
    let body = interactions::body(&request);
    assert_eq!(body["model"], google::DEFAULT_IMAGE_MODEL);
    assert!(body["generation_config"].get("max_output_tokens").is_none());
    assert_eq!(
        body["response_format"],
        json!({
            "type": "image",
            "mime_type": "image/png",
            "background": "transparent",
            "aspect_ratio": "16:9",
            "image_size": "2K",
        })
    );
    let content = body["input"][0]["content"].as_array().unwrap();
    assert_eq!(
        content[0]["annotations"],
        json!([{ "type": "image_metadata", "reference_type": "base_image" }])
    );
    assert_eq!(
        content[2]["annotations"],
        json!([{ "type": "image_metadata", "reference_type": "mask" }])
    );

    let events = folded(&[
        json!({ "event_type": "step.start", "index": 0, "step": { "type": "model_output" } }),
        json!({
            "event_type": "step.delta",
            "index": 0,
            "delta": { "type": "image", "mime_type": "image/png", "data": "iVBORw0KGgo=" }
        }),
        json!({ "event_type": "step.stop", "index": 0 }),
        completed("completed"),
    ]);
    let opened_image = events.iter().find_map(|event| match event {
        Event::Block {
            block: Block::Image { data, .. },
            ..
        } => Some(data.as_str()),
        _ => None,
    });
    assert_eq!(opened_image, Some(""));
    let r = reply(&events);
    assert!(r.said.iter().any(|block| matches!(
        block,
        Block::Image { media, data, .. } if media == "image/png" && data == "iVBORw0KGgo="
    )));

    let offered = interactions::offered();
    let chosen = adapt::image_turn_model(Provider::Google, &offered, None).unwrap();
    assert_eq!(chosen, google::DEFAULT_IMAGE_MODEL);
}

#[test]
fn an_image_delta_without_a_media_type_fails_as_wire_error() {
    let events = folded(&[
        json!({ "event_type": "step.start", "index": 0, "step": { "type": "model_output" } }),
        json!({
            "event_type": "step.delta",
            "index": 0,
            "delta": { "type": "image", "data": "iVBORw0KGgo=" }
        }),
        completed("completed"),
    ]);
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
