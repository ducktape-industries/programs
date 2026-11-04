use abi::role::egress::http::{Head, Method};
use abi::role::egress::{Ended, Found};
use abi::role::identity::{Category, Kind, Standing};
use regex::RegexBuilder;
use serde_json::json;

use crate::answer::{Refused, event};
use crate::check::{self, Settings};
use crate::files::{self, EditArgs};
use crate::runs;
use crate::search::{self, Around, Mode};

fn agent(manager: u64, standing: Standing) -> Kind {
    Kind::Program {
        manager,
        category: Category::Agent,
        standing,
        script: None,
    }
}

fn head(headers: &[(&str, &str)]) -> Head {
    Head {
        method: Method::Post,
        target: "/v1/bash".to_owned(),
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    }
}

#[test]
fn only_a_named_active_agent_of_the_manager_is_admitted() {
    let settings = Settings {
        manager: 7,
        agents: vec![8],
    };
    let active = agent(7, Standing::Active);
    assert!(check::admits(&settings, 8, Some(&active)));
    assert!(!check::admits(&settings, 9, Some(&active)));
    let elsewhere = agent(6, Standing::Active);
    assert!(!check::admits(&settings, 8, Some(&elsewhere)));
    let suspended = agent(7, Standing::Suspended);
    assert!(!check::admits(&settings, 8, Some(&suspended)));
    assert!(!check::admits(&settings, 8, Some(&Kind::User)));
    assert!(!check::admits(&settings, 8, None));
}

#[test]
fn settings_read_from_their_json_and_their_absence_is_unavailable() {
    let kept = br#"{"dir":"/work","manager":7,"agents":[8,9]}"#.to_vec();
    let read = check::settings_of("s", Some(kept)).unwrap();
    assert_eq!(read.agents, [8, 9]);
    assert_eq!(check::settings_of("s", None).unwrap_err().status, 503);
    assert_eq!(
        check::settings_of("s", Some(Vec::new()))
            .unwrap_err()
            .status,
        503
    );
}

#[test]
fn every_is_a_whole_number_of_seconds_from_one() {
    assert_eq!(check::every(&head(&[])), Ok(None));
    assert_eq!(check::every(&head(&[("Every", "5")])), Ok(Some(5)));
    assert_eq!(
        check::every(&head(&[("every", "0")])).unwrap_err().status,
        400
    );
    assert_eq!(
        check::every(&head(&[("every", "x")])).unwrap_err().status,
        400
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

fn edit(old: &str, new: &str, all: Option<bool>) -> EditArgs {
    serde_json::from_value(json!({ "path": "f", "old": old, "new": new, "all": all })).unwrap()
}

#[test]
fn an_edit_replaces_one_occurrence_or_all_and_refuses_an_ambiguous_one() {
    let text = "a b a";
    assert_eq!(
        files::edited("f", text, &edit("b", "c", None)),
        Ok(("a c a".to_owned(), 1))
    );
    assert_eq!(
        files::edited("f", text, &edit("a", "x", None))
            .unwrap_err()
            .status,
        409
    );
    assert_eq!(
        files::edited("f", text, &edit("a", "x", Some(true))),
        Ok(("x b x".to_owned(), 2))
    );
    assert_eq!(
        files::edited("f", text, &edit("z", "x", None))
            .unwrap_err()
            .status,
        409
    );
    assert_eq!(
        files::edited("f", text, &edit("", "x", None))
            .unwrap_err()
            .status,
        400
    );
    assert_eq!(
        files::edited("f", text, &edit("a", "a", None))
            .unwrap_err()
            .status,
        400
    );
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
    assert_eq!(
        event("alive", &json!({ "id": 3 })),
        "event: alive\ndata: {\"id\":3}\n"
    );
    assert_eq!(Refused::new(404, "x").status, 404);
}
