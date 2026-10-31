//! Grida's messages read from and written as the JSON its sync client speaks.
use serde_json::{Value, json};

use super::*;

fn written(message: &Outbound) -> Value {
    serde_json::from_str(&message.text().unwrap()).unwrap()
}

#[test]
fn client_messages_read_with_their_diff_kept_as_written() {
    let connect = parse(r#"{"type":"connect","schema":"grida/1","lastClock":4}"#).unwrap();
    assert_eq!(connect, Inbound::Connect { last_clock: 4 });
    let bare = parse(r#"{"type":"connect"}"#).unwrap();
    assert_eq!(bare, Inbound::Connect { last_clock: 0 });
    let text = r#"{"type":"push","clientClock":2,"diff":{"nodes": {"a" :1}},"presence":{}}"#;
    let Inbound::Push { client_clock, diff } = parse(text).unwrap() else {
        panic!("not a push");
    };
    assert_eq!(client_clock, 2);
    assert_eq!(diff.text(), r#"{"nodes": {"a" :1}}"#);
    assert_eq!(parse(r#"{"type":"ping"}"#).unwrap(), Inbound::Ping);
    let presence = parse(r#"{"type":"presence_update","presence":{"x":1}}"#).unwrap();
    assert_eq!(presence, Inbound::PresenceUpdate);
    assert_eq!(parse(r#"{"type":"later"}"#).unwrap(), Inbound::Other);
}

#[test]
fn a_push_without_its_diff_or_clock_does_not_read() {
    assert!(parse(r#"{"type":"push","clientClock":1}"#).is_err());
    assert!(parse(r#"{"type":"push","diff":{}}"#).is_err());
    assert!(parse("not json").is_err());
}

#[test]
fn server_messages_write_as_grida_reads_them() {
    assert_eq!(
        written(&Outbound::connected(3)),
        json!({"type": "connect_ok", "clock": 3})
    );
    assert_eq!(
        written(&Outbound::emptied(3)),
        json!({"type": "connect_ok", "clock": 3, "state": {}, "scenes": []})
    );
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
        diff: Diff::parse(r#"{"nodes":{"a":1}}"#.into()).unwrap(),
    };
    assert_eq!(
        patch.text().unwrap(),
        r#"{"type":"patch","serverClock":6,"diff":{"nodes":{"a":1}}}"#
    );
    assert_eq!(written(&Outbound::Pong), json!({"type": "pong"}));
    assert_eq!(
        written(&Outbound::error("unavailable", "gone")),
        json!({"type": "error", "code": "unavailable", "message": "gone"})
    );
}

#[test]
fn a_diff_that_is_no_json_is_refused() {
    assert!(Diff::parse("{nodes".into()).is_none());
}
