use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::{End, Piece, filled, heard, noted, pieces, stream};

fn bound() -> Map<String, Value> {
    let Value::Object(bound) = json!({
        "number": 7,
        "repo": "notes",
        "change": { "change": { "source_head": "abc", "reviews": [{ "id": 4 }] } },
    }) else {
        unreachable!()
    };
    bound
}

#[test]
fn a_streamed_call_from_a_later_workspace_reads_as_what_this_build_knows_of_it() {
    let measured = stream::event("measured", r#"{"id":7}"#);
    assert_eq!((heard(&measured), noted(&measured)), (None, None));
    let ran = json!({ "id": 7, "exit_code": 0, "stdout": "done", "cost": { "seconds": 3 } });
    let ended = stream::event(stream::ENDED, &ran.to_string());
    let end = End {
        said: ran,
        refused: false,
    };
    assert_eq!((heard(&ended), noted(&ended)), (Some(end), None));
    let line = json!({ "line": "alive", "load": 2 });
    let note = stream::event(stream::NOTE, &line.to_string());
    assert_eq!((heard(&note), noted(&note)), (None, Some(line)));
}

#[test]
fn a_reference_alone_keeps_its_type_and_inside_text_is_written_in() {
    let body = json!({ "squash_merge": {
        "repo": "$repo",
        "change": "$number",
        "expected_from": "$change.change.source_head",
        "first": "$change.change.reviews.0.id",
        "message": "Merge #$number of $repo.",
        "held": { "ref": ["$change.change.reviews"] },
    } });
    let said = filled(&body, &bound(), &BTreeSet::new()).unwrap();
    assert_eq!(
        said,
        json!({ "squash_merge": {
            "repo": "notes",
            "change": 7,
            "expected_from": "abc",
            "first": 4,
            "message": "Merge #7 of notes.",
            "held": { "ref": [[{ "id": 4 }]] },
        } })
    );
}

#[test]
fn a_doubled_dollar_is_one_and_a_dollar_before_no_name_is_refused() {
    let said = filled(&json!("costs $$5 for $repo"), &bound(), &BTreeSet::new()).unwrap();
    assert_eq!(said, json!("costs $5 for notes"));
    let refused = pieces("costs $5").unwrap_err();
    assert!(refused.contains("write $$ for a dollar sign"), "{refused}");
    assert_eq!(
        pieces("$a.b..c").unwrap_err(),
        "`$a.b..c`: a $ starts no name here; write $$ for a dollar sign"
    );
    assert_eq!(
        pieces("x $a.b.").unwrap(),
        vec![
            Piece::Text("x ".into()),
            Piece::Ref(vec!["a", "b"]),
            Piece::Text(".".into())
        ]
    );
}

#[test]
fn a_path_that_reaches_nothing_says_where_it_stopped() {
    let missing = filled(
        &json!("$change.change.target_head"),
        &bound(),
        &BTreeSet::new(),
    )
    .unwrap_err();
    assert_eq!(
        missing,
        "$change.change has no target_head: it is an object"
    );
    let deeper = filled(&json!("$repo.name"), &bound(), &BTreeSet::new()).unwrap_err();
    assert_eq!(deeper, "$repo has no name: it is a string");
    let unset = filled(&json!("$merged"), &bound(), &BTreeSet::new()).unwrap_err();
    assert_eq!(unset, "$merged is not set");
}

#[test]
fn an_absent_optional_input_leaves_its_key_out_and_is_refused_inside_text_or_a_list() {
    let absent = BTreeSet::from(["offset".to_owned()]);
    let body = json!({ "path": "$repo", "offset": "$offset", "nested": { "offset": "$offset" } });
    let said = filled(&body, &bound(), &absent).unwrap();
    assert_eq!(said, json!({ "path": "notes", "nested": {} }));
    let inside = filled(&json!("from $offset"), &bound(), &absent).unwrap_err();
    assert_eq!(inside, "$offset is not set");
    let listed = filled(&json!(["$offset"]), &bound(), &absent).unwrap_err();
    assert_eq!(listed, "$offset is not set");
}

#[test]
fn a_path_names_a_variant_in_snake_case_only() {
    let Value::Object(bound) = json!({ "merged": { "merged": { "oid": "ab" } } }) else {
        unreachable!()
    };
    let said = filled(&json!("$merged.merged.oid"), &bound, &BTreeSet::new()).unwrap();
    assert_eq!(said, json!("ab"));
    let rust = filled(&json!("$merged.Merged.oid"), &bound, &BTreeSet::new()).unwrap_err();
    assert_eq!(rust, "$merged has no Merged: it is an object");
}

#[test]
fn control_cursor_selects_a_branch_and_restores_nested_bindings() {
    use super::flow::{Cursor, Node};
    let branch = Node::If(
        json!("$flag"),
        vec![Node::Send(1)].into(),
        vec![Node::Send(2)].into(),
    );
    for (flag, selected) in [(true, 1), (false, 2)] {
        let mut bound = Map::from_iter([("flag".into(), json!(flag))]);
        let original = bound.clone();
        let mut cursor = Cursor::new(vec![branch.clone(), Node::Send(3)].into());
        let absent = BTreeSet::new();
        assert_eq!(cursor.next(&mut bound, &absent).unwrap(), Some(selected));
        bound.insert("local".into(), json!("reply"));
        assert_eq!(cursor.next(&mut bound, &absent).unwrap(), Some(3));
        assert_eq!(bound, original);
        assert_eq!(cursor.next(&mut bound, &absent).unwrap(), None);
    }
}

#[test]
fn control_cursor_resumes_each_body_in_order_without_leaking_previous_results() {
    use super::flow::{Cursor, Node};
    let body = vec![Node::Send(0), Node::Send(1)].into();
    let each = Node::Each(json!(["a", "b"]), "item".into(), body);
    let mut cursor = Cursor::new(vec![each, Node::Send(2)].into());
    let mut bound = Map::new();
    let absent = BTreeSet::new();
    for item in ["a", "b"] {
        assert_eq!(cursor.next(&mut bound, &absent).unwrap(), Some(0));
        assert_eq!(bound["item"], json!(item));
        assert!(!bound.contains_key("reply"));
        bound.insert("reply".into(), json!(item));
        assert_eq!(cursor.next(&mut bound, &absent).unwrap(), Some(1));
        assert_eq!(bound["reply"], json!(item));
    }
    assert_eq!(cursor.next(&mut bound, &absent).unwrap(), Some(2));
    assert!(bound.is_empty());
    assert_eq!(cursor.next(&mut bound, &absent).unwrap(), None);
}

#[test]
fn control_cursor_skips_empty_lists_and_rejects_wrong_operand_types() {
    use super::flow::{Cursor, Node};
    let mut bound = Map::new();
    let absent = BTreeSet::new();
    let empty = Node::Each(json!([]), "item".into(), vec![Node::Send(0)].into());
    let mut cursor = Cursor::new(vec![empty, Node::Send(1)].into());
    assert_eq!(cursor.next(&mut bound, &absent).unwrap(), Some(1));
    for (node, why) in [
        (
            Node::If(json!(1), vec![].into(), vec![].into()),
            "if: expected a boolean",
        ),
        (
            Node::Each(json!(false), "item".into(), vec![].into()),
            "each: expected an array",
        ),
    ] {
        let mut cursor = Cursor::new(vec![node].into());
        assert_eq!(cursor.next(&mut bound, &absent).unwrap_err(), why);
    }
}
