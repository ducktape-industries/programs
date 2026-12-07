//! The view over a test host: the page's room socket accepted and joined to the document files
//! hold at the room's path.
use files::{BlobId, Contents, EntryInfo, Node, Reply};
use serde_json::{Value, json};
use view::methods::Framed;
use view::testing::{StreamSender, TestAppContext};
use view::wire::{self, Event, WebCommand};

use super::*;

const SNAPSHOT: BlobId = BlobId::Sha256([5; 32]);

const EDITOR: &str = "grida-main";

fn handler(cx: &TestAppContext, key: &str) -> u32 {
    let wire::Node::Web {
        serves,
        on_socket: Some(handler),
        ..
    } = cx.node(key)
    else {
        panic!("no serving web piece: {:?}", cx.root());
    };
    assert_eq!(serves, &[ROOMS.to_owned()]);
    *handler
}

fn commands(cx: &TestAppContext, key: &str) -> Vec<WebCommand> {
    let wire::Node::Web { commands, .. } = cx.node(key) else {
        panic!("no web piece: {:?}", cx.root());
    };
    commands.clone()
}

fn settle(cx: &mut TestAppContext, event: SocketEvent) -> Vec<WebCommand> {
    settle_at(cx, EDITOR, event)
}

fn settle_at(cx: &mut TestAppContext, key: &str, event: SocketEvent) -> Vec<WebCommand> {
    let handler = handler(cx, key);
    let mut report = cx.tick(vec![Event::WebSocket {
        handler,
        socket: 1,
        event,
        at_micros: 0,
    }]);
    let mut seen = commands(cx, key);
    while report.busy || report.requests > 0 {
        report = cx.tick(Vec::new());
        seen.extend(commands(cx, key));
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

const FRAMED: &str = r#"{"clock":1,"nodes":{"__doc_meta__":{"links":{"s":["f1"]}},"f1":{"type":"container","name":"One","layout_target_width":400,"layout_target_height":200}},"scenes":["s"]}"#;

fn in_a_page(route: &str) -> (TestAppContext, StreamSender<FrameGiven>) {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::Stat { path, at: None } if path == path_of("plan") => {
                let node = Node::File {
                    file: BlobId::Sha256([6; 32]),
                    size: FRAMED.len() as u64,
                    exec: false,
                };
                let entry = EntryInfo {
                    path,
                    node,
                    meta: Default::default(),
                };
                Ok(Reply::Stat {
                    snapshot: Some(SNAPSHOT),
                    entry: Some(entry),
                })
            }
            files::Query::Read { path, .. } if path == path_of("plan") => {
                Ok(Reply::Contents(Contents {
                    snapshot: SNAPSHOT,
                    size: FRAMED.len() as u64,
                    offset: 0,
                    bytes: FRAMED.as_bytes().to_vec(),
                    eof: true,
                }))
            }
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host().handle::<FrameTell>(|_| Ok(()));
    let routes = cx.host().stream::<HostRoute>();
    let framed = cx.host().stream::<FrameGiven>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send(route.to_owned());
    framed.send(Framed {
        given: Vec::new(),
        hears: true,
    });
    cx.run_until_parked();
    let wire::Node::Web {
        on_socket: Some(handler),
        ..
    } = cx.node("grida-viewer-plan").clone()
    else {
        panic!("no viewer: {:?}", cx.root());
    };
    let url = format!("{VIEWS}plan");
    let mut report = cx.tick(vec![Event::WebSocket {
        handler,
        socket: 1,
        event: SocketEvent::Opened { url },
        at_micros: 0,
    }]);
    while report.busy || report.requests > 0 {
        report = cx.tick(Vec::new());
    }
    (cx, framed)
}

#[test]
fn a_frame_link_names_its_file_and_the_frame_after_it() {
    let frame = |route| {
        let (path, frame) = file_and_frame(route);
        (path.to_owned(), frame)
    };
    let plan = "/shared/grida/plan.grida".to_owned();
    assert_eq!(frame("/shared/grida/plan.grida"), (plan.clone(), None));
    assert_eq!(frame("/shared/grida/plan.grida/"), (plan.clone(), None));
    assert_eq!(
        frame("/shared/grida/plan.grida/f1"),
        (plan, Some("f1".to_owned()))
    );
    assert_eq!(
        frame("/shared/a.grida.d/x.grida/f1"),
        (
            "/shared/a.grida.d/x.grida".to_owned(),
            Some("f1".to_owned())
        )
    );
}

#[test]
fn a_frame_drawn_in_a_page_that_hears_it_shows_that_frame_alone_at_its_shape() {
    let (mut cx, framed) = in_a_page("/shared/grida/plan.grida/f1");
    assert!(cx.find("grida-plan").is_none(), "no editor in a page");
    assert!(
        cx.find("canvas/previous").is_none(),
        "no frame bar in a page"
    );
    assert_eq!(cx.style("canvas/in-place").aspect_ratio, Some(2.));
    assert!(
        cx.find("canvas/open").is_none(),
        "live in place, the canvas takes its own presses"
    );
    framed.send(Framed::default());
    cx.run_until_parked();
    assert!(
        cx.find("canvas/previous").is_some(),
        "a view nobody hears draws as it does in a pane"
    );
}

const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

fn kept(path: String, bytes: &[u8]) -> Reply {
    let node = Node::File {
        file: BlobId::Sha256([bytes.len() as u8; 32]),
        size: bytes.len() as u64,
        exec: false,
    };
    let entry = EntryInfo {
        path,
        node,
        meta: Default::default(),
    };
    Reply::Stat {
        snapshot: Some(SNAPSHOT),
        entry: Some(entry),
    }
}

fn contents(bytes: &[u8]) -> Reply {
    Reply::Contents(Contents {
        snapshot: SNAPSHOT,
        size: bytes.len() as u64,
        offset: 0,
        bytes: bytes.to_vec(),
        eof: true,
    })
}

#[test]
fn a_frame_shown_still_draws_its_kept_picture_and_runs_no_viewer() {
    let mut cx = TestAppContext::new();
    let picture = canvas_files::picture_of("plan", "f1");
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::Stat { path, at: None } if path == path_of("plan") => {
                Ok(kept(path, FRAMED.as_bytes()))
            }
            files::Query::Stat { path, at: None } if path == picture => Ok(kept(path, PICTURE)),
            files::Query::Read { path, .. } if path == path_of("plan") => {
                Ok(contents(FRAMED.as_bytes()))
            }
            files::Query::Read { path, .. } if path == picture => Ok(contents(PICTURE)),
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host().handle::<FrameTell>(|_| Ok(()));
    let routes = cx.host().stream::<HostRoute>();
    let framed = cx.host().stream::<FrameGiven>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send("/shared/grida/plan.grida/f1".to_owned());
    framed.send(Framed {
        given: view::Given {
            still: true,
            ..view::Given::default()
        }
        .to_bytes(),
        hears: true,
    });
    cx.run_until_parked();
    assert!(
        cx.find("grida-viewer-plan").is_none(),
        "a still runs no viewer"
    );
    assert!(cx.find("canvas/picture").is_some(), "{:?}", cx.root());
    cx.simulate_click("canvas/open");
    cx.run_until_parked();
    let asked = FrameAsking {
        kind: view::ASK_TO_OPEN.to_owned(),
        body: Vec::new(),
    };
    assert_eq!(
        cx.host().requests::<FrameTell>(),
        [asked],
        "a press on a still asks its embedder to open the canvas"
    );
    assert_eq!(cx.style("canvas/in-place").aspect_ratio, Some(2.));
}

#[test]
fn a_still_holds_only_the_room_it_is_routed_to() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(|query| match query {
            files::Query::Stat { path, at: None } => Ok(kept(path, FRAMED.as_bytes())),
            files::Query::Read { .. } => Ok(contents(FRAMED.as_bytes())),
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host().handle::<FrameTell>(|_| Ok(()));
    let routes = cx.host().stream::<HostRoute>();
    let framed = cx.host().stream::<FrameGiven>();
    let canvas = cx.open::<Canvas>();
    cx.run_until_parked();
    framed.send(Framed {
        given: view::Given {
            still: true,
            ..view::Given::default()
        }
        .to_bytes(),
        hears: true,
    });
    cx.run_until_parked();
    let held = |cx: &mut TestAppContext| cx.update(&canvas, |view, _, _| view.held.clone());
    assert_eq!(held(&mut cx), None, "a still not yet routed holds no room");
    routes.send("/shared/grida/plan.grida/f1".to_owned());
    cx.run_until_parked();
    assert_eq!(held(&mut cx).as_deref(), Some("plan"));
    routes.send("/shared/grida/other.grida/f1".to_owned());
    cx.run_until_parked();
    assert_eq!(
        held(&mut cx).as_deref(),
        Some("other"),
        "routed elsewhere, it holds the room it moved to"
    );
    let left_quiet = cx.update(&canvas, |view, _, _| {
        view.rooms.get("plan").is_none_or(Room::is_quiet)
    });
    assert!(left_quiet, "and lets the room it left go");
}

#[test]
fn a_frame_gone_from_its_canvas_says_so_in_its_place() {
    let (cx, _framed) = in_a_page("/shared/grida/plan.grida/f2");
    assert!(cx.find("canvas/gone").is_some());
    assert!(cx.find("canvas/in-place").is_none());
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
    assert_eq!(path_of("main"), "/shared/grida/main.grida");
}

#[test]
fn a_files_path_opens_as_the_room_whose_file_it_is() {
    assert_eq!(room_at("/shared/grida/plan.grida").as_deref(), Some("plan"));
    let elsewhere = room_at("/home/eddy/a b.grida").unwrap();
    assert_eq!(path_of(&elsewhere), "/home/eddy/a b.grida");
    assert_eq!(room_of(&format!("{ROOMS}{elsewhere}")), Some(elsewhere));
    let underscored = room_at("/shared/grida/_x.grida").unwrap();
    assert_eq!(path_of(&underscored), "/shared/grida/_x.grida");
    assert_eq!(room_at("/shared/grida/plan.json"), None);
    assert_eq!(room_at("shared/grida/plan.grida"), None);
    let main: String = "/shared/grida/main.grida"
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(room_of(&format!("{ROOMS}_{main}")), None);
    assert_eq!(room_of(&format!("{ROOMS}_2F")), None);
}

#[test]
fn a_canvas_link_the_app_opens_shows_that_canvas() {
    let mut cx = TestAppContext::new();
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    let page = |cx: &TestAppContext, key: &str| match cx.node(key) {
        wire::Node::Web { url, .. } => url.clone(),
        other => panic!("no web piece: {other:?}"),
    };
    assert_eq!(page(&cx, EDITOR), "https://grida.co/canvas?room=main");
    assert_eq!(page(&cx, "grida-viewer-main"), viewer::page("main"));
    routes.send("/shared/grida/plan.grida".to_owned());
    cx.run_until_parked();
    assert_eq!(page(&cx, "grida-viewer-plan"), viewer::page("plan"));
    assert!(
        cx.find("grida-viewer-main").is_none(),
        "the host opens a piece once by its key, so each room's viewer is its own piece"
    );
    assert!(
        cx.find("grida-plan").is_none(),
        "a routed canvas opens in the viewer"
    );
    cx.simulate_click("canvas/edit");
    cx.run_until_parked();
    assert_eq!(page(&cx, "grida-plan"), "https://grida.co/canvas?room=plan");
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

#[test]
fn the_page_reaches_a_canvas_outside_the_folder_only_while_it_is_the_one_opened() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::Stat { at: None, .. } => Ok(Reply::Stat {
                snapshot: Some(SNAPSHOT),
                entry: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    let elsewhere = room_at("/home/eddy/a.grida").unwrap();
    let url = format!("{ROOMS}{elsewhere}");
    let refused = settle(&mut cx, SocketEvent::Opened { url: url.clone() });
    assert_eq!(refused, [WebCommand::SocketClose(1)]);
    routes.send("/home/eddy/a.grida".to_owned());
    cx.run_until_parked();
    cx.simulate_click("canvas/edit");
    cx.run_until_parked();
    let accepted = settle_at(
        &mut cx,
        &format!("grida-{elsewhere}"),
        SocketEvent::Opened { url },
    );
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
}

#[test]
fn a_page_of_the_room_routed_to_never_speaks_for_the_room_before() {
    let file = r#"{"clock":3,"nodes":{"a":{"type":"rect"}},"scenes":["s"]}"#;
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::Stat { path, at: None } if path == path_of(ROOM) => {
                let node = Node::File {
                    file: BlobId::Sha256([6; 32]),
                    size: file.len() as u64,
                    exec: false,
                };
                let entry = EntryInfo {
                    path,
                    node,
                    meta: Default::default(),
                };
                Ok(Reply::Stat {
                    snapshot: Some(SNAPSHOT),
                    entry: Some(entry),
                })
            }
            files::Query::Read { path, .. } if path == path_of(ROOM) => {
                Ok(Reply::Contents(Contents {
                    snapshot: SNAPSHOT,
                    size: file.len() as u64,
                    offset: 0,
                    bytes: file.as_bytes().to_vec(),
                    eof: true,
                }))
            }
            files::Query::Stat { at: None, .. } => Ok(Reply::Stat {
                snapshot: Some(SNAPSHOT),
                entry: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    let main = format!("{ROOMS}{ROOM}");
    let accepted = settle(&mut cx, SocketEvent::Opened { url: main });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    connect(&mut cx);
    routes.send("/shared/grida/plan.grida".to_owned());
    cx.run_until_parked();
    cx.simulate_click("canvas/edit");
    cx.run_until_parked();
    let plan = format!("{ROOMS}plan");
    let accepted = settle_at(&mut cx, "grida-plan", SocketEvent::Opened { url: plan });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    let text = r#"{"type":"connect","lastClock":0}"#;
    let joined = settle_at(&mut cx, "grida-plan", SocketEvent::Text(text.into()));
    let empty = json!({"type": "connect_ok", "clock": 0, "state": {}, "scenes": []});
    assert_eq!(sent(&joined), [empty], "plan's page joins plan, not main");
}
