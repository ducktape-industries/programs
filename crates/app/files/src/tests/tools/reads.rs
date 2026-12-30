//! What the files_* tools show of what stands: a page at a time, some of a file's lines, the section
//! under a heading, and a long file by its outline.
use text_reads::WHOLE_UP_TO;
use tool_answers::LISTED;

use super::*;

fn shown(chain: &MockChain, args: ReadArgs) -> Value {
    asked(chain, ToolQuery::Read(args)).unwrap().0
}

fn refused(chain: &MockChain, args: ReadArgs) -> Error {
    asked(chain, ToolQuery::Read(args)).unwrap_err()
}

fn list(cursor: Option<String>, limit: Option<u64>) -> ToolQuery {
    ToolQuery::List(ListArgs {
        path: "/shared/many".into(),
        snapshot: None,
        cursor,
        limit,
    })
}

fn find(cursor: Option<String>, limit: Option<u64>) -> ToolQuery {
    ToolQuery::Find(FindArgs {
        prefix: Some("/shared/many/".into()),
        extension: None,
        snapshot: None,
        cursor,
        limit,
    })
}

fn history(cursor: Option<String>, limit: Option<u64>) -> ToolQuery {
    ToolQuery::History(HistoryArgs {
        path: None,
        cursor,
        limit,
    })
}

#[test]
fn a_listing_answers_one_page_unless_it_is_given_a_limit_and_reads_on_from_there() {
    let chain = chain();
    for n in 0..=LISTED {
        put(&chain, &format!("/shared/many/{n:02}"), b"x", false, &[]);
    }
    type Page = fn(Option<String>, Option<u64>) -> ToolQuery;
    let listings: [(&str, Page); 3] =
        [("entries", list), ("entries", find), ("snapshots", history)];
    for (key, page) in listings {
        for limit in [None, Some(3)] {
            let (first, _) = asked(&chain, page(None, limit)).unwrap();
            let on_the_first = first[key].as_array().unwrap();
            assert_eq!(on_the_first.len() as u64, limit.unwrap_or(LISTED));
            let next = first["next"].as_str().unwrap().to_owned();
            let (second, _) = asked(&chain, page(Some(next), limit)).unwrap();
            let on_the_second = second[key].as_array().unwrap();
            assert!(!on_the_second.is_empty(), "{second}");
            for item in on_the_second {
                assert!(!on_the_first.contains(item), "{item} is on both pages");
            }
            if limit.is_none() {
                assert!(second["next"].is_null(), "the last page: {second}");
            }
        }
        let of_none = asked(&chain, page(None, Some(0))).unwrap_err();
        assert_eq!(of_none.code, code::INVALID_INPUT);
    }
}

