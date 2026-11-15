//! Codex hosted image generation: the tool a turn names, and the picture its item folds into.
use model_wire::{Block, Event, Image, Request, ServerTool, codex};
use serde_json::json;

fn asked() -> Request {
    Request {
        model: "gpt-test".into(),
        server_tools: vec![ServerTool::ImageGeneration(Image {
            model: "gpt-image-2".into(),
            size: Some("1024x1024".into()),
            quality: None,
            background: Some("transparent".into()),
        })],
        ..Request::default()
    }
}

#[test]
fn the_codex_body_names_the_image_tool_with_what_was_asked() {
    let body = codex::body(&asked());
    let tool = json!({
        "type": "image_generation",
        "model": "gpt-image-2",
        "output_format": "png",
        "size": "1024x1024",
        "background": "transparent",
    });
    assert_eq!(body["tools"], json!([tool]));
}

#[test]
fn an_image_generation_call_folds_into_an_image_block_of_the_reply() {
    let opened = json!({ "type": "image_generation_call", "id": "ig_1", "status": "in_progress" });
    let done = json!({
        "type": "image_generation_call",
        "id": "ig_1",
        "status": "completed",
        "revised_prompt": "a duck in a pond",
        "result": "iVBORw0KGgo=",
    });
    let mut fold = codex::Fold::new("gpt-test");
    let mut events = fold.event(
        &json!({ "type": "response.output_item.added", "output_index": 0, "item": opened })
            .to_string(),
    );
    events.extend(fold.event(
        &json!({ "type": "response.output_item.done", "output_index": 0, "item": done })
            .to_string(),
    ));
    events.extend(fold.event(
        &json!({ "type": "response.completed", "response": { "model": "gpt-test", "output": [done] } })
            .to_string(),
    ));
    let Some(Event::Reply(reply)) = events.last() else {
        panic!("the stream ended without a reply: {events:?}");
    };
    let image = Block::Image {
        media: "image/png".into(),
        data: "iVBORw0KGgo=".into(),
        revised_prompt: "a duck in a pond".into(),
    };
    assert_eq!(reply.said, vec![image]);
}
