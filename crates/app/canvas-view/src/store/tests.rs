//! A canvas's file as the person drawing on it and files meet it: read, edited, saved, and caught
//! up with what others wrote.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use serde_json::{Map, Value, json};

use super::*;

mod two_writers;

fn document(clock: u64, nodes: Value) -> Document {
    let file = json!({"clock": clock, "nodes": nodes, "scenes": ["s"]}).to_string();
    Document::read(file.as_bytes(), &Document::default()).unwrap()
}

fn at(object: u8, document: Document) -> Found {
    Found {
        object: Some(BlobId::Sha256([object; 32])),
        document,
    }
}

/// The one shape as wide as `x` says.
fn wide(x: u64, clock: u64) -> Document {
    document(clock, json!({"a": {"type": "rect", "x": x}}))
}

fn start() -> Found {
    at(1, wide(1, 3))
}

/// What reading the canvas `found` comes to.
fn reads(store: &mut Store, found: Found) -> Vec<Command> {
    store.step(Input::Read(Ok(found)))
}

/// The canvas edited here into `to`.
fn edits(store: &mut Store, to: &Document) -> Vec<Command> {
    let shown = store.shown.clone().unwrap();
    store.step(Input::Edited(shown.diff_to(to), shown.drawn()))
}

fn written(store: &mut Store, write: u64, written: Written) -> Vec<Command> {
    store.step(Input::Written { write, written })
}

fn write(write: u64, over: u8, document: Document) -> Command {
    Command::Write {
        write,
        document,
        over: Some(BlobId::Sha256([over; 32])),
    }
}

fn holding(found: Found) -> Store {
    let mut store = Store::default();
    assert_eq!(store.step(Input::Looked), [Command::Read]);
    assert_eq!(store.step(Input::Looked), [], "it is read once");
    assert_eq!(reads(&mut store, found), []);
    store
}

fn shows(store: &Store, document: &Document) -> bool {
    (store.document()).is_some_and(|shown| shown.shows(document))
}

#[test]
fn an_edit_shows_at_once_and_is_written_over_the_file_read() {
    let mut store = holding(start());
    let turn = store.turn();
    assert_eq!(edits(&mut store, &wide(2, 3)), [write(1, 1, wide(2, 4))]);
    assert!(shows(&store, &wide(2, 3)) && store.turn() > turn);
    assert!(!store.is_saved());
    let landed = written(&mut store, 1, Written::Landed);
    assert_eq!(landed, [Command::Read]);
    let turn = store.turn();
    assert_eq!(reads(&mut store, at(2, wide(2, 4))), []);
    assert!(store.is_saved());
    assert_eq!(store.turn(), turn, "one's own save changes nothing on show");
}

#[test]
fn a_write_refused_or_overtaken_by_what_others_wrote_is_written_again_over_theirs() {
    let theirs = json!({"a": {"type": "rect", "x": 1}, "b": {"type": "text"}});
    let both = json!({"a": {"type": "rect", "x": 2}, "b": {"type": "text"}});
    for ended in [
        Written::Refused("The disk is full.".into()),
        Written::Overtaken,
    ] {
        let mut store = holding(start());
        edits(&mut store, &wide(2, 3));
        assert_eq!(written(&mut store, 1, ended), [Command::Read]);
        let over = reads(&mut store, at(2, document(4, theirs.clone())));
        assert_eq!(over, [write(2, 2, document(5, both.clone()))]);
        assert!(shows(&store, &document(5, both.clone())));
    }
}

#[test]
fn a_write_never_sent_says_why_and_is_written_again_only_when_something_changed() {
    let mut store = holding(start());
    edits(&mut store, &wide(2, 3));
    let unsent = Written::Unsent("Unlock a key first.".into());
    assert_eq!(written(&mut store, 1, unsent), []);
    assert_eq!(store.kept(), Some(Kept::Unsaved("Unlock a key first.")));
    assert_eq!(store.step(Input::Again), [Command::Read]);
    assert_eq!(store.step(Input::Again), []);
    assert_eq!(reads(&mut store, start()), [write(2, 1, wide(2, 4))]);
    assert_eq!(store.kept(), None);
}

#[test]
fn a_write_no_block_took_is_written_again() {
    let mut store = holding(start());
    edits(&mut store, &wide(2, 3));
    assert_eq!(reads(&mut store, start()), []);
    assert_eq!(written(&mut store, 1, Written::Lost), [Command::Read]);
    assert_eq!(reads(&mut store, start()), [write(2, 1, wide(2, 4))]);
}