#[test]
fn files_of_a_kind_come_newest_first_and_a_path_tells_who_changed_it_last() {
    let chain = chain();
    let run = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::state::EXTENSION_WALK.put(&run, &crate::state::ExtensionWalk::Done);
    put(&chain, "/shared/spring/a.csv", b"1", false, &[]);
    chain.at(3, 1_798_000_000_000);
    let june = put(&chain, "/shared/summer/june.csv", b"2", false, &[]);
    chain.at(4, 1_798_000_060_000);
    put(&chain, "/shared/summer/plan.md", b"x", false, &[]);
    let find = |extension: Option<&str>, prefix: Option<&str>| {
        ToolQuery::Find(FindArgs {
            prefix: prefix.map(Into::into),
            extension: extension.map(Into::into),
            snapshot: None,
            cursor: None,
            limit: None,
        })
    };
    let found = |tool: ToolQuery| {
        let (answer, _) = asked(&chain, tool).unwrap();
        let entries = answer["entries"].as_array().unwrap().iter();
        entries
            .map(|entry| entry["path"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        found(find(Some(".csv"), None)),
        ["/shared/summer/june.csv", "/shared/spring/a.csv"]
    );
    assert_eq!(
        found(find(Some("csv"), Some("/shared/spring/"))),
        ["/shared/spring/a.csv"]
    );
    let neither = asked(&chain, find(None, None)).unwrap_err();
    assert_eq!(neither.code, code::INVALID_INPUT);

    let last_change = |path: &str| {
        let asks = HistoryArgs {
            path: Some(path.into()),
            cursor: None,
            limit: None,
        };
        asked(&chain, ToolQuery::History(asks)).unwrap().0["last_change"].clone()
    };
    let last = last_change("/shared/summer/june.csv");
    assert_eq!(last["snapshot"], abi::hex(june.digest()));
    assert_eq!(last["time"], "2026-12-23T04:26:40Z");
    assert_eq!(last_change("/shared/nowhere"), Value::Null);
}

#[test]
fn lines_are_read_whole_where_a_chunk_cuts_a_character() {
    let chain = chain();
    let long = "x".repeat(CHUNK_SIZE as usize - 4);
    let text = format!("{long}\né🦆\nend\n");
    let at = put(&chain, "/shared/wide.md", text.as_bytes(), false, &[]);
    let mut by_lines = read("/shared/wide.md");
    by_lines.lines = Some((2, 9));
    assert_eq!(
        shown(&chain, by_lines),
        json!({
            "snapshot": abi::hex(at.digest()),
            "size": text.len(),
            "lines": [2, 3],
            "total_lines": 3,
            "eof": true,
            "text": "é🦆\nend\n",
        })
    );
    let mut through_a_character = read("/shared/wide.md");
    through_a_character.offset = Some(CHUNK_SIZE - 1);
    through_a_character.length = Some(2);
    let bytes = shown(&chain, through_a_character);
    assert_eq!(
        (&bytes["binary_bytes"], &bytes["text"]),
        (&json!(2), &Value::Null)
    );
}

#[test]
fn a_long_line_is_clipped_with_the_offset_its_rest_is_read_from() {
    let chain = chain();
    let selected = format!("{}\n", "é\"\\\t".repeat(1800));
    let text = format!("outside before\n{selected}outside after\n");
    put(&chain, "/shared/slices.md", text.as_bytes(), false, &[]);
    let mut second = read("/shared/slices.md");
    second.lines = Some((2, 2));
    let reply = shown(&chain, second);
    assert!(reply.to_string().len() < 4096);
    let begins = reply["text"].as_str().unwrap();
    assert!(!begins.is_empty() && selected.starts_with(begins));
    assert_eq!(reply["lines"], json!([2, 2]));
    assert_eq!(reply["eof"], json!(false));
    assert_eq!(reply["slice_bytes"], json!(selected.len()));
    let offset = "outside before\n".len() + begins.len();
    assert_eq!(reply["next_offset"], json!(offset));
    let mut goes_on = read("/shared/slices.md");
    goes_on.offset = Some(offset as u64);
    goes_on.length = Some(64);
    let rest = shown(&chain, goes_on);
    assert!(text[offset..].starts_with(rest["text"].as_str().unwrap()));
}

#[test]
fn a_heading_answers_its_section_and_a_file_is_cut_one_way_at_a_time() {
    let chain = chain();
    let design = "# Design\n## Step 1\none\n```md\n## Step 2\n```\n## Step 2\ntwo\n### Detail\nthree\n## Step 3\nfour\n";
    let path = "/shared/design.md";
    put(&chain, path, design.as_bytes(), false, &[]);
    let under = |heading: &str| ReadArgs {
        heading: Some(heading.into()),
        ..read(path)
    };
    let said = shown(&chain, under("## Step 2"));
    assert_eq!(
        said["text"],
        json!("## Step 2\ntwo\n### Detail\nthree\n"),
        "the section runs past a deeper heading, and a fenced copy heads nothing"
    );
    assert_eq!(said["lines"], json!([7, 10]));
    assert_eq!(said["total_lines"], json!(12));
    assert_eq!(said["eof"], json!(false));
    assert_eq!(refused(&chain, under("## Step 9")).code, code::NOT_FOUND);

    let lines = |lines| ReadArgs {
        lines: Some(lines),
        ..read(path)
    };
    let both = ReadArgs {
        lines: Some((2, 3)),
        ..under("## Step 2")
    };
    let bytes_too = ReadArgs {
        offset: Some(0),
        ..lines((2, 3))
    };
    let whole_too = ReadArgs {
        whole: Some(true),
        ..lines((2, 3))
    };
    for (args, says) in [
        (both, "lines or a heading, not both"),
        (bytes_too, "or a byte range, not both"),
        (whole_too, "whole reads the file whole"),
        (lines((3, 2)), "with to at least from"),
    ] {
        let why = refused(&chain, args).message;
        assert!(why.contains(says), "{why}");
    }
}

#[test]
fn a_long_file_answers_its_outline_unless_it_is_asked_for_whole() {
    let chain = chain();
    let bound = WHOLE_UP_TO as usize;
    let filler = "word ".repeat(bound / 5 + 1);
    let text =
        format!("# Plan\n{filler}\n## Step 1\none\n```sh\n# not a heading\n```\n## Step 2\ntwo\n");
    let long = "/shared/long.md";
    put(&chain, long, text.as_bytes(), false, &[]);
    let script = format!(
        "#!/bin/sh\n# usage: run it\n{}",
        "echo hi\n".repeat(bound / 8 + 1)
    );
    put(&chain, "/shared/long.sh", script.as_bytes(), false, &[]);
    let edge = "z".repeat(bound);
    let head = put(&chain, "/shared/edge.md", edge.as_bytes(), false, &[]);

    let outlined = shown(&chain, read(long));
    let headings = json!([
        { "heading": "# Plan", "line": 1 },
        { "heading": "## Step 1", "line": 3 },
        { "heading": "## Step 2", "line": 8 },
    ]);
    assert_eq!(
        outlined["headings"], headings,
        "a fenced line is no heading"
    );
    assert_eq!(outlined["total_lines"], json!(9));
    assert_eq!(outlined["size"], json!(text.len()));
    assert_eq!(outlined["snapshot"], json!(abi::hex(head.digest())));
    assert_eq!(outlined["text"], Value::Null);
    let whole = ReadArgs {
        whole: Some(true),
        ..read(long)
    };
    assert_eq!(shown(&chain, whole)["text"], json!(text));
    assert_eq!(
        shown(&chain, read("/shared/edge.md"))["text"],
        json!(edge),
        "a file at the bound reads whole"
    );
    let plain = shown(&chain, read("/shared/long.sh"));
    assert_eq!(
        (&plain["headings"], &plain["text"]),
        (&Value::Null, &Value::Null),
        "a long file that is no markdown answers no headings, its comments included"
    );
    assert_eq!(
        plain["total_lines"],
        json!(script.split_inclusive('\n').count())
    );
}
