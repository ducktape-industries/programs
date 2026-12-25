//! A canvas two draw on: what the room saves, answers and says when the other was first, when the
//! file is gone or no canvas any more, and when files refuse.
use super::*;

static GONE: Unshown = Unshown::NoFile;

fn frame(shapes: &[&str]) -> Document {
    let mut nodes = json!({"s": {"type": "scene"}});
    for shape in shapes {
        nodes[*shape] = json!({"type": "rect"});
    }
    nodes["__doc_meta__"] = json!({"type": "__doc_meta__", "links": {"s": shapes}});
    document(3, nodes)
}

fn draws(shape: &str, shapes: &[&str]) -> Value {
    json!({"nodes": {
        shape: {"op": "put", "node": {"type": "rect"}},
        "__doc_meta__": {"op": "patch", "fields": {"links": {"op": "put", "value": {"s": shapes}}}}
    }})
}

fn drawing_on(shapes: &[&str]) -> Room {
    let mut room = Room::default();
    room.step(Input::Opened(PAGE));
    connect(&mut room, PAGE, 0);
    room.step(Input::Read(Ok(at(1, frame(shapes)))));
    room
}

fn written(room: &mut Room, write: u64, written: Written) -> Vec<Command> {
    room.step(Input::Written { write, written })
}

fn gone() -> Input {
    Input::Read(Ok(Found::default()))
}

fn no_canvas() -> Input {
    Input::Read(Err(Unread::NoDocument("no canvas document".into())))
}

fn wide(x: u64, clock: u64) -> Document {
    document(clock, json!({"a": {"type": "rect", "x": x}}))
}

#[test]
fn shapes_two_drew_at_once_are_saved_together_and_the_page_is_told_what_stands() {
    let mut room = drawing_on(&["a"]);
    push(&mut room, 1, draws("i", &["a", "i"]));
    written(&mut room, 1, Written::Overtaken);
    let mut hers = frame(&["a", "h"]);
    hers.clock = 4;
    let mut both = frame(&["a", "h", "i"]);
    both.clock = 5;
    assert_eq!(
        room.step(Input::Read(Ok(at(2, hers)))),
        [
            patch(PAGE, 4, draws("h", &["a", "h"])),
            write(2, 2, both.clone()),
        ]
    );
    written(&mut room, 2, Written::Landed);
    assert_eq!(
        room.step(Input::Read(Ok(at(3, both)))),
        [
            patch(PAGE, 5, draws("i", &["a", "h", "i"])),
            push_ok(5, 1, Verdict::Rebase),
        ]
    );
}

#[test]
fn a_shape_drawn_before_the_others_reached_the_page_leaves_theirs_on_the_canvas() {
    let mut room = drawing_on(&["a"]);
    let mut hers = frame(&["a", "h"]);
    hers.clock = 4;
    room.step(Input::Read(Ok(at(2, hers))));
    let mut both = frame(&["a", "h", "i"]);
    both.clock = 5;
    let pushed = push(&mut room, 1, draws("i", &["a", "i"]));
    assert_eq!(pushed, [write(1, 2, both)]);
}

#[test]
fn a_shape_the_page_takes_out_once_shown_is_taken_out() {
    let mut room = drawing_on(&["a"]);
    let mut hers = frame(&["a", "h"]);
    hers.clock = 4;
    room.step(Input::Read(Ok(at(2, hers))));
    let mut without = frame(&["a"]);
    without.clock = 5;
    let taken_out = json!({"nodes": {
        "h": {"op": "remove"},
        "__doc_meta__": {"op": "patch", "fields": {"links": {"op": "put", "value": {"s": ["a"]}}}}
    }});
    assert_eq!(push(&mut room, 1, taken_out), [write(1, 2, without)]);
}

#[test]
fn a_landed_save_others_wrote_over_before_it_was_read_is_not_written_over_theirs() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    room.step(LANDED);
    assert_eq!(
        room.step(Input::Read(Ok(at(3, wide(9, 5))))),
        [patch(PAGE, 5, moves_x(9)), push_ok(5, 1, Verdict::Rebase),]
    );
}

