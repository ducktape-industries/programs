//! One file at two snapshots as files_diff shows it: the lines that changed and nothing beside them,
//! what each side is, and in a word why a pair of sides gets no patch.
use files_contract::client::{PATCH_COST, PATCH_SIDE_BYTES};
use text_reads::WHOLE_UP_TO;

use super::*;

const PATH: &str = "/shared/review.md";

// what only an older snapshot names stays on the network while something else holds it
fn keep_every_snapshot(chain: &MockChain) {
    let held = chain.host(PROGRAM).borrow().blobs.clone();
    for (_, blob) in held.iter() {
        chain.put_blob(&blob.kind, blob.body.clone()).unwrap();
    }
}

fn changed(chain: &MockChain, change: Change) -> BlobId {
    keep_every_snapshot(chain);
    commit(chain, vec![change])
}

fn written(chain: &MockChain, bytes: &[u8]) -> BlobId {
    keep_every_snapshot(chain);
    put(chain, PATH, bytes, false, &[])
}

fn between(from: &BlobId, to: &BlobId) -> DiffArgs {
    DiffArgs {
        path: PATH.into(),
        from: abi::hex(from.digest()),
        to: abi::hex(to.digest()),
        lines: None,
        whole: None,
    }
}

fn diff(chain: &MockChain, args: DiffArgs) -> Value {
    asked(chain, ToolQuery::Diff(args)).unwrap().0
}

fn refused(chain: &MockChain, args: DiffArgs) -> String {
    asked(chain, ToolQuery::Diff(args)).unwrap_err().code
}

#[test]
fn a_diff_reads_both_named_snapshots_and_shows_only_the_changed_lines() {
    let chain = chain();
    let old = b"# Notes\nstable\nold\nbetween\nlast\n";
    let new = b"# Notes\nstable\nnew\nbetween\nlast\nextra\n";
    let from = written(&chain, old);
    let to = written(&chain, new);
    written(&chain, b"not either version\n");
    let answer = diff(&chain, between(&from, &to));
    assert_eq!(answer["from"], json!(abi::hex(from.digest())));
    assert_eq!(answer["to"], json!(abi::hex(to.digest())));
    assert_eq!(answer["changed"], json!(true));
    assert_eq!(answer["binary"], json!(false));
    assert_eq!(
        answer["patch"]["text"],
        json!("@@ -3 +3 @@\n-old\n+new\n@@ -5,0 +6 @@\n+extra\n")
    );
    assert_eq!(answer["before"]["size"], json!(old.len()));
    assert_eq!(answer["after"]["size"], json!(new.len()));
}

#[test]
fn a_file_that_is_not_there_yet_is_another_side_than_an_empty_one() {
    let chain = chain();
    let missing = put(&chain, "/shared/other.md", b"other\n", false, &[]);
    let present = written(&chain, b"first\n");
    let removed = changed(&chain, Change::Remove { path: PATH.into() });
    let empty = written(&chain, b"");
    let added = diff(&chain, between(&missing, &present));
    assert_eq!(added["before"], Value::Null);
    assert_eq!(added["after"]["kind"], json!("file"));
    assert_eq!(added["patch"]["text"], json!("@@ -0,0 +1 @@\n+first\n"));
    let taken_away = diff(&chain, between(&present, &removed));
    assert_eq!(taken_away["after"], Value::Null);
    assert_eq!(
        taken_away["patch"]["text"],
        json!("@@ -1 +0,0 @@\n-first\n")
    );
    let made_empty = diff(&chain, between(&removed, &empty));
    assert_eq!(made_empty["changed"], json!(true));
    assert_eq!(made_empty["before"], Value::Null);
    assert_eq!(made_empty["after"]["size"], json!(0));
    assert_eq!(made_empty["patch"]["text"], json!(""));
    assert_eq!(
        refused(&chain, between(&missing, &removed)),
        code::NOT_FOUND
    );
}

#[test]
fn a_changed_mode_or_meta_is_a_change_though_the_text_is_the_same() {
    let chain = chain();
    let from = put(&chain, PATH, b"same\n", false, &[("review", "draft")]);
    keep_every_snapshot(&chain);
    let to = put(&chain, PATH, b"same\n", true, &[("review", "ready")]);
    let same = diff(&chain, between(&from, &from));
    assert_eq!(same["changed"], json!(false));
    assert_eq!(same["patch"]["text"], json!(""));
    let meta = diff(&chain, between(&from, &to));
    assert_eq!(meta["changed"], json!(true));
    assert_eq!(meta["patch"]["text"], json!(""));
    assert_eq!(meta["before"]["executable"], json!(false));
    assert_eq!(meta["after"]["executable"], json!(true));
    assert_eq!(meta["before"]["meta"]["review"], json!("draft"));
    assert_eq!(meta["after"]["meta"]["review"], json!("ready"));
}

#[test]
fn a_missing_last_newline_is_said_and_what_is_no_text_gets_no_patch() {
    let chain = chain();
    let from = written(&chain, "é".as_bytes());
    let to = written(&chain, "🦆".as_bytes());
    let no_utf8 = written(&chain, b"\xff");
    let with_a_nul = written(&chain, b"text\0");
    assert_eq!(
        diff(&chain, between(&from, &to))["patch"]["text"],
        json!("@@ -1 +1 @@\n-é\n\\ No newline at end of file\n+🦆\n\\ No newline at end of file\n")
    );
    for binary in [between(&from, &no_utf8), between(&to, &with_a_nul)] {
        let answer = diff(&chain, binary);
        assert_eq!(answer["binary"], json!(true));
        assert_eq!(answer["changed"], json!(true));
        assert_eq!(answer["patch"], Value::Null);
    }
}

