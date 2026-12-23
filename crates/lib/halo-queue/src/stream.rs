//! What a call answered as a stream tells its caller, event by event: the word for what happened and
//! one JSON value, written as an event of a text/event-stream answer, and the answer such a call
//! closes with. A reader passes over an event whose word it does not know.
use abi::role::halo::http::Response;

pub const TYPE: &str = "text/event-stream";
pub const ALIVE: &str = "alive";
pub const NOTE: &str = "note";
pub const ENDED: &str = "ended";
pub const REFUSED: &str = "refused";

const UNNAMED: &str = "message";

pub fn event(word: &str, data: &str) -> Vec<u8> {
    format!("event: {word}\ndata: {data}\n").into_bytes()
}

pub fn read(event: &[u8]) -> (String, String) {
    let text = String::from_utf8_lossy(event);
    let mut word = UNNAMED.to_owned();
    let mut lines = Vec::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("event:") {
            word = value.trim().to_owned();
        } else if let Some(value) = line.strip_prefix("data:") {
            lines.push(value.strip_prefix(' ').unwrap_or(value));
        }
    }
    (word, lines.join("\n"))
}

pub fn end() -> Vec<u8> {
    abi::encode(&Response {
        status: 200,
        headers: vec![("content-type".to_owned(), TYPE.to_owned())],
        body: Vec::new(),
    })
}
