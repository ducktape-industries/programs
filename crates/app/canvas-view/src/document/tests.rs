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
fn a_node_keeps_its_spelling_but_compares_by_value() {
    let file = br#"{"clock":1,"nodes":{"a":{ "y": 2, "type": "rect", "x": 1.5 }},"scenes":[]}"#;
    let read = Document::read(file, &Document::default()).unwrap();
    let same =
        diff(json!({"nodes": {"a": {"op": "put", "node": {"x": 1.5, "y": 2, "type": "rect"}}}}));
    assert!(read.holds(&same));
    let applied = read.applied(&same);
    assert!(read.shows(&applied));
    assert!(read.diff_to(&applied).is_empty());
    assert_eq!(serde_json::to_vec(&read).unwrap().as_slice(), file);
}

#[test]
fn editing_one_text_leaves_every_other_number_in_the_file_alone() {
    let file = br#"{"clock":1,"nodes":{"a":{ "x":193.39999999999998 },"b":{"y":462.79999999999995},"c":{"text":"one","x":193.39999999999998,"y":462.79999999999995}},"scenes":[]}"#;
    let read = Document::read(file, &Document::default()).unwrap();
    let mut draft = read.clone();
    let mut fields = draft.nodes["c"].fields();
    assert_eq!(fields["x"], json!(193.39999999999998));
    assert_eq!(fields["y"], json!(462.79999999999995));
    fields.insert("text".to_owned(), json!("two"));
    draft
        .nodes
        .insert("c".to_owned(), Node::of(&Value::Object(fields)).unwrap());
    let edit = read.diff_to(&draft);
    assert_eq!(
        edit,
        diff(json!({"nodes":{"c":{"op":"patch","fields":{"text":{"op":"put","value":"two"}}}}}))
    );
    let saved = read.applied(&edit);
    let expected = std::str::from_utf8(file).unwrap().replace("one", "two");
    assert_eq!(serde_json::to_string(&saved).unwrap(), expected);
    let reopened = Document::read(expected.as_bytes(), &saved).unwrap();
    assert!(reopened.diff_to(&draft).is_empty());
}

#[test]
fn a_patch_keeps_the_other_fields_as_the_writer_left_them() {
    let file = br#"{"clock":3,"scenes":[],"nodes":{
        "a":{"unknown":{ "z": [1.2300, "\u0061"], "a": false }, "x":1}
    }}"#;
    let read = Document::read(file, &Document::default()).unwrap();
    let moved = document(
        json!({"a":{"x":2,"unknown":{"a":false,"z":[1.23,"a"]}}}),
        &[],
    );
    let change = read.diff_to(&moved);
    let only_x = diff(json!({"nodes":{"a":{"op":"patch","fields":{"x":{"op":"put","value":2}}}}}));
    assert_eq!(change, only_x);
    let saved = read.applied(&change);
    assert!(saved.shows(&moved));
    assert!(saved.holds(&change));
    assert!(!read.holds(&change));
    assert!(saved.diff_to(&moved).is_empty());
    let written = serde_json::to_string(&saved).unwrap();
    assert!(written.contains(r#"{ "z": [1.2300, "\u0061"], "a": false }"#));
}

#[test]
fn a_reordered_file_does_not_change_a_nested_field_but_a_reordered_list_does() {
    let file = br#"{"clock":1,"scenes":[],"nodes":{"a":{"fills":[{"y":1,"x":0},2]}}}"#;
    let read = Document::read(file, &Document::default()).unwrap();
    let same = document(json!({"a":{"fills":[{"x":0,"y":1},2]}}), &[]);
    let moved = document(json!({"a":{"fills":[2,{"x":0,"y":1}]}}), &[]);
    assert!(read.shows(&same));
    assert!(read.diff_to(&same).is_empty());
    assert!(!read.shows(&moved));
    let change = read.diff_to(&moved);
    assert!(read.applied(&change).shows(&moved));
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
