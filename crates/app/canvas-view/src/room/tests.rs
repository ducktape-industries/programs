//! A room as Grida's sync client and files meet it: joining from the file, saving each push into
//! it, and catching up with what others wrote.
use serde_json::{Value, json};

use super::*;
use crate::protocol::parse;

const PAGE: u32 = 1;
const OTHER: u32 = 2;

fn document(clock: u64, nodes: Value) -> Document {
    Document {
        clock,
        nodes: nodes.as_object().unwrap().clone(),
        scenes: vec!["s".into()],
    }
}

fn at(object: u8, document: Document) -> Found {
    Found {
        base: Some(BlobId::Sha256([object; 32])),
        object: Some(BlobId::Sha256([object; 32])),
        document,
    }
}

fn start() -> Found {
    at(1, document(3, json!({"a": {"type": "rect", "x": 1}})))
}

fn whole(socket: u32) -> Command {
    let whole = Outbound::ConnectOk {
        clock: 3,
        state: Some(start().document.nodes),
        scenes: Some(vec!["s".into()]),
    };
    Command::Send(socket, whole)
}

fn diff(value: Value) -> DocumentDiff {
    serde_json::from_value(value).unwrap()
}

fn moves_x(x: u64) -> Value {
    json!({"nodes": {"a": {"op": "patch", "fields": {"x": {"op": "put", "value": x}}}}})
}

fn connect(room: &mut Room, socket: u32, last_clock: u64) -> Vec<Command> {
    let text = json!({"type": "connect", "lastClock": last_clock}).to_string();
    room.step(Input::Message(socket, parse(&text).unwrap()))
}

fn push(room: &mut Room, client_clock: u64, diff: Value) -> Vec<Command> {
    let text = json!({"type": "push", "clientClock": client_clock, "diff": diff}).to_string();
    room.step(Input::Message(PAGE, parse(&text).unwrap()))
}

fn push_ok(server_clock: u64, client_clock: u64, result: Verdict) -> Command {
    let ok = Outbound::PushOk {
        server_clock,
        client_clock,
        result,
    };
    Command::Send(PAGE, ok)
}

fn patch(socket: u32, server_clock: u64, value: Value) -> Command {
    let diff = diff(value);
    Command::Send(socket, Outbound::Patch { server_clock, diff })
}

fn write(write: u64, base: u8, document: Document) -> Command {
    Command::Write {
        write,
        document,
        base: Some(BlobId::Sha256([base; 32])),
    }
}

fn joined() -> Room {
    let mut room = Room::default();
    room.step(Input::Opened(PAGE));
    assert_eq!(connect(&mut room, PAGE, 0), [Command::Read]);
    assert_eq!(room.step(Input::Read(Ok(start()))), [whole(PAGE)]);
    room
}

#[test]
fn every_page_joins_with_the_whole_document_whatever_clock_it_names() {
    let mut room = joined();
    room.step(Input::Opened(OTHER));
    assert_eq!(connect(&mut room, OTHER, 3), [whole(OTHER)]);
    let ping = room.step(Input::Message(OTHER, Inbound::Ping));
    assert_eq!(ping, [Command::Send(OTHER, Outbound::Pong)]);
}

#[test]
fn a_push_is_written_over_the_snapshot_read_and_acked_once_files_hold_it() {
    let mut room = joined();
    room.step(Input::Opened(OTHER));
    connect(&mut room, OTHER, 0);
    let moved = document(4, json!({"a": {"type": "rect", "x": 2}}));
    assert_eq!(push(&mut room, 1, moves_x(2)), [write(1, 1, moved.clone())]);
    let written = Written::Pending { until: 50 };
    let answered = room.step(Input::Written { write: 1, written });
    assert_eq!(answered, [Command::Read]);
    let landed = room.step(Input::Read(Ok(at(2, moved.clone()))));
    assert_eq!(
        landed,
        [
            patch(PAGE, 4, moves_x(2)),
            patch(OTHER, 4, moves_x(2)),
            push_ok(4, 1, Verdict::Commit),
            Command::Export(moved),
        ]
    );
}

#[test]
fn a_write_refused_over_a_file_others_moved_is_written_again_over_theirs() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    let refused = room.step(Input::Written {
        write: 1,
        written: Written::Refused,
    });
    assert_eq!(refused, [Command::Read]);
    let theirs = document(
        4,
        json!({"a": {"type": "rect", "x": 1}, "b": {"type": "text"}}),
    );
    let ours = document(
        5,
        json!({"a": {"type": "rect", "x": 2}, "b": {"type": "text"}}),
    );
    let added = json!({"nodes": {"b": {"op": "put", "node": {"type": "text"}}}});
    assert_eq!(
        room.step(Input::Read(Ok(at(2, theirs)))),
        [patch(PAGE, 4, added), write(2, 2, ours)]
    );
}

