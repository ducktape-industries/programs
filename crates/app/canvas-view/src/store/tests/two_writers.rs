//! A canvas two draw on: what is saved and said when the other was first, when the file is gone or
//! no canvas any more, and when files refuse.
use super::*;

static GONE: Unshown = Unshown::NoFile;

fn frame(clock: u64, shapes: &[&str]) -> Document {
    let mut nodes = json!({"s": {"type": "scene"}});
    for shape in shapes {
        nodes[*shape] = json!({"type": "rect"});
    }
    nodes["__doc_meta__"] = json!({"type": "__doc_meta__", "links": {"s": shapes}});
    document(clock, nodes)
}

fn gone(store: &mut Store) -> Vec<Command> {
    reads(store, Found::default())
}

fn no_canvas(store: &mut Store) -> Vec<Command> {
    store.step(Input::Read(Err(Unread::NoDocument)))
}

fn adrift(unsaved: bool) -> Option<Kept<'static>> {
    Some(Kept::Adrift { by: &GONE, unsaved })
}

#[test]
fn shapes_two_drew_at_once_are_saved_together() {
    let mut store = holding(at(1, frame(3, &["a"])));
    edits(&mut store, &frame(3, &["a", "i"]));
    written(&mut store, 1, Written::Overtaken);
    let both = frame(5, &["a", "h", "i"]);
    let over = reads(&mut store, at(2, frame(4, &["a", "h"])));
    assert_eq!(over, [write(2, 2, both.clone())]);
    assert!(shows(&store, &both));
    written(&mut store, 2, Written::Landed);
    assert_eq!(reads(&mut store, at(3, both)), []);
    assert!(store.is_saved());
}

#[test]
fn a_shape_drawn_before_the_others_was_seen_leaves_theirs_on_the_canvas() {
    let before = frame(3, &["a"]);
    let mut store = holding(at(1, before.clone()));
    reads(&mut store, at(2, frame(4, &["a", "h"])));
    let drew = before.diff_to(&frame(3, &["a", "i"]));
    let saved = store.step(Input::Edited(drew, before.drawn()));
    assert_eq!(saved, [write(1, 2, frame(5, &["a", "h", "i"]))]);
}

#[test]
fn a_shape_of_theirs_taken_out_here_once_seen_is_taken_out() {
    let mut store = holding(at(1, frame(3, &["a"])));
    reads(&mut store, at(2, frame(4, &["a", "h"])));
    let without = edits(&mut store, &frame(4, &["a"]));
    assert_eq!(without, [write(1, 2, frame(5, &["a"]))]);
}

#[test]
fn a_landed_save_others_wrote_over_before_it_was_read_is_not_written_over_theirs() {
    let mut store = holding(start());
    edits(&mut store, &wide(2, 3));
    written(&mut store, 1, Written::Landed);
    assert_eq!(reads(&mut store, at(3, wide(9, 5))), []);
    assert!(store.is_saved() && shows(&store, &wide(9, 5)));
}

#[test]
fn a_drawing_whose_file_went_is_kept_and_written_back_only_when_asked() {
    let mut store = holding(start());
    assert_eq!(gone(&mut store), []);
    assert_eq!(store.kept(), adrift(false));
    assert_eq!(
        edits(&mut store, &wide(2, 3)),
        [write(1, 1, wide(2, 4))],
        "over the file it was read from, which files say is not there"
    );
    let overtaken = written(&mut store, 1, Written::Overtaken);
    assert_eq!(overtaken, [Command::Read]);
    assert_eq!(gone(&mut store), []);
    assert_eq!(store.kept(), adrift(true));
    assert_eq!(store.step(Input::Again), [Command::Read]);
    assert_eq!(gone(&mut store), [], "a node reached again writes nothing");
    assert_eq!(store.kept(), adrift(true));
    assert_eq!(store.step(Input::PutBack), [Command::Read]);
    let back = Command::Write {
        write: 2,
        document: wide(2, 4),
        over: None,
    };
    assert_eq!(gone(&mut store), [back]);
    written(&mut store, 2, Written::Landed);
    assert_eq!(reads(&mut store, at(2, wide(2, 4))), []);
    assert_eq!(store.kept(), None);
    assert!(shows(&store, &wide(2, 4)));
}

#[test]
fn a_save_that_landed_before_its_file_went_is_not_said_unsaved() {
    let mut store = holding(start());
    edits(&mut store, &wide(2, 3));
    written(&mut store, 1, Written::Landed);
    assert_eq!(gone(&mut store), []);
    assert_eq!(store.kept(), adrift(false));
}

#[test]
fn a_file_that_is_no_canvas_any_more_is_said_and_left_alone() {
    let mut store = holding(start());
    edits(&mut store, &wide(2, 3));
    let overtaken = written(&mut store, 1, Written::Overtaken);
    assert_eq!(overtaken, [Command::Read]);
    assert_eq!(no_canvas(&mut store), []);
    let by = &Unshown::NoDocument;
    assert_eq!(store.kept(), Some(Kept::Adrift { by, unsaved: true }));
    assert_eq!(store.step(Input::Again), [Command::Read]);
    assert_eq!(no_canvas(&mut store), []);
    let back = reads(&mut store, start());
    assert_eq!(back, [write(2, 1, wide(2, 4))], "a canvas is there again");
    assert_eq!(store.kept(), None);
}

#[test]
fn what_is_not_saved_is_said_where_something_else_took_a_path_that_held_no_file() {
    let by = &Unshown::NoDocument;
    let unsaved = Some(Kept::Adrift { by, unsaved: true });
    let mut put_back = holding(start());
    edits(&mut put_back, &wide(2, 3));
    written(&mut put_back, 1, Written::Overtaken);
    gone(&mut put_back);
    assert_eq!(put_back.step(Input::PutBack), [Command::Read]);
    assert_eq!(no_canvas(&mut put_back), []);
    assert_eq!(put_back.kept(), unsaved);
}

#[test]
fn a_refused_save_keeps_the_strokes_and_says_why() {
    let mut store = holding(start());
    edits(&mut store, &wide(2, 3));
    let why = "Only ada may write in here.";
    written(&mut store, 1, Written::Refused(why.into()));
    assert_eq!(reads(&mut store, start()), []);
    assert_eq!(store.kept(), Some(Kept::Unsaved(why)));
    assert!(shows(&store, &wide(2, 3)));
    assert_eq!(store.step(Input::Again), [Command::Read]);
    let again = reads(&mut store, start());
    assert_eq!(again, [write(2, 1, wide(2, 4))]);
}
