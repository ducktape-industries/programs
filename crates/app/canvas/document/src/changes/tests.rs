//! What is edited on a canvas, told as what its file will say.
use grida::cg::prelude::{TextDecorationLine, TextDecorationRec};

use super::*;
use crate::testing::{Stands, canvas, container, pictured, rectangle, text};

#[test]
fn what_was_drawn_is_in_the_file_as_it_was_told() {
    let document = canvas([("s", vec![rectangle("old", [0., 0., 9., 9.], |_| {})])]);
    let (mut editor, mut changes) = Changes::open(&document, "s").unwrap();
    changes.stem("t".to_owned());
    let words = text("new", [5., 5.], "Total", |words| {
        words.text_style.text_decoration = Some(TextDecorationRec {
            text_decoration_line: TextDecorationLine::None,
            text_decoration_color: None,
            text_decoration_style: None,
            text_decoration_skip_ink: None,
            text_decoration_thickness: None,
        });
    });
    let words = canvas([("s", vec![words])]).nodes["new"].record().clone();
    let insert = Mutation::Insert {
        parent: None,
        index: 1,
        fragment: Box::new(Fragment {
            id: "new".to_owned(),
            name: None,
            node: words,
            children: Vec::new(),
        }),
    };
    let drawn = editor.dispatch(vec![insert], Origin::Local, Recording::Silent);
    assert!(drawn.is_ok());
    let edit = changes.take(&editor).unwrap();
    let written = document.laid(&edit).write().unwrap();
    let read = Document::read(&written, &document).unwrap();
    assert!(read.holds(&edit));
    assert_eq!(&read, changes.draft());
}

#[test]
fn clearing_a_background_is_an_edit_too() {
    let color = grida::cg::CGColor::from_rgba(10, 20, 30, 255);
    let document = Document::begun("s", color);
    let (mut editor, mut changes) = Changes::open(&document, "s").unwrap();
    changes.stem("t".to_owned());
    assert_eq!(editor.background_color(), Some(color));
    let clear = Mutation::SceneBackground { color: None };
    assert!(
        editor
            .dispatch(vec![clear], Origin::Local, Recording::Silent)
            .is_ok()
    );
    let edit = changes.take(&editor).unwrap();
    let written = document.laid(&edit).write().unwrap();
    let read = Document::read(&written, &document).unwrap();
    assert_eq!(read.scenes["s"].ground, None);
    assert!(read.holds(&edit));
}

#[test]
fn ids_from_other_editors_remain_theirs() {
    let document = canvas([("t-1", vec![rectangle("t-1_", [0., 0., 2., 2.], |_| {})])]);
    let mut names = Names::default();
    let id = "n1".to_owned();
    let made = names.of(&id, "t", &document);
    assert_ne!(made, "t-1");
    assert_ne!(made, "t-1_");
    assert_eq!(names.id(&made), id);
    assert_eq!(names.of(&id, "t", &document), made);
}

/// Two screens, one with a box in a box.
fn screens() -> Document {
    let button = container("button", [4., 4., 40., 20.], |_| {});
    let label = text("label", [2., 2.], "Total", |_| {});
    let sum = text("sum", [20., 2.], "4.50", |_| {});
    let rule = rectangle("rule", [4., 30., 40., 1.], |_| {});
    let one = container("one", [0., 0., 100., 100.], |_| {});
    let other = container("other", [0., 200., 100., 100.], |_| {});
    let row = rectangle("row", [0., 0., 50., 9.], |_| {});
    canvas([(
        "s",
        vec![
            one.with([button.with([label, sum]), rule]),
            other.with([row]),
        ],
    )])
}

fn moved(id: &str, x: f32) -> Mutation {
    let set = grida_editor::document::PropPatch {
        position: Some((x, 0.)),
        ..Default::default()
    };
    let set = Box::new(set);
    let id = id.to_owned();
    Mutation::Patch { id, set }
}

fn put_down(parent: Option<&str>, stands: Stands) -> Mutation {
    let fragment = Fragment {
        id: stands.id,
        name: Some("put down".to_owned()),
        node: stands.node.record().clone(),
        children: Vec::new(),
    };
    Mutation::Insert {
        parent: parent.map(str::to_owned),
        index: 1,
        fragment: Box::new(fragment),
    }
}

