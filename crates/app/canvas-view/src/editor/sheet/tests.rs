//! What the sheet keeps of the editor's document, once that is another.
use std::sync::Arc;

use canvas_document::changes::Changes;
use canvas_document::document::keep_picture;
use canvas_document::testing::{canvas, container, pictured, rectangle};
use grida_editor::document::Mutation;
use grida_editor::editor::{Editor, Recording};
use grida_editor::history::Origin;

use super::*;
use crate::drawing::Beneath;

#[test]
fn a_node_put_in_another_frame_stands_there_for_whoever_asked_before() {
    let frame = |id: &str, across: f32| container(id, [across, 0., 100., 100.], |_| {});
    let node = rectangle("node", [10., 10., 20., 20.], |_| {});
    let frames = vec![frame("one", 0.).with([node]), frame("two", 500.)];
    let (mut editor, _): (Editor, Changes) = Changes::open(&canvas([("s", frames)]), "s").unwrap();
    let pictures = Rc::new(Pictures::of(&Default::default(), true));
    let mut sheet = Sheet::new(editor.document(), [], pictures, HashSet::new());
    let id = "node".to_owned();
    let stands = |sheet: &Sheet, editor: &Editor| {
        let document = editor.document();
        let scene = Scene { sheet, document };
        (scene.parent_of(&id), scene.world_bounds(&id).map(|at| at.x))
    };
    assert_eq!(stands(&sheet, &editor), (Some("one".to_owned()), Some(10.)));
    let moves = Mutation::Move {
        ids: vec![id.clone()],
        parent: Some("two".to_owned()),
        index: 0,
    };
    editor
        .dispatch(vec![moves], Origin::Local, Recording::Silent)
        .unwrap();
    let damage = editor.take_damage();
    sheet.touch(editor.document(), &damage);
    assert_eq!(
        stands(&sheet, &editor),
        (Some("two".to_owned()), Some(510.))
    );
}

#[test]
fn a_frame_keeps_to_no_picture_that_is_another_now() {
    let mut pictures = document::Pictures::new();
    let sky = keep_picture(&mut pictures, "png", b"day");
    let frame = container("f", [0., 0., 100., 100.], |_| {});
    let frame = frame.with([pictured("sky", [0., 0., 50., 50.], sky)]);
    let (editor, _) = Changes::open(&canvas([("s", vec![frame])]), "s").unwrap();
    let kept = Rc::new(Pictures::of(&pictures, true));
    let mut sheet = Sheet::new(editor.document(), [], kept, HashSet::new());
    let shown = |sheet: &Sheet| {
        let document = editor.document();
        let drawing = Scene { sheet, document }.drawing(&"f".to_owned()).unwrap();
        drawing.paint(1., None, None, &Beneath::default());
        drawing.key()
    };
    let day = shown(&sheet);
    keep_picture(&mut pictures, "png", b"pasted");
    sheet.furnish(&pictures, HashSet::new());
    assert_eq!(shown(&sheet), day);
    for picture in pictures.values_mut() {
        picture.bytes = Arc::from(&b"night"[..]);
    }
    sheet.furnish(&pictures, HashSet::new());
    assert_ne!(shown(&sheet), day);
}