#[test]
fn a_write_nobody_can_say_the_end_of_is_said_and_written_again_only_when_asked() {
    let unsure = || {
        let mut store = holding(start());
        edits(&mut store, &wide(2, 3));
        written(&mut store, 1, Written::Unknown);
        assert_eq!(reads(&mut store, start()), []);
        assert_eq!(store.kept(), Some(Kept::Unsure));
        store
    };
    let mut store = unsure();
    assert_eq!(reads(&mut store, at(2, wide(2, 4))), []);
    assert_eq!(store.kept(), None);
    assert!(store.is_saved(), "it had landed");
    let mut store = unsure();
    assert_eq!(store.step(Input::Again), [Command::Read]);
    assert_eq!(reads(&mut store, start()), [write(2, 1, wide(2, 4))]);
    assert_eq!(store.kept(), None);
}

#[test]
fn what_is_edited_while_a_write_is_out_goes_in_one_write_after_it() {
    let mut store = holding(start());
    edits(&mut store, &wide(2, 3));
    for x in [3, 4, 5] {
        assert_eq!(edits(&mut store, &wide(x, 3)), []);
    }
    written(&mut store, 1, Written::Landed);
    let next = reads(&mut store, at(2, wide(2, 4)));
    assert_eq!(next, [write(2, 2, wide(5, 5))]);
    assert!(shows(&store, &wide(5, 5)));
}

#[test]
fn an_edit_taken_back_while_it_is_written_is_written_back() {
    let mut store = holding(start());
    edits(&mut store, &wide(2, 3));
    edits(&mut store, &wide(1, 3));
    written(&mut store, 1, Written::Landed);
    let back = reads(&mut store, at(2, wide(2, 4)));
    assert_eq!(back, [write(2, 2, wide(1, 5))]);
}

#[test]
fn what_others_write_is_shown_and_the_same_file_again_is_no_other() {
    let mut store = holding(start());
    let turn = store.turn();
    assert_eq!(reads(&mut store, start()), []);
    assert_eq!(store.turn(), turn);
    assert_eq!(reads(&mut store, at(2, wide(5, 4))), []);
    assert!(shows(&store, &wide(5, 4)) && store.turn() > turn);
}

#[test]
fn a_read_that_is_not_answered_says_why_and_is_read_again_only_when_something_changed() {
    let failed = || Input::Read(Err(Unread::Failed("pruned".into())));
    let mut store = Store::default();
    store.step(Input::Looked);
    assert_eq!(store.step(failed()), []);
    assert!(store.is_never_read());
    let unread = Holding::NoCanvas(Unshown::Unread("pruned".into()));
    assert_eq!(store.holding(), &unread);
    assert_eq!(store.kept(), Some(Kept::Unread("pruned")));
    assert_eq!(store.step(Input::Again), [Command::Read]);
    store.step(failed());
    assert_eq!(store.holding(), &unread, "an asked read is answered too");
    assert_eq!(store.step(Input::Again), [Command::Read]);
    assert_eq!(reads(&mut store, start()), []);
    assert!(shows(&store, &wide(1, 3)) && store.kept().is_none());
    store.step(failed());
    assert!(shows(&store, &wide(1, 3)), "the canvas stays shown");
    assert_eq!(store.kept(), Some(Kept::Unread("pruned")));
}

#[test]
fn a_path_that_holds_nothing_or_no_canvas_says_so_until_a_canvas_is_there() {
    let mut store = holding(Found::default());
    assert_eq!(store.holding(), &Holding::NoCanvas(Unshown::NoFile));
    assert_eq!(store.document(), None);
    store.step(Input::Read(Err(Unread::NoDocument)));
    assert_eq!(store.holding(), &Holding::NoCanvas(Unshown::NoDocument));
    reads(&mut store, start());
    assert!(shows(&store, &wide(1, 3)));
    store.step(Input::Read(Err(Unread::NoDocument)));
    assert_eq!(store.document(), None);
    reads(&mut store, start());
    assert!(shows(&store, &wide(1, 3)), "the same canvas is back");
}

#[test]
fn an_empty_canvas_is_shown_as_one_and_not_as_a_path_that_holds_nothing() {
    let store = holding(at(1, Document::default()));
    assert!(shows(&store, &Document::default()));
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

const FILE_SIZES_AN_OPEN_HOLDS_AT_MOST: usize = 4;

#[test]
fn a_large_document_opens_in_memory_proportional_to_its_file() {
    let file = grida_file(200, 40);
    let (store, most_held) = most_held_by(|| {
        let document = Document::read(&file, &Document::default()).unwrap();
        holding(at(1, document))
    });
    let file_size = file.len();
    assert_eq!(store.frames().len(), 200);
    println!("an open of a {file_size}-byte file held at most {most_held} bytes");
    assert!(
        most_held <= FILE_SIZES_AN_OPEN_HOLDS_AT_MOST * file_size,
        "an open of a {file_size}-byte file held {most_held} bytes"
    );
}
