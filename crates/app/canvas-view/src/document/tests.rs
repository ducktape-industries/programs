//! Grida's diffs applied to a document, and the diff between two documents.
use serde_json::{Value, json};

use super::*;

mod two_writers;

fn document(nodes: Value, scenes: &[&str]) -> Document {
    let file = json!({"clock": 0, "nodes": nodes, "scenes": scenes}).to_string();
    Document::read(file.as_bytes(), &Document::default()).unwrap()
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
fn a_frame_is_named_by_its_node_or_else_by_its_id() {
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
}

#[test]
fn a_node_reads_as_its_compact_text_whatever_order_and_spacing_the_file_wrote() {
    let file =
        r#"{"clock": 1, "nodes": {"a": { "y": 2, "type": "rect", "x": 1.5 }}, "scenes": []}"#;
    let read = Document::read(file.as_bytes(), &Document::default()).unwrap();
    assert_eq!(read.nodes["a"].text(), r#"{"type":"rect","x":1.5,"y":2}"#);
    let same =
        diff(json!({"nodes": {"a": {"op": "put", "node": {"x": 1.5, "y": 2, "type": "rect"}}}}));
    assert!(read.holds(&same));
    assert!(read.diff_to(&read.applied(&same)).is_empty());
    let written = serde_json::to_string(&read).unwrap();
    assert_eq!(
        written,
        r#"{"clock":1,"nodes":{"a":{"type":"rect","x":1.5,"y":2}},"scenes":[]}"#
    );
}

#[test]
fn a_copy_shares_its_nodes_and_a_diff_replaces_only_the_nodes_it_names() {
    let before = document(
        json!({"a": {"type": "rect"}, "b": {"type": "text"}}),
        &["s"],
    );
    let copy = before.clone();
    assert!(Arc::ptr_eq(&copy.nodes["a"].0, &before.nodes["a"].0));
    let after = before.applied(&diff(json!({"nodes": {"b": {"op": "remove"}}})));
    assert!(Arc::ptr_eq(&after.nodes["a"].0, &before.nodes["a"].0));
}

#[test]
fn a_file_read_over_the_document_known_shares_the_nodes_nobody_changed() {
    for others in [1, 100] {
        let nodes: Map<String, Value> = (0..others)
            .map(|at| (format!("n{at}"), json!({"type": "rect", "x": at})))
            .chain([("a".to_owned(), json!({"type": "text"}))])
            .collect();
        let known = document(Value::Object(nodes), &["s"]);
        let moved = known.applied(&diff(json!({"nodes": {"a": {"op": "remove"}, "n0": {
            "op": "patch", "fields": {"x": {"op": "put", "value": 7}}
        }}})));
        let file = serde_json::to_vec(&moved).unwrap();
        let read = Document::read(&file, &known).unwrap();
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
fn the_grida_file_carries_the_meta_fields_the_nodes_and_the_scene_order() {
    let nodes = json!({
        "__doc_meta__": {"type": "__doc_meta__", "id": "__doc_meta__", "links": {"s": ["f"]}, "images": {"i": 1}},
        "f": {"type": "container", "name": "Home"}
    });
    let file = serde_json::to_value(document(nodes, &["s"]).grida1()).unwrap();
    let expected = json!({
        "version": GRIDA_SCHEMA,
        "document": {
            "links": {"s": ["f"]},
            "images": {"i": 1},
            "bitmaps": {},
            "nodes": {"f": {"type": "container", "name": "Home"}},
            "scenes_ref": ["s"]
        }
    });
    assert_eq!(file, expected);
}

#[test]
fn a_frames_words_are_its_texts_in_the_order_they_are_drawn_and_none_that_is_off() {
    let sign_in = document(
        json!({
            "__doc_meta__": {"links": {"s": ["f"], "f": ["head", "form"], "form": ["mail", "f"]}},
            "f": {"type": "container", "name": "Sign in"},
            "head": {"type": "tspan", "text": "Welcome back"},
            "form": {"type": "container", "name": "Form"},
            "mail": {"type": "tspan", "text": "Email"},
            "hint": {"type": "tspan", "text": "On no frame"}
        }),
        &["s"],
    );
    assert_eq!(sign_in.words_on("f"), ["Welcome back", "Email"]);
    let off = json!({"type": "tspan", "text": "Welcome back", "active": false});
    let change = json!({"nodes": {"head": {"op": "put", "node": off}}});
    assert_eq!(sign_in.applied(&diff(change)).words_on("f"), ["Email"]);
}
