//! speech's placed code without a halo: how the service is asked, and how its answer or refusal
//! reads.
use abi::role::halo::http::{Method, Response};
use serde_json::{Value, json};

use crate::head;

fn answered(status: u16, body: Value) -> Response {
    Response {
        status,
        headers: vec![("content-type".into(), "application/json".into())],
        body: serde_json::to_vec(&body).unwrap(),
    }
}

#[test]
fn the_service_is_asked_at_its_url_with_its_key_and_the_opened_offer() {
    let asked = head("https://api.example.org/v1/live/sessions", "sk-1");
    assert_eq!(asked.method, Method::Post);
    assert_eq!(asked.target, "https://api.example.org/v1/live/sessions");
    assert!(
        asked
            .headers
            .contains(&("authorization".into(), "Bearer sk-1".into()))
    );
    let body = speech::body(r#"{"model":"gpt-live-1"}"#, "v=0 offer").unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body,
        json!({
            "session": { "model": "gpt-live-1" },
            "transport": { "type": "webrtc", "sdp": "v=0 offer" },
        })
    );
}

#[test]
fn the_service_answers_its_session_and_answer_sdp_or_refuses_in_its_words() {
    let opened = json!({
        "session": { "id": "sess_1" },
        "transport": { "type": "webrtc", "sdp": "v=0 answer" },
    });
    assert_eq!(
        speech::created(&answered(201, opened)),
        Ok(("sess_1".to_owned(), "v=0 answer".to_owned()))
    );
    let refused = json!({ "error": { "message": "Incorrect API key" } });
    assert_eq!(
        speech::created(&answered(401, refused)),
        Err("the service answered 401: Incorrect API key".to_owned())
    );
    let unnamed = speech::created(&answered(200, json!({ "session": {} })));
    assert_eq!(
        unnamed,
        Err("the service answered no session id and answer sdp".to_owned())
    );
}