#[test]
fn a_drawing_whose_file_went_stays_and_is_written_back_only_when_asked() {
    let mut room = joined();
    assert_eq!(room.step(gone()), [], "the page keeps what it draws");
    let unsaved = |unsaved| Some(Kept::Adrift { by: &GONE, unsaved });
    assert_eq!(room.kept(), unsaved(false));
    assert_eq!(
        push(&mut room, 1, moves_x(2)),
        [write(1, 1, wide(2, 4))],
        "over the file it was read from, which files say is not there"
    );
    assert_eq!(written(&mut room, 1, Written::Overtaken), [Command::Read]);
    assert_eq!(room.step(gone()), []);
    assert_eq!(room.kept(), unsaved(true));
    assert_eq!(room.step(Input::Again), [Command::Read]);
    assert_eq!(room.step(gone()), [], "a node reached again writes nothing");
    assert_eq!(room.kept(), unsaved(true));
    assert_eq!(room.step(Input::PutBack), [Command::Read]);
    let back = Command::Write {
        write: 2,
        document: wide(2, 4),
        over: None,
    };
    assert_eq!(room.step(gone()), [back]);
    written(&mut room, 2, Written::Landed);
    assert_eq!(
        room.step(Input::Read(Ok(at(2, wide(2, 4))))),
        [patch(PAGE, 4, moves_x(2)), push_ok(4, 1, Verdict::Commit),]
    );
    assert_eq!(room.kept(), None);
}

#[test]
fn a_save_that_landed_before_its_file_went_is_not_said_unsaved() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    room.step(LANDED);
    assert_eq!(
        room.step(gone()),
        [patch(PAGE, 4, moves_x(2)), push_ok(4, 1, Verdict::Commit),]
    );
    let by = &GONE;
    assert_eq!(room.kept(), Some(Kept::Adrift { by, unsaved: false }));
}

#[test]
fn a_file_that_is_no_canvas_any_more_is_said_and_left_alone() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    assert_eq!(written(&mut room, 1, Written::Overtaken), [Command::Read]);
    assert_eq!(room.step(no_canvas()), []);
    let by = &Unshown::NoDocument;
    assert_eq!(room.kept(), Some(Kept::Adrift { by, unsaved: true }));
    assert_eq!(room.step(Input::Again), [Command::Read]);
    assert_eq!(room.step(no_canvas()), []);
    let back = room.step(Input::Read(Ok(start())));
    assert_eq!(back, [write(2, 1, wide(2, 4))], "a canvas is there again");
    assert_eq!(room.kept(), None);
}

#[test]
fn what_is_not_saved_is_said_where_something_else_took_a_path_that_held_no_file() {
    let by = &Unshown::NoDocument;
    let unsaved = Some(Kept::Adrift { by, unsaved: true });
    let mut never_saved = Room::default();
    never_saved.step(Input::Opened(PAGE));
    connect(&mut never_saved, PAGE, 0);
    never_saved.step(gone());
    let puts = json!({"nodes": {"b": {"op": "put", "node": {"type": "rect", "x": 1}}}});
    push(&mut never_saved, 1, puts);
    let read = written(&mut never_saved, 1, Written::Overtaken);
    assert_eq!(read, [Command::Read]);
    assert_eq!(never_saved.step(no_canvas()), []);
    assert_eq!(never_saved.kept(), unsaved);

    let mut put_back = joined();
    push(&mut put_back, 1, moves_x(2));
    written(&mut put_back, 1, Written::Overtaken);
    put_back.step(gone());
    assert_eq!(put_back.step(Input::PutBack), [Command::Read]);
    assert_eq!(put_back.step(no_canvas()), []);
    assert_eq!(put_back.kept(), unsaved);
}

#[test]
fn a_refused_save_keeps_the_strokes_and_says_why() {
    let mut room = joined();
    push(&mut room, 1, moves_x(2));
    let why = "Only ada may write in here.";
    written(&mut room, 1, Written::Refused(why.into()));
    assert_eq!(room.step(Input::Read(Ok(start()))), []);
    assert_eq!(room.kept(), Some(Kept::Unsaved(why)));
    assert_eq!(room.step(Input::Again), [Command::Read]);
    let again = room.step(Input::Read(Ok(start())));
    assert_eq!(again, [write(2, 1, wide(2, 4))]);
}
