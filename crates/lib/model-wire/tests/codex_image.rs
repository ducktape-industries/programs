//! Codex hosted image generation: the tool a turn names, and the picture its item folds into.
use model_wire::{Block, Event, Image, ImageMask, Request, ServerTool, codex};
use serde_json::{Value, json};

fn asked(image: Image) -> Request {
    Request {
        model: "gpt-test".into(),
        server_tools: vec![ServerTool::ImageGeneration(Box::new(image))],
        ..Request::default()
    }
}

fn folded(done: Value) -> Vec<Block> {
    let opened = json!({ "type": "image_generation_call", "id": "ig_1", "status": "in_progress" });
    let mut fold = codex::Fold::new("gpt-test");
    let mut events = fold.event(
        &json!({ "type": "response.output_item.added", "output_index": 0, "item": opened })
            .to_string(),
    );
    events.extend(
        fold.event(
            &json!({ "type": "response.output_item.done", "output_index": 0, "item": done })
                .to_string(),
        ),
    );
    events.extend(fold.event(
        &json!({ "type": "response.completed", "response": { "model": "gpt-test", "output": [done] } })
            .to_string(),
    ));
    let Some(Event::Reply(reply)) = events.last() else {
        panic!("the stream ended without a reply: {events:?}");
    };
    reply.said.clone()
}

fn drawn(output_format: Option<&str>) -> Value {
    let mut done = json!({
        "type": "image_generation_call",
        "id": "ig_1",
        "status": "completed",
        "revised_prompt": "a duck in a pond",
        "result": "iVBORw0KGgo=",
    });
    if let Some(format) = output_format {
        done["output_format"] = json!(format);
    }
    done
}

#[test]
fn the_image_model_defaults_to_flare_without_changing_the_turn_model() {
    let body = codex::body(&asked(Image {
        size: Some("1024x1024".into()),
        background: Some("transparent".into()),
        ..Image::default()
    }));
    let tool = json!({
        "type": "image_generation",
        "model": "gpt-image-2.5-flare",
        "output_format": "png",
        "size": "1024x1024",
        "background": "transparent",
    });
    assert_eq!(body["model"], "gpt-test");
    assert_eq!(body["tools"], json!([tool]));
}

#[test]
fn every_option_asked_reaches_the_image_tool_and_the_mask_goes_as_a_data_url() {
    let body = codex::body(&asked(Image {
        size: Some("1024x1536".into()),
        quality: Some("high".into()),
        background: Some("opaque".into()),
        action: Some("edit".into()),
        model: Some("gpt-image-test".into()),
        moderation: Some("low".into()),
        input_fidelity: Some("high".into()),
        output_format: Some("webp".into()),
        output_compression: Some(80),
        input_image_mask: Some(ImageMask {
            media: "image/png".into(),
            data: "iVBORw0KGgo=".into(),
        }),
        ..Image::default()
    }));
    let tool = json!({
        "type": "image_generation",
        "size": "1024x1536",
        "quality": "high",
        "background": "opaque",
        "action": "edit",
        "model": "gpt-image-test",
        "moderation": "low",
        "input_fidelity": "high",
        "output_format": "webp",
        "output_compression": 80,
        "input_image_mask": { "image_url": "data:image/png;base64,iVBORw0KGgo=" },
    });
    assert_eq!(body["model"], "gpt-test");
    assert_eq!(body["tools"], json!([tool]));
}

#[test]
fn an_image_generation_call_folds_into_an_image_block_of_the_format_it_says() {
    for (said, media) in [
        (None, "image/png"),
        (Some("png"), "image/png"),
        (Some("jpeg"), "image/jpeg"),
        (Some("webp"), "image/webp"),
        (Some("svg"), "image/svg+xml"),
    ] {
        let image = Block::Image {
            media: media.into(),
            data: "iVBORw0KGgo=".into(),
            revised_prompt: "a duck in a pond".into(),
        };
        assert_eq!(folded(drawn(said)), vec![image], "{said:?}");
    }
}
