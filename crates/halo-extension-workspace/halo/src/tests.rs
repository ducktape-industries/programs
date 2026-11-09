//! The workspace extension's placed code without a halo: which rows a head or a load hands it, and
//! each tool's reading and printing.
use abi::role::halo::{Ended, Found};
use abi::role::scheduler::EntryId;
use contract::{Delivery, Row};
use regex::RegexBuilder;
use serde_json::json;

use crate::answer::{self, Refused, Whole};
use crate::files;
use crate::runs;
use crate::search::{self, Around, Mode};
use crate::{due, left};

fn made(id: u64, assigned: u64) -> Row {
    Row {
        id,
        requester: "harness".into(),
        ask: Vec::new(),
        node: vec![7; 32],
        delivery: Delivery::Whole,
        assigned,
        expiry: EntryId::default(),
    }
}

fn ids(rows: Vec<Row>) -> Vec<u64> {
    rows.into_iter().map(|row| row.id).collect()
}

#[test]
fn a_head_hands_the_rows_made_after_its_since_up_to_its_height_and_a_load_those_before() {
    let rows = || vec![made(1, 3), made(2, 4), made(3, 6), made(4, 7)];
    assert_eq!(ids(due(rows(), 3, 6)), [2, 3]);
    assert_eq!(ids(due(rows(), 6, 6)), Vec::<u64>::new());
    assert_eq!(ids(left(rows(), 4)), [1, 2]);
}

#[test]
fn a_whole_answer_streamed_says_ended_or_refused_as_event_stream_lines() {
    let refused = Whole::refused(&Refused::new(404, "gone"));
    assert_eq!(refused.status, 404);
    assert_eq!(refused.body, br#"{"error":"gone"}"#);
    assert_eq!(
        answer::said(&refused),
        ("refused", json!({ "status": 404, "error": "gone" }))
    );
    assert_eq!(
        answer::said(&Whole::text("hi".into())),
        ("ended", json!("hi"))
    );
    assert_eq!(
        answer::event("alive", &json!({ "id": 3 })),
        "event: alive\ndata: {\"id\":3}\n"
    );
}

#[test]
fn text_reads_numbered_from_its_offset_and_images_by_their_magic() {
    let said = files::numbered("a\nb\nc\n", Some(2), Some(1));
    assert_eq!(said, "     2\tb\n");
    assert_eq!(files::image(b"\x89PNG...."), Some("image/png"));
    assert_eq!(files::image(b"GIF89a.."), Some("image/gif"));
    assert_eq!(files::image(b"plain"), None);
    assert_eq!(
        files::pages_of("one\u{c}\u{c}three"),
        "--- page 1 ---\none\n--- page 3 ---\nthree"
    );
}

#[test]
fn an_edit_replaces_one_occurrence_or_all_and_refuses_an_ambiguous_one() {
    let text = "a b a";
    let status = |old: &str, new: &str| {
        files::edited("f", text, old, new, false)
            .unwrap_err()
            .status
    };
    assert_eq!(
        files::edited("f", text, "b", "c", false),
        Ok(("a c a".to_owned(), 1))
    );
    assert_eq!(status("a", "x"), 409);
    assert_eq!(
        files::edited("f", text, "a", "x", true),
        Ok(("x b x".to_owned(), 2))
    );
    assert_eq!(status("z", "x"), 409);
    assert_eq!(status("", "x"), 400);
    assert_eq!(status("a", "a"), 400);
}

#[test]
fn grep_reads_its_mode_and_prints_matches_with_their_context_as_ripgrep_does() {
    assert_eq!(search::mode_of(None), Ok(Mode::Files));
    assert_eq!(search::mode_of(Some("count")), Ok(Mode::Count));
    assert_eq!(search::mode_of(Some("x")).unwrap_err().status, 400);
    let regex = RegexBuilder::new("hit").multi_line(true).build().unwrap();
    let lines = search::matched_lines("a\nhit\nb\nc\nd\nhit\n", &regex, false);
    let mut out = String::new();
    let mut grouped = false;
    let around = Around {
        before: 1,
        after: 0,
    };
    search::printed("/w/f", &lines, around, &mut out, &mut grouped);
    assert_eq!(out, "/w/f-1-a\n/w/f:2:hit\n--\n/w/f-5-d\n/w/f:6:hit\n");
    let spanning = RegexBuilder::new("a.b")
        .dot_matches_new_line(true)
        .build()
        .unwrap();
    let lines = search::matched_lines("x\na\nb\ny\n", &spanning, true);
    let matched: Vec<bool> = lines.iter().map(|(_, matched)| *matched).collect();
    assert_eq!(matched, [false, true, true, false]);
}

#[test]
fn glob_lists_the_newest_first() {
    let found = |path: &str, modified_ms| Found {
        path: path.to_owned(),
        modified_ms,
    };
    let files = vec![found("/a", 1), found("/c", 2), found("/b", 2)];
    assert_eq!(search::listed(files), "/b\n/c\n/a");
    assert_eq!(search::listed(Vec::new()), "no files");
}

#[test]
fn an_ended_command_says_its_output_and_hex_for_bytes_that_are_not_text() {
    let ended = Ended {
        exit_code: None,
        signal: Some(9),
        stdout: b"out".to_vec(),
        stderr: vec![0xff],
    };
    let said = runs::said(3, &ended);
    assert_eq!(
        said,
        json!({ "id": 3, "exit_code": null, "signal": 9, "stdout": "out", "stderr_hex": "ff" })
    );
}
