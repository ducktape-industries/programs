//! The view over a test host: the page's room socket accepted, joined and pushed to, the
//! socket commands read from each frame the view sends.
use ::canvas::{Entry, Reply};
use serde_json::{Value, json};
use view::testing::{TestAppContext, applied};
use view::wire::{self, Event, WebCommand};

use super::*;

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

fn settle_all(cx: &mut TestAppContext) -> Vec<WebCommand> {
    let mut report = cx.tick(Vec::new());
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

fn opened() -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<::canvas::Canvas>>(|query| match query {
            ::canvas::Query::Clock { room } if room == "main" => Ok(Reply::Clock(1)),
            ::canvas::Query::Since { room, after: 0 } if room == "main" => {
                Ok(Reply::Entries(vec![Entry {
                    clock: 1,
                    diff: r#"{"a":1}"#.into(),
                }]))
            }
            other => panic!("unexpected query: {other:?}"),
        });
    cx.open::<Canvas>();
    cx.run_until_parked();
    let url = format!("{ROOMS}main?schema=1");
    let accepted = settle(&mut cx, SocketEvent::Opened { url });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    cx
}

#[test]
fn a_room_url_names_its_room() {
    assert_eq!(
        room_of(&format!("{ROOMS}main?x=1")).as_deref(),
        Some("main")
    );
    assert_eq!(room_of(&format!("{ROOMS}a/")).as_deref(), Some("a"));
    assert_eq!(room_of(ROOMS), None);
    assert_eq!(room_of("wss://elsewhere/room/main"), None);
}

#[test]
fn a_page_joining_a_room_with_a_diff_is_patched() {
    let mut cx = opened();
    let joined = settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"connect","lastClock":0}"#.into()),
    );
    assert_eq!(
        sent(&joined),
        [
            json!({"type": "connect_ok", "clock": 1}),
            json!({"type": "patch", "serverClock": 1, "diff": {"a": 1}}),
        ]
    );
}

#[test]
fn a_page_push_is_acked_with_its_clock_once_a_block_lands_it() {
    let mut cx = opened();
    settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"connect","lastClock":1}"#.into()),
    );
    cx.host()
        .handle::<Submit<::canvas::Canvas>>(|_| Ok(applied(borsh::to_vec(&2u64).unwrap())));
    cx.host().handle::<Query<::canvas::Canvas>>(|_| {
        Ok(Reply::Entries(vec![Entry {
            clock: 2,
            diff: r#"{"b":2}"#.into(),
        }]))
    });
    let pushed = settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"push","clientClock":1,"diff":{"b":2}}"#.into()),
    );
    let push = ::canvas::Op::Push {
        room: "main".into(),
        diff: r#"{"b":2}"#.into(),
    };
    assert_eq!(cx.host().requests::<Submit<::canvas::Canvas>>(), [push]);
    assert_eq!(sent(&pushed), Vec::<Value>::new());
    cx.host().handle::<ChainTx>(|ask| match ask.tx {
        TxRef::Hash(frame) if frame == [0; 32] => Ok(Some(located(Outcome::Applied {
            output: borsh::to_vec(&2u64).unwrap(),
        }))),
        other => panic!("unexpected lookup: {other:?}"),
    });
    cx.host()
        .stream::<Changes<::canvas::Canvas>>()
        .send(Some(Change {
            height: 1,
            keys: Vec::new(),
        }));
    let landed = settle_all(&mut cx);
    assert_eq!(
        sent(&landed),
        [json!({"type": "push_ok", "serverClock": 2, "clientClock": 1, "result": "commit"})]
    );
}

fn located(outcome: Outcome) -> Located {
    Located {
        height: 1,
        tx: Tx {
            receipt: Some(Receipt {
                program: ::canvas::PROGRAM.into(),
                outcome,
                events: Vec::new(),
                nested: Vec::new(),
            }),
            ..Tx::default()
        },
        ..Located::default()
    }
}

fn pushes(cx: &TestAppContext) -> usize {
    cx.host().requests::<Submit<::canvas::Canvas>>().len()
}

