//! A PDF in a request: each provider's adapter sends it as that provider's document, and a refusal
//! that names one reads as the class harness asks again on with words in the PDF's place.
use model_wire::adapt::{self, Ask, Credential, Provider};
use model_wire::{
    Class, Lane, Message, PDF, Request, Shown, UserBlock, anthropic, codex, google, interactions,
};
use serde_json::{Value, json};

const DATA: &str = "JVBERi0xLjc=";

fn request(model: &str) -> Request {
    let image = UserBlock::Image {
        media: PDF.into(),
        data: DATA.into(),
    };
    let blocks = vec![
        UserBlock::Text {
            text: "What does it say?".into(),
        },
        image,
    ];
    Request {
        model: model.into(),
        max_tokens: 100,
        messages: vec![Message::User { blocks }],
        ..Request::default()
    }
}

fn holds(value: &Value, wanted: &Value) -> bool {
    let within = match value {
        Value::Array(items) => items.iter().any(|item| holds(item, wanted)),
        Value::Object(fields) => fields.values().any(|field| holds(field, wanted)),
        _ => false,
    };
    within || value == wanted
}

fn spelled(provider: Provider, credential: Credential, model: &str) -> Value {
    let spelled = adapt::spell(provider, &Ask::Turn, &request(model), credential).unwrap();
    serde_json::from_slice(&spelled.body).unwrap()
}

#[test]
fn each_provider_is_sent_a_pdf_as_its_own_document() {
    let claude = json!({
        "type": "document",
        "source": { "type": "base64", "media_type": PDF, "data": DATA },
    });
    let mut said = spelled(Provider::Anthropic, Credential::Key, "claude-opus-5");
    let marked = said["messages"][0]["content"][1]
        .as_object_mut()
        .expect("the PDF follows the words");
    marked.remove("cache_control");
    assert!(holds(&said, &claude), "{said}");
    let openai = json!({
        "type": "input_file",
        "filename": "document.pdf",
        "file_data": format!("data:application/pdf;base64,{DATA}"),
    });
    let said = codex::body(&request("gpt-test"));
    assert!(holds(&said, &openai), "{said}");
    let keyed = json!({ "inlineData": { "mimeType": PDF, "data": DATA } });
    let said = spelled(Provider::Google, Credential::Key, "gemini-test");
    assert!(holds(&said, &keyed), "{said}");
    let planned = json!({ "type": "document", "mime_type": PDF, "data": DATA });
    let said = spelled(Provider::Google, Credential::Login, "gemini-test");
    assert!(holds(&said, &planned), "{said}");
}

#[test]
fn a_tool_result_carries_a_pdf_as_a_document() {
    let mut asked = request("claude-opus-5");
    let use_of_it = model_wire::Block::ToolUse {
        id: "toolu_1".into(),
        name: "screenshot".into(),
        input: "{}".into(),
    };
    asked.messages = vec![
        Message::Assistant {
            lane: Lane::of(anthropic::PROVIDER, "claude-opus-5"),
            blocks: vec![use_of_it],
        },
        Message::User {
            blocks: vec![UserBlock::Result {
                call: "toolu_1".into(),
                failed: false,
                content: vec![Shown::Image {
                    media: PDF.into(),
                    data: DATA.into(),
                }],
            }],
        },
    ];
    let said = anthropic::body(&asked, anthropic::Ask::Turn);
    assert!(holds(&said, &json!("document")), "{said}");
    assert!(!holds(&said, &json!("image")), "{said}");
}

#[test]
fn a_refusal_that_names_a_pdf_is_over_the_pictures_of_the_request() {
    let claude = json!({ "error": {
        "type": "invalid_request_error",
        "message": "messages.0.content.1.document.source.base64.data: A maximum of 100 PDF pages may be provided.",
    }});
    let refused = anthropic::refused(400, &[], claude.to_string().as_bytes(), 0);
    assert_eq!(refused.class, Class::Pictures);
    let openai = json!({ "error": {
        "type": "invalid_request_error",
        "code": "invalid_value",
        "message": "Invalid 'input[1].content[1]': 'input_file' is not supported.",
    }});
    let refused = codex::refused(400, &[], openai.to_string().as_bytes(), 0);
    assert_eq!(refused.class, Class::Pictures);
    let streamed = json!({ "type": "response.failed", "response": { "error": {
        "code": "invalid_value",
        "message": "The PDF could not be read.",
    }}});
    let events = codex::Fold::new("gpt-test").event(&streamed.to_string());
    let Some(model_wire::Event::Failed(failure)) = events.last() else {
        panic!("the reply fails: {events:?}");
    };
    assert_eq!(failure.class, Class::Pictures);
    let gemini = json!({ "error": {
        "status": "INVALID_ARGUMENT",
        "message": "The document has no pages.",
    }});
    let refused = google::refused(400, &[], gemini.to_string().as_bytes(), 0);
    assert_eq!(refused.class, Class::Pictures);
    let ended = json!({
        "event_type": "interaction.completed",
        "interaction": { "status": "failed", "error": { "message": "Unsupported PDF." } },
    });
    let events = interactions::Fold::new("gemini-test").event(&ended.to_string());
    let Some(model_wire::Event::Failed(failure)) = events.last() else {
        panic!("the interaction fails: {events:?}");
    };
    assert_eq!(failure.class, Class::Pictures);
}