/// What a canvas is after `done`, each of it told by itself, with `opened` alone in the editor.
fn after(opened: &[&str], done: Vec<Mutation>) -> Document {
    let mut document = screens();
    let (mut editor, mut changes) = Changes::open_shut(&document, "s").unwrap();
    changes.stem("t".to_owned());
    for frame in opened {
        assert!(changes.opens(frame, &mut editor));
    }
    assert!(changes.is_empty(), "nobody edited what was only opened");
    for mutation in done {
        let dispatched = editor.dispatch(vec![mutation], Origin::Agent, Recording::Silent);
        assert!(dispatched.is_ok());
        document.does(&changes.takes(&editor).unwrap());
        assert_eq!(&document, changes.draft());
    }
    document
}

#[test]
fn a_frame_nobody_opened_is_moved_with_all_that_stands_in_it() {
    let document = screens();
    let (editor, _) = Changes::open_shut(&document, "s").unwrap();
    let own = |id: &str| editor.document().children(Some(&id.to_owned())).len();
    assert_eq!([own("one"), own("other")], [0, 0]);
    let after = after(&[], vec![moved("one", 7.)]);
    assert_eq!(after.links(), document.links());
    assert_eq!(after.frame_area("one").unwrap().at, [7., 0.]);
    assert_eq!(after.nodes["label"], document.nodes["label"]);
}

#[test]
fn an_opened_frame_has_what_stands_in_it_in_its_order() {
    let document = screens();
    let (mut editor, mut changes) = Changes::open_shut(&document, "s").unwrap();
    assert!(changes.opens("one", &mut editor));
    let own = |id: &str| editor.document().children(Some(&id.to_owned()));
    for id in ["one", "button"] {
        assert_eq!(own(id), document.children(id));
    }
    assert!(own("other").is_empty(), "nobody opened that one");
}

#[test]
fn what_an_opened_frame_holds_goes_where_it_goes() {
    let remove = |id: &str| Mutation::Remove { id: id.to_owned() };
    let gone = after(&["one"], vec![remove("one")]);
    let left: Vec<&String> = gone.nodes.keys().collect();
    assert_eq!(left, ["other", "row"]);
    assert_eq!(gone.children("s"), ["other"]);
    assert_eq!(gone.links().len(), 3);
    let into = Mutation::Move {
        ids: vec!["one".to_owned()],
        parent: Some("other".to_owned()),
        index: 0,
    };
    let within = after(&["one", "other"], vec![into, moved("button", 1.)]);
    assert_eq!(within.children("other"), ["one", "row"]);
    assert_eq!(within.children("one"), ["button", "rule"]);
    assert_eq!(within.children("button"), ["label", "sum"]);
}

#[test]
fn steps_told_one_by_one_come_to_what_the_whole_edit_is() {
    let before = screens();
    let done = || {
        let paid = text("n1", [1., 1.], "Paid", |_| {});
        let remove = Mutation::Remove {
            id: "label".to_owned(),
        };
        vec![put_down(Some("button"), paid), moved("button", 9.), remove]
    };
    let (mut editor, mut changes) = Changes::open(&before, "s").unwrap();
    changes.stem("t".to_owned());
    let dispatched = editor.dispatch(done(), Origin::Agent, Recording::Silent);
    assert!(dispatched.is_ok());
    let whole = before.laid(&changes.take(&editor).unwrap());
    let steps = after(&["one"], done());
    assert_eq!(steps, whole);
    assert_eq!(before.laid(&before.edit_to(&steps)), whole);
}

#[test]
fn an_edit_brings_the_pictures_new_with_it_and_no_other() {
    let mut pictures = Pictures::new();
    let page = keep_picture(&mut pictures, "png", b"page");
    let mut document = canvas([("s", vec![pictured("a", [0., 0., 9., 9.], page.clone())])]);
    document.pictures = pictures;
    let mut theirs = document.clone();
    let replaced = theirs.pictures.get_mut(file::picture_named(&page)).unwrap();
    replaced.bytes = Arc::from(&b"replaced"[..]);
    let (mut editor, mut changes) = Changes::open(&document, "s").unwrap();
    changes.stem("t".to_owned());
    let mut done = |changes: &mut Changes, mutation| {
        let dispatched = editor.dispatch(vec![mutation], Origin::Local, Recording::Silent);
        assert!(dispatched.is_ok());
        changes.take(&editor).unwrap()
    };
    let edit = done(&mut changes, moved("a", 7.));
    assert_eq!(theirs.laid(&edit).pictures, theirs.pictures);
    let drawn = changes.keeps_picture("png", b"drawn");
    let shows = pictured("n1", [0., 20., 9., 9.], drawn.clone());
    let edit = done(&mut changes, put_down(None, shows));
    let laid = theirs.laid(&edit);
    let bytes = |picture| &*laid.picture(picture).unwrap().bytes;
    assert_eq!([bytes(&page), bytes(&drawn)], [&b"replaced"[..], b"drawn"]);
}
