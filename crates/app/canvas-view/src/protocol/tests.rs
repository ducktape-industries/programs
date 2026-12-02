//! Grida's messages read from and written as the JSON its sync client speaks.
use serde_json::{Value, json};

use super::*;
use crate::document::NodeOp;

fn written(message: &Outbound) -> Value {
    serde_json::from_str(&message.text().unwrap()).unwrap()
}

#[test]
fn client_messages_read_with_their_diff() {
    let connect = parse(r#"{"type":"connect","schema":"grida/1","lastClock":4}"#).unwrap();
    assert_eq!(connect, Inbound::Connect { last_clock: 4 });
    let bare = parse(r#"{"type":"connect"}"#).unwrap();
    assert_eq!(bare, Inbound::Connect { last_clock: 0 });
    let text =
        r#"{"type":"push","clientClock":2,"diff":{"nodes":{"a":{"op":"remove"}}},"presence":{}}"#;
    let Inbound::Push { client_clock, diff } = parse(text).unwrap() else {
        panic!("not a push");
    };
    assert_eq!(client_clock, 2);
    assert_eq!(diff.nodes.get("a"), Some(&NodeOp::Remove));
    assert_eq!(parse(r#"{"type":"ping"}"#).unwrap(), Inbound::Ping);
    let presence = parse(r#"{"type":"presence_update","presence":{"x":1}}"#).unwrap();
    assert_eq!(presence, Inbound::PresenceUpdate);
    assert_eq!(parse(r#"{"type":"later"}"#).unwrap(), Inbound::Other);
}

#[test]
fn a_push_without_a_diff_grida_writes_or_its_clock_does_not_read() {
    assert!(parse(r#"{"type":"push","clientClock":1}"#).is_err());
    assert!(parse(r#"{"type":"push","diff":{}}"#).is_err());
    let unknown = r#"{"type":"push","clientClock":1,"diff":{"nodes":{"a":{"op":"grow"}}}}"#;
    assert!(parse(unknown).is_err());
    assert!(parse("not json").is_err());
}

#[test]
fn server_messages_write_as_grida_reads_them() {
    let document = Document {
        clock: 3,
        nodes: serde_json::from_value(json!({"a": {"type": "rect"}})).unwrap(),
        scenes: vec!["s".into()],
    };
    let whole = json!({"type": "connect_ok", "clock": 3, "state": {"a": {"type": "rect"}}, "scenes": ["s"]});
    assert_eq!(written(&Outbound::joined(&document)), whole);
    let ok = Outbound::PushOk {
        server_clock: 5,
        client_clock: 2,
        result: Verdict::Commit,
    };
    assert_eq!(
        written(&ok),
        json!({"type": "push_ok", "serverClock": 5, "clientClock": 2, "result": "commit"})
    );
    let patch = Outbound::Patch {
        server_clock: 6,
        diff: serde_json::from_value(json!({"nodes": {"a": {"op": "remove"}}})).unwrap(),
    };
    assert_eq!(
        written(&patch),
        json!({"type": "patch", "serverClock": 6, "diff": {"nodes": {"a": {"op": "remove"}}}})
    );
    assert_eq!(written(&Outbound::Pong), json!({"type": "pong"}));
    assert_eq!(
        written(&Outbound::error("unavailable", "gone")),
        json!({"type": "error", "code": "unavailable", "message": "gone"})
    );
}
