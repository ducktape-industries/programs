//! What is edited on a canvas, told as what its file will say.
use grida::cg::prelude::{TextDecorationLine, TextDecorationRec};

use super::*;
use crate::testing::{canvas, rectangle, text};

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
    let words = canvas([("s", vec![words])]).nodes["new"].record.clone();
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