#[test]
fn a_long_patch_is_read_by_its_lines_or_whole_where_that_is_asked() {
    let chain = chain();
    let from = written(&chain, b"");
    let line = "é🦆\n";
    let text = line.repeat(WHOLE_UP_TO as usize / line.len() + 1);
    let to = written(&chain, text.as_bytes());
    let summary = diff(&chain, between(&from, &to));
    assert_eq!(summary["patch"]["text"], Value::Null);
    assert!(summary["patch"]["left_out"].is_string());
    let whole = DiffArgs {
        whole: Some(true),
        ..between(&from, &to)
    };
    let full = diff(&chain, whole.clone());
    let patch = full["patch"]["text"].as_str().unwrap();
    assert_eq!(summary["patch"]["size"], json!(patch.len()));
    assert_eq!(
        summary["patch"]["total_lines"],
        json!(text.lines().count() + 1)
    );
    assert_eq!(full["patch"]["eof"], json!(true));
    assert!(patch.ends_with("+é🦆\n"));
    let some_lines = DiffArgs {
        lines: Some((2, 3)),
        ..between(&from, &to)
    };
    let range = diff(&chain, some_lines);
    assert_eq!(range["patch"]["text"], json!("+é🦆\n+é🦆\n"));
    assert_eq!(range["patch"]["lines"], json!([2, 3]));
    assert_eq!(range["patch"]["eof"], json!(false));
    let both = DiffArgs {
        lines: Some((2, 3)),
        ..whole
    };
    assert_eq!(refused(&chain, both), code::INVALID_INPUT);
}

#[test]
fn a_folder_a_word_that_is_no_snapshot_and_an_unknown_snapshot_are_refused() {
    let chain = chain();
    let from = written(&chain, b"old\n");
    changed(&chain, Change::Remove { path: PATH.into() });
    let folder = changed(&chain, Change::Mkdir { path: PATH.into() });
    assert_eq!(
        refused(&chain, between(&from, &folder)),
        code::INVALID_INPUT
    );
    let no_snapshot = DiffArgs {
        from: "not a snapshot".into(),
        ..between(&from, &folder)
    };
    assert_eq!(refused(&chain, no_snapshot), code::INVALID_INPUT);
    let unknown = DiffArgs {
        to: "00".repeat(32),
        ..between(&from, &folder)
    };
    assert_eq!(refused(&chain, unknown), code::NOT_FOUND);
}

#[test]
fn a_side_no_longer_kept_is_refused_and_never_read_from_the_newest() {
    let chain = chain();
    let old = b"older version\n";
    let from = written(&chain, old);
    let to = written(&chain, b"current version\n");
    let chunk = chain.put_blob(CHUNK, old.to_vec()).unwrap();
    chain.drop_blob(&chunk);
    assert_eq!(refused(&chain, between(&from, &to)), code::CORRUPT);
}

#[test]
fn a_side_past_the_patch_bound_is_too_large_and_is_not_read() {
    let chain = chain();
    let large = "line\n".repeat(PATCH_SIDE_BYTES as usize / 5 + 1);
    let size = large.len();
    let from = written(&chain, b"small\n");
    let to = written(&chain, large.as_bytes());
    let chunk = chain.put_blob(CHUNK, large.into_bytes()).unwrap();
    chain.drop_blob(&chunk);
    let answer = diff(&chain, between(&from, &to));
    assert_eq!(answer["oversize"], json!("too large"));
    assert_eq!(answer["changed"], json!(true));
    assert_eq!(answer["after"]["size"], json!(size));
    assert_eq!(answer["patch"], Value::Null);
}

#[test]
fn a_rewrite_past_the_patch_cost_is_too_different_and_what_one_side_adds_is_not() {
    let chain = chain();
    let rows = |mark: &str| -> String {
        (0..PATCH_COST)
            .map(|row| format!("{mark}{row}\n"))
            .collect()
    };
    let empty = written(&chain, b"");
    let small = written(&chain, b"a\nb\nc\nd\ne\n");
    let from = written(&chain, rows("a").as_bytes());
    let to = written(&chain, rows("z").as_bytes());
    let rewrite = diff(&chain, between(&from, &to));
    assert_eq!(rewrite["oversize"], json!("too different"));
    assert_eq!(rewrite["changed"], json!(true));
    assert_eq!(rewrite["patch"], Value::Null);
    let added = diff(&chain, between(&empty, &small));
    assert_eq!(added["oversize"], Value::Null);
    let patch = added["patch"]["text"].as_str().unwrap();
    assert!(patch.ends_with("+d\n+e\n"), "{patch}");
}

#[test]
fn a_link_is_compared_by_the_path_it_opens_as_and_not_followed() {
    let chain = chain();
    let to_path = |target: &str| Change::Symlink {
        path: PATH.into(),
        target: target.into(),
    };
    let from = changed(&chain, to_path("/shared/old"));
    let to = changed(&chain, to_path("/shared/new"));
    let answer = diff(&chain, between(&from, &to));
    assert_eq!(answer["before"]["kind"], json!("symlink"));
    assert_eq!(answer["before"]["target"], json!("/shared/old"));
    assert_eq!(answer["after"]["target"], json!("/shared/new"));
    assert_eq!(
        answer["patch"]["text"],
        json!(
            "@@ -1 +1 @@\n-/shared/old\n\\ No newline at end of file\n+/shared/new\n\\ No newline at end of file\n"
        )
    );
}