#[test]
fn an_unlocated_push_is_not_committed_by_another_frames_equal_diff() {
    let mut cx = opened();
    settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"connect","lastClock":1}"#.into()),
    );
    cx.host().handle::<Submit<::canvas::Canvas>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 9,
        })
    });
    cx.host().handle::<Query<::canvas::Canvas>>(|_| {
        Ok(Reply::Entries(vec![Entry {
            clock: 2,
            diff: r#"{"b":2}"#.into(),
        }]))
    });
    cx.host().handle::<ChainTx>(|_| Ok(None));
    settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"push","clientClock":1,"diff":{"b":2}}"#.into()),
    );
    cx.host()
        .stream::<Changes<::canvas::Canvas>>()
        .send(Some(Change {
            height: 2,
            keys: Vec::new(),
        }));
    let messages = sent(&settle_all(&mut cx));
    assert!(
        !messages
            .iter()
            .any(|message| message["type"] == "push_ok" && message["result"] == "commit"),
        "another frame's equal diff committed ours: {messages:?}"
    );
    let asked: Vec<TxRef> = cx
        .host()
        .requests::<ChainTx>()
        .into_iter()
        .map(|ask| ask.tx)
        .collect();
    assert_eq!(asked, [TxRef::Hash([7; 32])]);
}

#[test]
fn a_lapsed_push_in_a_quiet_room_is_settled_by_the_chains_heads() {
    let mut cx = opened();
    settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"connect","lastClock":1}"#.into()),
    );
    cx.host().handle::<Submit<::canvas::Canvas>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 4,
        })
    });
    cx.host().handle::<ChainTx>(|_| Ok(None));
    settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#.into()),
    );
    settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"push","clientClock":2,"diff":{"b":2}}"#.into()),
    );
    assert_eq!(pushes(&cx), 1);
    cx.host().stream::<ChainHeads>().send(Head {
        height: 5,
        ..Head::default()
    });
    let messages = sent(&settle_all(&mut cx));
    assert_eq!(
        messages,
        [json!({"type": "push_ok", "serverClock": 1, "clientClock": 1, "result": "discard"})]
    );
    assert_eq!(pushes(&cx), 2);
}

#[test]
fn an_absence_answered_after_a_newer_head_is_looked_up_again_not_taken_as_lapsed() {
    let mut cx = opened();
    settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"connect","lastClock":1}"#.into()),
    );
    cx.host().handle::<Submit<::canvas::Canvas>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 4,
        })
    });
    cx.host().handle::<Query<::canvas::Canvas>>(|_| {
        Ok(Reply::Entries(vec![Entry {
            clock: 2,
            diff: r#"{"a":1}"#.into(),
        }]))
    });
    cx.host().never::<ChainTx>();
    settle(
        &mut cx,
        SocketEvent::Text(r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#.into()),
    );
    let heads = cx.host().stream::<ChainHeads>();
    heads.send(Head {
        height: 3,
        ..Head::default()
    });
    settle_all(&mut cx);
    // The frame lands at 4; head 5 arrives while the lookup asked at 3 is still out.
    heads.send(Head {
        height: 5,
        ..Head::default()
    });
    assert_eq!(sent(&settle_all(&mut cx)), Vec::<Value>::new());
    let asked = std::rc::Rc::new(std::cell::Cell::new(false));
    let again = asked.clone();
    cx.host().handle::<ChainTx>(move |_| {
        if again.replace(true) {
            Ok(Some(located(Outcome::Applied {
                output: borsh::to_vec(&2u64).unwrap(),
            })))
        } else {
            Ok(None)
        }
    });
    cx.host().answer_held::<ChainTx>();
    let messages = sent(&settle_all(&mut cx));
    assert_eq!(
        messages,
        [json!({"type": "push_ok", "serverClock": 2, "clientClock": 1, "result": "commit"})]
    );
    assert_eq!(cx.host().requests::<ChainTx>().len(), 2);
    assert_eq!(pushes(&cx), 1);
}

#[test]
fn a_closed_socket_forgets_its_session_and_a_stray_message_closes_its_socket() {
    let mut cx = opened();
    settle(&mut cx, SocketEvent::Closed);
    let stray = settle(&mut cx, SocketEvent::Text(r#"{"type":"ping"}"#.into()));
    assert_eq!(stray, [WebCommand::SocketClose(1)]);
}
