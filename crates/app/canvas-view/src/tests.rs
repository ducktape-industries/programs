//! The view over a test host: the page's room socket accepted and joined to the document files
//! hold at the room's path.
use files::{BlobId, Contents, EntryInfo, Node, Reply};
use serde_json::{Value, json};
use view::testing::TestAppContext;
use view::wire::{self, Event, WebCommand};

use super::*;

const SNAPSHOT: BlobId = BlobId::Sha256([5; 32]);

fn handler(cx: &TestAppContext) -> u32 {
    let wire::Node::Web {
        serves,
        on_socket: Some(handler),
        ..
    } = cx.node("grida")
    else {
        panic!("no serving web piece: {:?}", cx.root());
    };
    assert_eq!(serves, &[ROOMS.to_owned()]);
    *handler
}

fn commands(cx: &TestAppContext) -> Vec<WebCommand> {
    let wire::Node::Web { commands, .. } = cx.node("grida") else {
        panic!("no web piece: {:?}", cx.root());
    };
    commands.clone()
}

fn settle(cx: &mut TestAppContext, event: SocketEvent) -> Vec<WebCommand> {
    let handler = handler(cx);
    let mut report = cx.tick(vec![Event::WebSocket {
        handler,
        socket: 1,
        event,
    }]);
    let mut seen = commands(cx);
    while report.busy || report.requests > 0 {
        report = cx.tick(Vec::new());
        seen.extend(commands(cx));
    }
    seen
}

fn sent(commands: &[WebCommand]) -> Vec<Value> {
    commands
        .iter()
        .filter_map(|command| match command {
            WebCommand::SocketSend { socket: 1, text } => Some(serde_json::from_str(text).unwrap()),
            _ => None,
        })
        .collect()
}

fn opened(file: Option<&'static str>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::Stat { path, at: None } if path == path_of(ROOM) => {
                let entry = file.map(|text| EntryInfo {
                    path,
                    node: Node::File {
                        file: BlobId::Sha256([6; 32]),
                        size: text.len() as u64,
                        exec: false,
                    },
                    meta: Default::default(),
                });
                Ok(Reply::Stat {
                    snapshot: Some(SNAPSHOT),
                    entry,
                })
            }
            files::Query::Read { path, at, .. } if path == path_of(ROOM) => {
                assert_eq!(at, Some(SNAPSHOT));
                let bytes = file.unwrap_or_default().as_bytes().to_vec();
                Ok(Reply::Contents(Contents {
                    snapshot: SNAPSHOT,
                    size: bytes.len() as u64,
                    offset: 0,
                    bytes,
                    eof: true,
                }))
            }
            other => panic!("unexpected query: {other:?}"),
        });
    cx.open::<Canvas>();
    cx.run_until_parked();
    let url = format!("{ROOMS}{ROOM}?schema=1");
    let accepted = settle(&mut cx, SocketEvent::Opened { url });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    cx
}

fn connect(cx: &mut TestAppContext) -> Vec<WebCommand> {
    let text = r#"{"type":"connect","lastClock":0}"#;
    settle(cx, SocketEvent::Text(text.into()))
}

#[test]
fn a_room_url_names_its_room_by_a_file_name() {
    assert_eq!(
        room_of(&format!("{ROOMS}main?x=1")).as_deref(),
        Some("main")
    );
    assert_eq!(room_of(&format!("{ROOMS}a-1/")).as_deref(), Some("a-1"));
    assert_eq!(room_of(ROOMS), None);
    assert_eq!(room_of(&format!("{ROOMS}..%2Fx")), None);
    assert_eq!(room_of("wss://elsewhere/room/main"), None);
    assert_eq!(path_of("main"), "/shared/grida/main.json");
}

#[test]
fn a_page_joining_a_room_gets_the_document_its_file_holds() {
    let file = r#"{"clock":3,"nodes":{"a":{"type":"rect"}},"scenes":["s"]}"#;
    let mut cx = opened(Some(file));
    let whole = json!({"type": "connect_ok", "clock": 3, "state": {"a": {"type": "rect"}}, "scenes": ["s"]});
    assert_eq!(sent(&connect(&mut cx)), [whole]);
}

#[test]
fn a_page_joining_a_room_with_no_file_gets_an_empty_document() {
    let mut cx = opened(None);
    let empty = json!({"type": "connect_ok", "clock": 0, "state": {}, "scenes": []});
    assert_eq!(sent(&connect(&mut cx)), [empty]);
}

#[test]
fn a_file_that_holds_no_document_turns_the_page_away() {
    let mut cx = opened(Some("not json"));
    let turned = connect(&mut cx);
    let said = sent(&turned);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0]["type"], "error");
    assert!(turned.contains(&WebCommand::SocketClose(1)));
}

#[test]
fn a_closed_socket_forgets_its_room_and_a_stray_message_closes_its_socket() {
    let mut cx = opened(None);
    settle(&mut cx, SocketEvent::Closed);
    let stray = settle(&mut cx, SocketEvent::Text(r#"{"type":"ping"}"#.into()));
    assert_eq!(stray, [WebCommand::SocketClose(1)]);
}
