//! A room as Grida's sync client and files meet it: joining from the file, saving each push into
//! it, and catching up with what others wrote.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use serde_json::{Map, Value, json};

use super::*;
use crate::protocol::parse;
use crate::viewer::Told;

const PAGE: u32 = 1;
const OTHER: u32 = 2;
const LATER: u32 = 3;

const LANDED: Input = Input::Written {
    write: 1,
    written: Written::Landed,
};

fn document(clock: u64, nodes: Value) -> Document {
    serde_json::from_value(json!({"clock": clock, "nodes": nodes, "scenes": ["s"]})).unwrap()
}

fn at(object: u8, document: Document) -> Found {
    Found {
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

fn write(write: u64, over: u8, document: Document) -> Command {
    Command::Write {
        write,
        document,
        over: Some(BlobId::Sha256([over; 32])),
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
    let answered = room.step(LANDED);
    assert_eq!(answered, [Command::Read]);
    let landed = room.step(Input::Read(Ok(at(2, moved.clone()))));
    assert_eq!(
        landed,
        [
            patch(PAGE, 4, moves_x(2)),
            patch(OTHER, 4, moves_x(2)),
            push_ok(4, 1, Verdict::Commit),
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
fn a_write_the_file_moved_before_is_written_again_over_it() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    let overtaken = room.step(Input::Written {
        write: 1,
        written: Written::Overtaken,
    });
    assert_eq!(overtaken, [Command::Read]);
    let theirs = document(
        4,
        json!({"a": {"type": "rect", "x": 1}, "b": {"type": "text"}}),
    );
    let ours = document(
        5,
        json!({"a": {"type": "rect", "x": 2}, "b": {"type": "text"}}),
    );
    let landed = room.step(Input::Read(Ok(at(2, theirs))));
    assert_eq!(landed.last(), Some(&write(2, 2, ours)));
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
fn a_write_never_sent_says_why_and_is_written_again_only_when_something_changed() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    let failed = room.step(Input::Written {
        write: 1,
        written: Written::Unsent("Unlock a key first.".into()),
    });
    assert_eq!(failed, []);
    assert_eq!(room.kept(), Some(Kept::Unsaved("Unlock a key first.")));
    assert_eq!(room.step(Input::Again), [Command::Read]);
    assert_eq!(room.step(Input::Again), []);
    let again = document(4, json!({"a": {"type": "rect", "x": 2}}));
    assert_eq!(room.step(Input::Read(Ok(start()))), [write(2, 1, again)]);
    assert_eq!(room.kept(), None);
}

#[test]
fn a_write_no_block_took_is_written_again() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    assert_eq!(room.step(Input::Read(Ok(start()))), []);
    let written = Written::Lost;
    assert_eq!(
        room.step(Input::Written { write: 1, written }),
        [Command::Read]
    );
    let again = document(4, json!({"a": {"type": "rect", "x": 2}}));
    assert_eq!(room.step(Input::Read(Ok(start()))), [write(2, 1, again)]);
}

#[test]
fn a_write_nobody_can_say_the_end_of_is_said_and_written_again_only_when_asked() {
    let unsure = || {
        let mut room = joined();
        push(&mut room, 1, moves_x(2));
        let written = Written::Unknown;
        room.step(Input::Written { write: 1, written });
        assert_eq!(room.step(Input::Read(Ok(start()))), []);
        assert_eq!(room.kept(), Some(Kept::Unsure));
        room
    };
    let moved = document(4, json!({"a": {"type": "rect", "x": 2}}));
    let mut room = unsure();
    let landed = room.step(Input::Read(Ok(at(2, moved.clone()))));
    assert_eq!(landed.last(), Some(&push_ok(4, 1, Verdict::Commit)));
    assert_eq!(room.kept(), None);
    let mut room = unsure();
    assert_eq!(room.step(Input::Again), [Command::Read]);
    assert_eq!(room.step(Input::Read(Ok(start()))), [write(2, 1, moved)]);
    assert_eq!(room.kept(), None);
}

#[test]
fn a_push_while_one_is_written_waits_its_turn() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    assert_eq!(push(&mut room, 2, moves_x(3)), []);
    room.step(LANDED);
    let first = document(4, json!({"a": {"type": "rect", "x": 2}}));
    let second = document(5, json!({"a": {"type": "rect", "x": 3}}));
    assert_eq!(
        room.step(Input::Read(Ok(at(2, first.clone())))),
        [
            patch(PAGE, 4, moves_x(2)),
            push_ok(4, 1, Verdict::Commit),
            write(2, 2, second),
        ]
    );
}

#[test]
fn what_others_write_reaches_every_joined_page() {
    let mut room = joined();
    let theirs = document(4, json!({"a": {"type": "rect", "x": 5}}));
    assert_eq!(
        room.step(Input::Read(Ok(at(2, theirs)))),
        [patch(PAGE, 4, moves_x(5))]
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
fn a_read_that_is_not_answered_says_why_and_is_read_again_only_when_something_changed() {
    let mut room = Room::default();
    room.step(Input::Opened(PAGE));
    connect(&mut room, PAGE, 0);
    let failed = Unread::Failed("Not connected to a node.".into());
    assert_eq!(room.step(Input::Read(Err(failed))), []);
    assert_eq!(room.kept(), Some(Kept::Unread("Not connected to a node.")));
    assert_eq!(room.step(Input::Again), [Command::Read]);
    assert_eq!(room.step(Input::Read(Ok(start()))), [whole(PAGE)]);
    assert_eq!(room.kept(), None);
}

#[test]
fn a_viewer_is_shown_each_change() {
    let mut room = joined();
    assert_eq!(
        room.step(Input::Viewed(OTHER)),
        [Command::Show(OTHER, start().document)]
    );
    let theirs = document(4, json!({"a": {"type": "rect", "x": 5}}));
    let read = room.step(Input::Read(Ok(at(2, theirs.clone()))));
    assert!(read.contains(&Command::Show(OTHER, theirs)));
}

#[test]
fn a_viewer_of_a_path_that_holds_nothing_is_told_so_until_a_canvas_is_there() {
    let none = Found {
        object: None,
        document: Document::default(),
    };
    let mut room = Room::default();
    assert_eq!(room.step(Input::Viewed(OTHER)), [Command::Read]);
    let gone = || Command::Refuse(OTHER, Unshown::NoFile);
    let read = room.step(Input::Read(Ok(none.clone())));
    assert_eq!(read, [gone()]);
    room.step(Input::Closed(OTHER));
    assert_eq!(room.step(Input::Viewed(OTHER)), [gone()]);
    let read = room.step(Input::Read(Ok(start())));
    assert_eq!(read, [Command::Show(OTHER, start().document)]);
    assert_eq!(room.step(Input::Read(Ok(none))), [gone()]);
}

#[test]
fn an_empty_canvas_is_shown_as_one_and_not_as_a_path_that_holds_nothing() {
    let mut room = Room::default();
    room.step(Input::Viewed(OTHER));
    let read = room.step(Input::Read(Ok(at(1, Document::default()))));
    assert_eq!(read, [Command::Show(OTHER, Document::default())]);
}

#[test]
fn a_file_that_turned_into_no_canvas_is_said_to_every_viewer_and_the_same_canvas_back_is_shown() {
    let mut room = joined();
    room.step(Input::Viewed(OTHER));
    let none = Unread::NoDocument("no canvas document".into());
    let told = |socket| Command::Refuse(socket, Unshown::NoDocument);
    assert_eq!(room.step(Input::Read(Err(none))), [told(OTHER)]);
    assert_eq!(room.step(Input::Viewed(LATER)), [told(LATER)]);
    assert_eq!(room.document(), None);
    let shown = |socket| Command::Show(socket, start().document);
    let read = room.step(Input::Read(Ok(start())));
    assert_eq!(read, [shown(OTHER), shown(LATER)]);
}

#[test]
fn a_viewer_with_nothing_shown_is_told_why_a_read_failed() {
    let failed = || Input::Read(Err(Unread::Failed("pruned".into())));
    let mut room = Room::default();
    room.step(Input::Viewed(OTHER));
    let unread = Unshown::Unread("pruned".into());
    assert_eq!(
        room.step(failed()),
        [Command::Refuse(OTHER, unread.clone())]
    );
    assert_eq!(room.step(Input::Again), [Command::Read]);
    assert_eq!(
        room.step(failed()),
        [Command::Refuse(OTHER, unread)],
        "an asked read that fails is answered too"
    );
    assert_eq!(room.step(Input::Again), [Command::Read]);
    let read = room.step(Input::Read(Ok(start())));
    assert_eq!(read, [Command::Show(OTHER, start().document)]);
    assert_eq!(room.step(failed()), [], "the canvas stays shown");
    assert!(!room.never_read());
    assert_eq!(room.kept(), Some(Kept::Unread("pruned")));
}

struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static MOST_HELD: Cell<isize> = const { Cell::new(0) };
}

fn grew(by: usize) {
    let _ = HELD.try_with(|held| {
        let now = held.get() + by as isize;
        held.set(now);
        let _ = MOST_HELD.try_with(|most| most.set(most.get().max(now)));
    });
}

fn shrank(by: usize) {
    let _ = HELD.try_with(|held| held.set(held.get() - by as isize));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let at = unsafe { System.alloc(layout) };
        if !at.is_null() {
            grew(layout.size());
        }
        at
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) };
        shrank(layout.size());
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let moved = unsafe { System.realloc(at, layout, size) };
        if !moved.is_null() {
            grew(size);
            shrank(layout.size());
        }
        moved
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

fn most_held_by<T>(work: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.with(Cell::get);
    MOST_HELD.with(|most| most.set(before));
    let done = work();
    let most = MOST_HELD.with(Cell::get) - before;
    (done, usize::try_from(most).unwrap_or_default())
}

fn grida_file(frames: usize, children: usize) -> Vec<u8> {
    let mut nodes = Map::new();
    let mut links = Map::new();
    let mut scene = Vec::new();
    for frame in 0..frames {
        let id = format!("frame-{frame}");
        let ids: Vec<String> = (0..children).map(|child| format!("{id}-{child}")).collect();
        for (at, child) in ids.iter().enumerate() {
            let node = json!({
                "type": "rectangle", "id": child, "name": format!("Layer {at}"),
                "left": at * 8, "top": at * 4, "width": 120, "height": 32,
                "fill": {"type": "solid", "color": {"r": 32, "g": 64, "b": 96, "a": 1.0}},
                "stroke": {"type": "solid", "color": {"r": 0, "g": 0, "b": 0, "a": 0.1}},
                "corner_radius": {"tl": 4, "tr": 4, "bl": 4, "br": 4},
                "opacity": 1.0, "rotation": 0, "active": true, "locked": false
            });
            nodes.insert(child.clone(), node);
        }
        let container = json!({"type": "container", "id": id, "name": format!("Frame {frame}")});
        nodes.insert(id.clone(), container);
        links.insert(id.clone(), json!(ids));
        scene.push(id);
    }
    links.insert("page".into(), json!(scene));
    let meta = json!({"type": "__doc_meta__", "id": "__doc_meta__", "links": links});
    nodes.insert("__doc_meta__".into(), meta);
    serde_json::to_vec(&json!({"clock": 1, "nodes": nodes, "scenes": ["page"]})).unwrap()
}

const FILE_SIZES_AN_OPEN_HOLDS_AT_MOST: usize = 5;

#[test]
fn a_large_document_opens_for_a_page_and_a_viewer_in_memory_proportional_to_its_file() {
    let file = grida_file(200, 40);
    let ((room, sent, shown), most_held) = most_held_by(|| {
        let document: Document = serde_json::from_slice(&file).unwrap();
        let mut room = Room::default();
        room.step(Input::Viewed(OTHER));
        room.step(Input::Opened(PAGE));
        connect(&mut room, PAGE, 0);
        let (mut sent, mut shown) = (0, 0);
        for command in room.step(Input::Read(Ok(at(1, document)))) {
            match command {
                Command::Send(_, message) => {
                    sent += message.text().unwrap().len();
                }
                Command::Show(_, document) => {
                    shown += Told::show(&document).text().len();
                    shown += document.frames().len();
                }
                _ => {}
            }
        }
        (room, sent, shown)
    });
    let file_size = file.len();
    assert!(sent > file_size / 2, "the page was sent the document");
    assert!(shown > file_size / 2, "the viewer was shown the document");
    assert_eq!(room.frames().len(), 200);
    println!("an open of a {file_size}-byte file held at most {most_held} bytes");
    assert!(
        most_held <= FILE_SIZES_AN_OPEN_HOLDS_AT_MOST * file_size,
        "an open of a {file_size}-byte file held {most_held} bytes"
    );
}
