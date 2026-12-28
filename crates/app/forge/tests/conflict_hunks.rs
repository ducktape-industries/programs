//! Conflict refusals carry all source ranges and leave objects and refs unchanged.
use crate::common;
use common::*;
use serde_json::{Value, json};

#[test]
fn squash_refuses_every_hunk_and_nontext_conflict_without_writing() {
    let sandbox = founded();
    create(&sandbox, "project", HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(
        &mut store,
        &[],
        1,
        &[
            ("a", b"a\nb\nc\nd\ne\nf\ng\nh\ni\n"),
            ("binary", b"\0a"),
            ("gone", b"a\n"),
        ],
    );
    let target = file_commit(
        &mut store,
        &[root],
        2,
        &[
            ("a", b"extra\na\nb\nc\nD\ne\nf\ng\nH\ni\n"),
            ("added", b"x\n"),
            ("binary", b"\0b"),
        ],
    );
    let change = file_commit(
        &mut store,
        &[root],
        3,
        &[
            ("a", b"a\nb\nc\nDD\ne\nf\ng\nHH\ni\n"),
            ("added", b"y\n"),
            ("binary", b"\0c"),
            ("gone", b"b\n"),
        ],
    );
    let zero = Hash::Sha1.zero();
    push(
        &sandbox,
        OWNER,
        "project",
        &[
            (zero, target, "refs/heads/main"),
            (zero, change, "refs/heads/feature"),
        ],
        &pack_of(&store, &all_ids(&store)),
    )
    .unwrap();
    let blobs = sandbox.blob_count();
    let refs = refs_of(&sandbox, "project");
    let error = refused(
        &sandbox,
        OWNER,
        &Op::SquashMerge {
            repo: "project".into(),
            into: b"refs/heads/main".to_vec(),
            from: forge::Revision::Ref(b"refs/heads/feature".to_vec()),
            expected_into: target.to_hex(),
            expected_from: change.to_hex(),
            message: Some("merge".into()),
            change: None,
        },
    );
    assert_eq!(error.code, code::WRONG_STATE);
    let mut lines = error.message.lines();
    let first = lines.next().unwrap();
    assert!(first.contains("nothing was written"), "{first}");
    assert!(
        first.contains("commit a merge of the target on top of the source"),
        "{first}"
    );
    let diagnostic: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let range = |start, count, text| json!({ "start": start, "count": count, "text": text });
    assert_eq!(
        diagnostic,
        json!({ "conflicts": [
        { "path": "a", "kind": "both-changed", "base": range(4, 1, "d\n"), "target": range(5, 1, "D\n"), "change": range(4, 1, "DD\n") },
        { "path": "a", "kind": "both-changed", "base": range(8, 1, "h\n"), "target": range(9, 1, "H\n"), "change": range(8, 1, "HH\n") },
        { "path": "added", "kind": "add-add", "base": range(0, 0, ""), "target": range(1, 1, "x\n"), "change": range(1, 1, "y\n") },
        { "path": "binary", "reason": "binary" },
        { "path": "gone", "reason": "deleted" }
    ] })
    );
    assert_eq!(
        lines.collect::<Vec<_>>(),
        vec![
            "\"a\" both-changed base 4,1 target 5,1 change 4,1",
            "\"a\" both-changed base 8,1 target 9,1 change 8,1",
            "\"added\" add-add base 0,0 target 1,1 change 1,1",
            "\"binary\" binary",
            "\"gone\" deleted",
        ]
    );
    assert_eq!(sandbox.blob_count(), blobs);
    assert_eq!(refs_of(&sandbox, "project"), refs);
}
