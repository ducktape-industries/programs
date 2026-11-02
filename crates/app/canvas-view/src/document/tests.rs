//! Grida's diffs applied to a document, and the diff between two documents.
use serde_json::{Value, json};

use super::*;

fn document(nodes: Value, scenes: &[&str]) -> Document {
    Document {
        clock: 0,
        nodes: nodes.as_object().unwrap().clone(),
        scenes: scenes.iter().map(|scene| scene.to_string()).collect(),
    }
}

fn diff(value: Value) -> DocumentDiff {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_diff_puts_patches_and_removes_nodes_and_orders_scenes() {
    let before = document(
        json!({"a": {"type": "rect", "x": 1, "y": 1}, "b": {"type": "text"}}),
        &["s"],
    );
    let change = diff(json!({
        "nodes": {
            "a": {"op": "patch", "fields": {"x": {"op": "put", "value": 2}, "y": {"op": "delete"}}},
            "b": {"op": "remove"},
            "c": {"op": "put", "node": {"type": "ellipse"}},
            "z": {"op": "patch", "fields": {"x": {"op": "put", "value": 9}}}
        },
        "scenes": [{"op": "add", "id": "t"}, {"op": "add", "id": "s"}, {"op": "remove", "id": "s"}]
    }));
    let after = before.applied(&change);
    assert_eq!(
        after,
        document(
            json!({"a": {"type": "rect", "x": 2}, "c": {"type": "ellipse"}}),
            &["t"]
        )
    );
    let reorder = diff(json!({"scenes": [{"op": "reorder", "ids": ["u", "t"]}]}));
    assert_eq!(after.applied(&reorder).scenes, ["u", "t"]);
}

#[test]
fn the_diff_between_two_documents_takes_one_to_the_other() {
    let before = document(
        json!({"a": {"type": "rect", "x": 1, "y": 1}, "b": {"type": "text"}, "d": {"type": "rect"}}),
        &["s"],
    );
    let after = document(
        json!({"a": {"type": "rect", "x": 2}, "c": {"type": "ellipse"}, "d": {"type": "text"}}),
        &["t", "s"],
    );
    let between = before.diff_to(&after);
    let expected = diff(json!({
        "nodes": {
            "a": {"op": "patch", "fields": {"x": {"op": "put", "value": 2}, "y": {"op": "delete"}}},
            "b": {"op": "remove"},
            "c": {"op": "put", "node": {"type": "ellipse"}},
            "d": {"op": "put", "node": {"type": "text"}}
        },
        "scenes": [{"op": "reorder", "ids": ["t", "s"]}]
    }));
    assert_eq!(between, expected);
    assert_eq!(before.applied(&between), after);
    assert!(before.diff_to(&before).is_empty());
}

#[test]
fn a_document_holds_a_diff_already_in_it() {
    let document = document(json!({"a": {"type": "rect", "x": 2}}), &["s"]);
    let same =
        diff(json!({"nodes": {"a": {"op": "patch", "fields": {"x": {"op": "put", "value": 2}}}}}));
    assert!(document.holds(&same));
    assert!(!document.holds(&diff(json!({"nodes": {"a": {"op": "remove"}}}))));
    assert!(document.holds(&diff(json!({}))));
}

#[test]
fn a_frames_stamp_moves_with_what_it_holds_and_only_with_that() {
    let links = json!({"type": "document", "links": {"s": ["f", "g"], "f": ["r"]}});
    let nodes = json!({
        "__doc_meta__": links,
        "f": {"type": "container", "name": "Home"},
        "g": {"type": "container"},
        "r": {"type": "rectangle", "x": 1}
    });
    let before = document(nodes, &["s"]);
    let frames = before.frames();
    let named: Vec<(&str, &str)> = (frames.iter())
        .map(|frame| (frame.id.as_str(), frame.name.as_str()))
        .collect();
    assert_eq!(named, [("f", "Home"), ("g", "g")]);
    let mut moved = before.clone();
    moved
        .nodes
        .insert("r".into(), json!({"type": "rectangle", "x": 2}));
    let after = moved.frames();
    assert_ne!(after[0].stamp, frames[0].stamp, "a child of f moved");
    assert_eq!(after[1].stamp, frames[1].stamp, "nothing in g moved");
}
