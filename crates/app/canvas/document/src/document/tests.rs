//! One state of a canvas made into another.
use super::*;
use crate::testing::{Stands, canvas, container, rectangle, text};

mod taken_back;
mod two_writers;

/// A box ten wide, `x` from the left.
fn shape(id: &str, x: f32) -> Stands {
    rectangle(id, [x, 0., 10., 10.], |_| {})
}

fn words(id: &str, words: &str) -> Stands {
    text(id, [0., 0.], words, |_| {})
}

fn frame(id: &str) -> Stands {
    container(id, [0., 0., 100., 100.], |_| {})
}

#[test]
fn an_edit_takes_one_document_to_the_other_and_names_only_what_is_another() {
    let before = canvas([("s", vec![shape("a", 1.), words("b", "b"), shape("d", 1.)])]);
    let stands = vec![shape("a", 2.), shape("c", 0.), shape("d", 1.)];
    let after = canvas([("t", Vec::new()), ("s", stands)]);
    let edit = before.edit_to(&after);
    let touched: Vec<&String> = edit.nodes.keys().collect();
    assert_eq!(touched, ["a", "b", "c"]);
    assert_eq!(before.laid(&edit), after);
    assert_eq!(after.scene_ids(), ["t", "s"]);
    assert!(after.holds(&edit) && !before.holds(&edit));
    assert!(before.edit_to(&before).is_empty());
}

#[test]
fn a_frame_is_named_by_its_node_or_else_by_its_id() {
    let home = frame("f").called("Home").with([shape("r", 1.)]);
    let frames = canvas([("s", vec![home, frame("g")])]).frames();
    let named: Vec<(&str, &str)> = (frames.iter())
        .map(|frame| (frame.id.as_str(), frame.name.as_str()))
        .collect();
    assert_eq!(named, [("f", "Home"), ("g", "g")]);
}

#[test]
fn a_copy_shares_its_nodes_and_an_edit_replaces_only_the_nodes_it_names() {
    let before = canvas([("s", vec![shape("a", 1.), words("b", "b")])]);
    let is_shared = |other: &Document| Arc::ptr_eq(&other.nodes["a"].0, &before.nodes["a"].0);
    assert!(is_shared(&before.clone()));
    let without = canvas([("s", vec![shape("a", 1.)])]);
    let after = before.laid(&before.edit_to(&without));
    assert!(is_shared(&after) && !after.nodes.contains_key("b"));
}

#[test]
fn a_file_read_over_the_document_known_shares_the_nodes_nobody_changed() {
    for others in [1, 100] {
        let shapes = |moved: f32| {
            let shapes = (0..others).map(|at| {
                let by = if at == 0 { moved } else { 0. };
                shape(&format!("n{at}"), at as f32 + by)
            });
            shapes.collect::<Vec<_>>()
        };
        let known = canvas([("s", [shapes(0.), vec![words("a", "a")]].concat())]);
        let moved = canvas([("s", shapes(7.))]);
        let read = Document::read(&moved.write().unwrap(), &known).unwrap();
        assert_eq!(read, moved);
        let is_shared = |(id, node): &(&String, &Node)| {
            (known.nodes.get(*id)).is_some_and(|known| Arc::ptr_eq(&known.0, &node.0))
        };
        let anew: Vec<&String> = (read.nodes.iter())
            .filter(|node| !is_shared(node))
            .map(|(id, _)| id)
            .collect();
        assert_eq!(anew, ["n0"], "of {others} others");
    }
}

#[test]
fn a_frames_words_are_its_texts_in_the_order_they_are_drawn_and_none_that_is_off() {
    let sign_in = |is_on: bool| {
        let head = text("head", [0., 0.], "Welcome back", |head| head.active = is_on);
        let form = frame("form").with([words("mail", "Email")]);
        canvas([(
            "s",
            vec![frame("f").with([head, form]), words("hint", "On no frame")],
        )])
    };
    assert_eq!(sign_in(true).words_on("f"), ["Welcome back", "Email"]);
    assert_eq!(sign_in(false).words_on("f"), ["Email"]);
}