#[test]
fn a_write_refused_over_an_unmoved_file_is_discarded() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    room.step(Input::Written {
        write: 1,
        written: Written::Refused,
    });
    let unmoved = room.step(Input::Read(Ok(start())));
    assert_eq!(unmoved, [push_ok(3, 1, Verdict::Discard)]);
}

#[test]
fn a_write_never_pooled_is_written_again_at_the_next_block_never_discarded() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    let failed = room.step(Input::Written {
        write: 1,
        written: Written::Failed,
    });
    assert_eq!(failed, [Command::Read]);
    assert_eq!(room.step(Input::Read(Ok(start()))), []);
    assert_eq!(room.step(Input::Head { height: 7 }), [Command::Read]);
    let again = document(4, json!({"a": {"type": "rect", "x": 2}}));
    assert_eq!(room.step(Input::Read(Ok(start()))), [write(2, 1, again)]);
}

#[test]
fn a_pending_write_past_its_height_unlanded_is_written_again() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    let written = Written::Pending { until: 50 };
    room.step(Input::Written { write: 1, written });
    assert_eq!(room.step(Input::Read(Ok(start()))), []);
    assert_eq!(room.step(Input::Head { height: 50 }), []);
    assert_eq!(room.step(Input::Head { height: 51 }), [Command::Read]);
    let again = document(4, json!({"a": {"type": "rect", "x": 2}}));
    assert_eq!(room.step(Input::Read(Ok(start()))), [write(2, 1, again)]);
}

#[test]
fn a_push_while_one_is_written_waits_its_turn() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    assert_eq!(push(&mut room, 2, moves_x(3)), []);
    let written = Written::Pending { until: 50 };
    room.step(Input::Written { write: 1, written });
    let first = document(4, json!({"a": {"type": "rect", "x": 2}}));
    let second = document(5, json!({"a": {"type": "rect", "x": 3}}));
    assert_eq!(
        room.step(Input::Read(Ok(at(2, first.clone())))),
        [
            patch(PAGE, 4, moves_x(2)),
            push_ok(4, 1, Verdict::Commit),
            Command::Export(first),
            write(2, 2, second),
        ]
    );
}

#[test]
fn what_others_write_reaches_every_joined_page() {
    let mut room = joined();
    assert_eq!(room.step(Input::FilesChanged), [Command::Read]);
    assert_eq!(room.step(Input::FilesChanged), []);
    let theirs = document(4, json!({"a": {"type": "rect", "x": 5}}));
    assert_eq!(
        room.step(Input::Read(Ok(at(2, theirs)))),
        [patch(PAGE, 4, moves_x(5)), Command::Read]
    );
}

#[test]
fn a_file_that_holds_no_document_turns_waiting_pages_away() {
    let mut room = Room::default();
    room.step(Input::Opened(PAGE));
    assert_eq!(connect(&mut room, PAGE, 0), [Command::Read]);
    let none = Unread::NoDocument("no canvas document".into());
    let failed = room.step(Input::Read(Err(none)));
    let turned = Outbound::error("unavailable", "no canvas document");
    assert_eq!(failed, [Command::Send(PAGE, turned), Command::Close(PAGE)]);
    assert!(room.is_quiet());
}

#[test]
fn a_read_that_is_not_answered_is_read_again_at_the_next_block() {
    let mut room = Room::default();
    room.step(Input::Opened(PAGE));
    connect(&mut room, PAGE, 0);
    let failed = Unread::Failed("pruned".into());
    assert_eq!(room.step(Input::Read(Err(failed))), []);
    assert_eq!(room.step(Input::Head { height: 7 }), [Command::Read]);
    assert_eq!(room.step(Input::Read(Ok(start()))), [whole(PAGE)]);
}

#[test]
fn a_viewer_is_shown_each_change_and_only_a_landed_write_of_its_own_asks_for_pictures() {
    let mut room = joined();
    assert_eq!(
        room.step(Input::Viewed(OTHER)),
        [Command::Show(OTHER, start().document)]
    );
    assert_eq!(room.step(Input::FilesChanged), [Command::Read]);
    let theirs = document(4, json!({"a": {"type": "rect", "x": 5}}));
    let read = room.step(Input::Read(Ok(at(2, theirs.clone()))));
    assert!(read.contains(&Command::Show(OTHER, theirs)));
    let asked = (read.iter()).any(|command| matches!(command, Command::Export(_)));
    assert!(!asked, "another client's save is that client's to draw");
}
