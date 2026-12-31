//! OpenAI's hosted image generation: the tool a turn names, and the picture its item folds into.
use model_adapter_trait::events::Fold as _;
use model_wire::{Block, Class, Event, Image, ImageMask, Lane, Request, ServerTool};
use openai_responses::{self as codex, Fold};
use serde_json::{Value, json};

fn asked(image: Image) -> Request {
    Request {
        model: "gpt-test".into(),
        server_tools: vec![ServerTool::ImageGeneration(Box::new(image))],
        ..Request::default()
    }
}

fn folded(done: Value) -> Vec<Block> {
    let events = events(done);
    let Some(Event::Reply(reply)) = events.last() else {
        panic!("the stream ended without a reply: {events:?}");
    };
    reply.said.clone()
}

fn events(done: Value) -> Vec<Event> {
    let opened = json!({ "type": "image_generation_call", "id": "ig_1", "status": "in_progress" });
    let mut fold = Fold::begun(Lane::of(codex::PROVIDER, "gpt-test"));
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
    events
}

fn undrawn(error: Value) -> Value {
    json!({
        "type": "image_generation_call",
        "id": "ig_1",
        "status": "failed",
        "result": null,
        "error": error,
    })
}

fn stopped_by_moderation() -> Value {
    json!({
        "type": "image_generation_user_error",
        "code": "moderation_blocked",
        "message": "Your request was rejected by the safety system.",
        "param": null,
        "moderation_details": { "moderation_stage": "output", "categories": ["violence"] },
    })
}

fn says_what_moderation_said(message: &str) {
    for said in [
        "moderation_blocked: Your request was rejected by the safety system.",
        "\"moderation_stage\":\"output\"",
        "\"categories\":[\"violence\"]",
    ] {
        assert!(message.contains(said), "{message}");
    }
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
            ..ImageMask::default()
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

#[test]
fn a_drawing_moderation_stopped_is_refused_in_openais_code_words_and_details() {
    let said = folded(undrawn(stopped_by_moderation()));
    let [Block::Undrawn { class, message }] = said.as_slice() else {
        panic!("a drawing that came to nothing: {said:?}");
    };
    assert_eq!(*class, Class::Refused);
    says_what_moderation_said(message);
}

#[test]
fn a_drawing_error_that_blames_nothing_asked_is_openais_failure() {
    let error = json!({ "type": "server_error", "code": null, "message": "try later" });
    let block = Block::Undrawn {
        class: Class::Overloaded,
        message: "server_error: try later".into(),
    };
    assert_eq!(folded(undrawn(error)), vec![block]);
}

#[test]
fn a_failed_drawing_openai_gives_no_reason_for_says_its_status_and_so() {
    let mut empty = undrawn(Value::Null);
    empty["result"] = json!("");
    let mut bare = undrawn(Value::Null);
    let fields = bare.as_object_mut().unwrap();
    fields.remove("result");
    fields.remove("error");
    for done in [undrawn(Value::Null), empty, bare] {
        let block = Block::Undrawn {
            class: Class::Provider,
            message: "the image call's status is failed, with no reason given".into(),
        };
        assert_eq!(folded(done.clone()), vec![block], "{done}");
    }
}

#[test]
fn a_call_opens_as_a_picture_with_nothing_in_it_and_one_with_a_result_is_drawn_whatever_its_status()
{
    let opened = Event::Block {
        index: 0,
        block: Block::Image {
            media: "image/png".into(),
            data: String::new(),
            revised_prompt: String::new(),
        },
    };
    assert_eq!(events(undrawn(Value::Null))[0], opened);
    let mut generating = drawn(None);
    generating["status"] = json!("generating");
    assert_eq!(folded(generating), folded(drawn(None)));
}

#[test]
fn a_reply_moderation_ends_is_refused_with_its_details_streamed_or_whole() {
    let error = stopped_by_moderation();
    let failed = json!({ "type": "response.failed", "response": { "error": error } });
    let nested = json!({ "type": "error", "error": error });
    for event in [failed, nested] {
        let mut events =
            Fold::begun(Lane::of(codex::PROVIDER, "gpt-test")).event(&event.to_string());
        let Some(Event::Failed(failure)) = events.pop() else {
            panic!("{event} fails the reply");
        };
        assert_eq!(failure.class, Class::Refused);
        says_what_moderation_said(&failure.message);
    }
    let body = json!({ "error": error }).to_string();
    let failure = codex::refused(400, &[], body.as_bytes(), 0);
    assert_eq!(failure.class, Class::Refused);
    says_what_moderation_said(&failure.message);
}
