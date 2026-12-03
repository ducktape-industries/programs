//! J-049's forge tools with forge seated: a branch started from another and the commit id read
//! back, span edits that change only their spans, a change opened, commented on and closed by its
//! number, files read by path and lines, found and searched.
use forge::Revision;

use super::forge_commit::{forged, log};
use super::*;

const TIME_MS: u64 = 1_760_000_000_000;

pub(super) fn turn(chain: &MockChain, height: u64, calls: &[(&str, &str, Value)]) {
    chain.at(height, TIME_MS + height * 1000);
    let uses: Vec<Value> = calls
        .iter()
        .map(|(id, tool, input)| tool_use(id, tool, input.clone()))
        .collect();
    model_says(chain, Value::Array(uses), "tool_use");
    chain.at(height + 1, TIME_MS + (height + 1) * 1000);
    for (id, _, _) in calls {
        let_call_run(chain, id);
    }
}

pub(super) fn world() -> World {
    let seated = forged(10_000);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: forge::PROGRAM.into(),
    };
    seated
        .chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    seated
}

pub(super) fn answered(chain: &MockChain, thread: u64, call: &str) -> Value {
    let (text, failed) = result_of(chain, thread, call);
    assert!(!failed, "{call}: {text}");
    serde_json::from_str(&text).unwrap()
}

pub(super) fn refusal(chain: &MockChain, thread: u64, call: &str) -> String {
    let (text, failed) = result_of(chain, thread, call);
    assert!(failed, "{call} should fail: {text}");
    text
}

pub(super) fn head(chain: &MockChain, repo: &str, branch: &str) -> String {
    let asked = forge::Query::Log {
        repo: repo.into(),
        from: Revision::Ref(format!("refs/heads/{branch}").into_bytes()),
        exclude: None,
        page: PageRequest::first(1),
    };
    let forge::Reply::Log { tip, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!("a log answers Log")
    };
    tip
}

pub(super) fn file_at(chain: &MockChain, repo: &str, at: &str, path: &str) -> (String, String) {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let asked = forge::Query::Tree {
        repo: repo.into(),
        at: at.into(),
        path: dir.as_bytes().to_vec(),
        page: PageRequest::first(64),
    };
    let forge::Reply::Tree { page, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!("a tree answers Tree")
    };
    let entry = page
        .items
        .into_iter()
        .find(|entry| entry.name == name.as_bytes())
        .unwrap();
    let asked = forge::Query::Blob {
        repo: repo.into(),
        oid: entry.oid.clone(),
        range: None,
    };
    let forge::Reply::Blob { blob, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!("a blob answers Blob")
    };
    (String::from_utf8(blob.bytes).unwrap(), entry.oid)
}

const LIB: &str = "pub mod a;\npub mod b;\n\nfn one() {}\nfn two() {}\n";

pub(super) fn seeded(world: &World, thread: u64) -> String {
    let chain = &world.chain;
    let start = json!({
        "repo": "notes",
        "files": [
            { "path": "src/lib.rs", "content": LIB },
            { "path": "README.md", "content": "# Notes\nfirst line\n" },
        ],
        "message": "start",
    });
    turn(chain, 3, &[("s1", "forge_commit", start)]);
    answered(chain, thread, "s1");
    let dev = json!({
        "repo": "notes",
        "branch": "dev",
        "files": [{ "path": "src/a.rs", "content": "pub fn a() {}\n" }],
        "message": "dev's own",
    });
    turn(chain, 5, &[("s2", "forge_commit", dev)]);
    answered(chain, thread, "s2")["commit"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_branch_starts_from_the_rev_it_names_and_the_answer_names_its_commit() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "branch from dev", Some(WINDOW));
    let dev = seeded(&world, thread);
    assert_eq!(dev, head(chain, "notes", "dev"));

    let work = json!({
        "repo": "notes",
        "branch": "j-1/work",
        "from": "dev",
        "files": [{ "path": "src/b.rs", "content": "pub fn b() {}\n" }],
        "message": "work",
    });
    turn(chain, 7, &[("c1", "forge_commit", work)]);
    let said = answered(chain, thread, "c1");
    let commit = said["commit"].as_str().unwrap();
    assert_eq!(said["pushed"], json!("refs/heads/j-1/work"));
    assert_eq!(said["parent"], json!(dev));
    assert_eq!(commit, head(chain, "notes", "j-1/work"));
    assert_eq!(
        file_at(chain, "notes", commit, "src/a.rs").0,
        "pub fn a() {}\n"
    );

    let again = json!({
        "repo": "notes",
        "branch": "j-1/work",
        "from": "main",
        "files": [{ "path": "x.md", "content": "x\n" }],
        "message": "again",
    });
    turn(chain, 9, &[("c2", "forge_commit", again)]);
    let text = refusal(chain, thread, "c2");
    assert!(
        text.starts_with(code::INVALID_INPUT) && text.contains(commit),
        "{text}"
    );
    assert_eq!(commit, head(chain, "notes", "j-1/work"));
}

#[test]
fn a_span_edit_changes_its_spans_and_leaves_every_other_byte_as_it_was() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "edit by span", Some(WINDOW));
    seeded(&world, thread);
    let main = head(chain, "notes", "main");
    let (_, readme_before) = file_at(chain, "notes", &main, "README.md");

    let edit = json!({
        "repo": "notes",
        "files": [
            { "path": "src/lib.rs", "edits": [
                { "after": "pub mod b;\n", "insert": "pub mod c;\n" },
                { "replace": "fn two() {}", "with": "fn two() -> u8 {\n    2\n}" },
            ] },
            { "path": "src/c.rs", "content": "pub fn c() {}\n" },
        ],
        "message": "c, and two says 2",
    });
    turn(chain, 7, &[("e1", "forge_commit", edit)]);
    let commit = answered(chain, thread, "e1")["commit"]
        .as_str()
        .unwrap()
        .to_owned();
    let (lib, _) = file_at(chain, "notes", &commit, "src/lib.rs");
    assert_eq!(
        lib,
        "pub mod a;\npub mod b;\npub mod c;\n\nfn one() {}\nfn two() -> u8 {\n    2\n}\n"
    );
    assert_eq!(
        file_at(chain, "notes", &commit, "src/c.rs").0,
        "pub fn c() {}\n"
    );
    assert_eq!(
        file_at(chain, "notes", &commit, "README.md").1,
        readme_before
    );

    let twice = json!({
        "repo": "notes",
        "files": [{ "path": "src/lib.rs", "edits": [{ "replace": "fn ", "with": "pub fn " }] }],
        "message": "every fn",
    });
    let missing = json!({
        "repo": "notes",
        "files": [{ "path": "src/none.rs", "edits": [{ "append": "x" }] }],
        "message": "nothing there",
    });
    turn(
        chain,
        9,
        &[
            ("e2", "forge_commit", twice),
            ("e3", "forge_commit", missing),
        ],
    );
    let text = refusal(chain, thread, "e2");
    assert!(
        text.starts_with(code::INVALID_INPUT) && text.contains("2 times, at lines 5, 6"),
        "{text}"
    );
    let text = refusal(chain, thread, "e3");
    assert!(text.starts_with(code::NOT_FOUND), "{text}");
    assert_eq!(head(chain, "notes", "main"), commit);
    assert_eq!(log(chain, "notes").len(), 2);
}

#[test]
fn a_change_is_opened_commented_on_and_closed_by_its_number() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "open a change", Some(WINDOW));
    let dev = seeded(&world, thread);
    let open = json!({
        "repo": "notes",
        "from": "dev",
        "into": "main",
        "title": "dev's own",
        "body": "Why: a.",
    });
    turn(chain, 7, &[("o1", "forge_change_open", open)]);
    let said = answered(chain, thread, "o1");
    assert_eq!(said, json!({ "ok": true, "number": 1 }));

    let comment = json!({ "repo": "notes", "number": 1, "body": "Replaced by #2." });
    turn(chain, 9, &[("o2", "forge_change_comment", comment)]);
    super::schedule::quiet(chain, thread, "o2");
    world.mention("m2", "now close it");
    turn(
        chain,
        11,
        &[(
            "o3",
            "forge_change_close",
            json!({ "repo": "notes", "number": 1 }),
        )],
    );
    super::schedule::quiet(chain, thread, "o3");

    let asked = forge::Query::Change {
        repo: "notes".into(),
        n: 1,
        page: PageRequest::first(8),
    };
    let forge::Reply::Change {
        change, reviews, ..
    } = chain.query(forge::PROGRAM, &asked).unwrap()
    else {
        panic!("a change answers Change")
    };
    assert_eq!(change.from, Revision::Ref(b"refs/heads/dev".to_vec()));
    assert_eq!(change.into, b"refs/heads/main");
    assert_eq!(change.author, Principal::Account(world.agent));
    assert_eq!(change.state, forge::ChangeState::Closed);
    let [review] = reviews.items.try_into().unwrap();
    assert_eq!(review.draft.verdict, forge::Verdict::Comment);
    assert_eq!(review.draft.commit_oid, dev);
    assert_eq!(review.draft.body, "Replaced by #2.");
}

fn narrow(blob_bytes: u64) -> World {
    let mut seated = super::world();
    seated.chain.seat::<forge::Forge>(forge::PROGRAM);
    let bounds = forge::Bounds {
        blob_bytes,
        max_object_size: 4 << 20,
        ..super::forge_commit::bounds(10_000)
    };
    seated.chain.init(forge::PROGRAM, &bounds).unwrap();
    super::forge_commit::tool_files(&mut seated);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: forge::PROGRAM.into(),
    };
    seated
        .chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    seated
}

#[test]
fn a_file_over_what_forge_serves_at_once_is_read_and_searched_a_range_at_a_time() {
    let world = narrow(64);
    let chain = &world.chain;
    let thread = world.opened("m1", "big files", Some(WINDOW));
    let rows: String = (1..=60).map(|n| format!("row {n}\n")).collect();
    let mixed = format!(
        "find me\n{}\n{}find me\nend\n",
        "x".repeat(55),
        "\0".repeat(64)
    );
    let files = json!({
        "repo": "big",
        "files": [
            { "path": "rows.txt", "content": rows },
            { "path": "mixed.txt", "content": mixed },
        ],
        "message": "big files",
    });
    turn(chain, 3, &[("b1", "forge_commit", files)]);
    answered(chain, thread, "b1");
    let span = json!({ "repo": "big", "path": "rows.txt", "offset": 54, "length": 14 });
    let lines = json!({ "repo": "big", "path": "rows.txt", "lines": [11, 12] });
    let whole = json!({ "repo": "big", "path": "rows.txt" });
    let binary = json!({ "repo": "big", "path": "mixed.txt", "offset": 64, "length": 64 });
    let straddled = json!({ "repo": "big", "pattern": "row 11", "mode": "lines" });
    let found = json!({ "repo": "big", "pattern": "find me", "mode": "lines" });
    turn(
        chain,
        5,
        &[
            ("r1", "forge_read", span),
            ("r2", "forge_read", lines),
            ("r3", "forge_read", whole),
            ("r4", "forge_read", binary),
            ("g1", "forge_grep", straddled),
            ("g2", "forge_grep", found),
        ],
    );
    let text = &answered(chain, thread, "r1")["text"];
    assert_eq!(text, &json!("row 10\nrow 11\n"));
    let text = &answered(chain, thread, "r2")["text"];
    assert_eq!(text, &json!("row 11\nrow 12\n"));
    assert_eq!(answered(chain, thread, "r3")["content"], json!("oversize"));
    let content = &answered(chain, thread, "r4")["content"];
    assert_eq!(content, &json!("binary in this range"));
    let said = answered(chain, thread, "g1");
    let row = json!({ "path": "rows.txt", "line": 11, "text": "row 11" });
    assert_eq!(said["hits"], json!([row]));
    assert_eq!(
        said["skipped"],
        json!(1),
        "a binary range is counted, not listed"
    );
    let first = json!({ "path": "mixed.txt", "line": 1, "text": "find me" });
    let after = json!({ "path": "mixed.txt", "line": null, "offset": 128, "text": "find me" });
    assert_eq!(answered(chain, thread, "g2")["hits"], json!([first, after]));
}

#[test]
fn a_file_is_read_by_path_and_lines_found_by_prefix_and_searched() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "read by path", Some(WINDOW));
    seeded(&world, thread);
    let read = json!({ "repo": "notes", "rev": "dev", "path": "src/lib.rs", "lines": [2, 4] });
    let whole = json!({ "repo": "notes", "path": "README.md" });
    let find = json!({ "repo": "notes", "rev": "dev", "prefix": "src/" });
    let grep = json!({ "repo": "notes", "rev": "dev", "pattern": "fn ", "mode": "lines" });
    turn(
        chain,
        7,
        &[
            ("r1", "forge_read", read),
            ("r2", "forge_read", whole),
            ("r3", "forge_find", find),
            ("r4", "forge_grep", grep),
        ],
    );
    let said = answered(chain, thread, "r1");
    assert_eq!(said["text"], json!("pub mod b;\n\nfn one() {}\n"));
    assert_eq!(
        (said["lines"].clone(), said["total_lines"].clone()),
        (json!([2, 4]), json!(5))
    );
    assert_eq!(
        answered(chain, thread, "r2")["text"],
        json!("# Notes\nfirst line\n")
    );
    let paths: Vec<Value> = answered(chain, thread, "r3")["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].clone())
        .collect();
    assert_eq!(paths, [json!("src/a.rs"), json!("src/lib.rs")]);
    let hits: Vec<(Value, Value)> = answered(chain, thread, "r4")["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| (hit["path"].clone(), hit["line"].clone()))
        .collect();
    assert_eq!(
        hits,
        [
            (json!("src/a.rs"), json!(1)),
            (json!("src/lib.rs"), json!(4)),
            (json!("src/lib.rs"), json!(5))
        ]
    );
}

#[test]
fn forge_find_answers_a_page_of_twenty_and_a_cursor_to_the_rest_at_the_same_commit() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "find pages", Some(WINDOW));
    let files: Vec<Value> = (0..21)
        .map(|n| json!({ "path": format!("rows/{n:02}.txt"), "content": "row\n" }))
        .collect();
    let rows = json!({ "repo": "paged", "files": files, "message": "rows" });
    turn(chain, 3, &[("c1", "forge_commit", rows)]);
    answered(chain, thread, "c1");
    let paths = |said: &Value| -> Vec<String> {
        said["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["path"].as_str().unwrap().to_owned())
            .collect()
    };
    let names: Vec<String> = (0..21).map(|n| format!("rows/{n:02}.txt")).collect();
    let first_ask = json!({ "repo": "paged", "prefix": "rows/" });
    turn(chain, 5, &[("f1", "forge_find", first_ask)]);
    let first = answered(chain, thread, "f1");
    assert_eq!(paths(&first), names[..20]);
    assert!(first["next"].is_string(), "{first}");
    let more = json!({ "path": "rows/more.txt", "content": "later\n" });
    let later = json!({ "repo": "paged", "files": [more], "message": "later" });
    turn(chain, 7, &[("c2", "forge_commit", later)]);
    answered(chain, thread, "c2");
    let rest_ask = json!({ "repo": "paged", "prefix": "rows/", "cursor": first["next"] });
    let small = json!({ "repo": "paged", "prefix": "rows/", "limit": 2 });
    turn(
        chain,
        9,
        &[("f2", "forge_find", rest_ask), ("f3", "forge_find", small)],
    );
    let rest = answered(chain, thread, "f2");
    assert_eq!(paths(&rest), names[20..]);
    assert_eq!(rest["next"], Value::Null);
    assert_eq!(rest["commit"], first["commit"]);
    let small = answered(chain, thread, "f3");
    assert_eq!(paths(&small), names[..2]);
    assert!(small["next"].is_string(), "{small}");
}

#[test]
fn a_pattern_holding_a_newline_finds_a_call_split_across_lines_and_ranges() {
    let world = narrow(64);
    let chain = &world.chain;
    let thread = world.opened("m1", "split calls", Some(WINDOW));
    let rows: String = (1..=60).map(|n| format!("row {n}\n")).collect();
    let call = "fn main() {\n    run(\n        first,\n        second,\n    );\n}\n";
    let files = json!({
        "repo": "split",
        "files": [
            { "path": "call.rs", "content": call },
            { "path": "crlf.rs", "content": call.replace('\n', "\r\n") },
            { "path": "rows.txt", "content": rows },
        ],
        "message": "split calls",
    });
    turn(chain, 3, &[("c1", "forge_commit", files)]);
    answered(chain, thread, "c1");
    let split_call = json!({ "repo": "split", "pattern": "run(\n        first,", "mode": "lines" });
    let split_rows = json!({ "repo": "split", "pattern": "row 10\nrow 11", "mode": "lines" });
    turn(
        chain,
        5,
        &[
            ("g1", "forge_grep", split_call),
            ("g2", "forge_grep", split_rows),
        ],
    );
    let text = "    run(\n        first,";
    let call = json!({ "path": "call.rs", "line": 2, "text": text });
    let crlf = json!({ "path": "crlf.rs", "line": 2, "text": text });
    assert_eq!(answered(chain, thread, "g1")["hits"], json!([call, crlf]));
    let row = json!({ "path": "rows.txt", "line": 10, "text": "row 10\nrow 11" });
    assert_eq!(answered(chain, thread, "g2")["hits"], json!([row]));
}

#[test]
fn a_rare_pattern_over_more_bytes_than_a_page_reads_answers_partial_pages_that_resume_inside_a_file_at_one_commit()
 {
    let world = narrow(256 << 10);
    let chain = &world.chain;
    let thread = world.opened("m1", "wide grep", Some(WINDOW));
    let hay = "hay hay hay hay\n";
    let lines_a_page = ::files::CHUNK_SIZE as usize / hay.len();
    let mut big = hay.repeat(lines_a_page - 2);
    big.push_str(&format!("{:>31}\n", "alpha"));
    big.push_str("beta\n");
    big.push_str(&hay.repeat(1000));
    big.push_str("a needle past the first page\n");
    big.push_str(&hay.repeat(lines_a_page));
    big.push_str("needle\n");
    let small = "one needle\n".to_owned();
    let mut last = hay.repeat(lines_a_page + 7);
    last.push_str("the needle at the end");
    let written = [("big/a", &big), ("big/b", &small), ("big/c", &last)];
    let content: Vec<Value> = written
        .iter()
        .map(|(path, text)| json!({ "path": path, "content": text }))
        .collect();
    let start = json!({ "repo": "wide", "files": content, "message": "big files" });
    turn(chain, 3, &[("c1", "forge_commit", start)]);
    answered(chain, thread, "c1");
    let mut height = 5;
    for pattern in ["needle", "alpha\nbeta"] {
        let span = pattern.split('\n').count();
        let mut expected = Vec::new();
        for (path, text) in written {
            let lines: Vec<&str> = text.split('\n').collect();
            for (index, window) in lines.windows(span).enumerate() {
                let joined = window.join("\n");
                if joined.contains(pattern) {
                    expected.push((json!(path), json!(index + 1), json!(joined)));
                }
            }
        }
        let (mut found, mut pages, mut commits) = (Vec::new(), Vec::new(), Vec::new());
        let mut cursor = Value::Null;
        loop {
            let call = format!("g{height}");
            let asked =
                json!({ "repo": "wide", "pattern": pattern, "mode": "lines", "cursor": cursor });
            turn(chain, height, &[(call.as_str(), "forge_grep", asked)]);
            let said = answered(chain, thread, &call);
            height += 2;
            let moves = pages.is_empty() && pattern == "needle";
            if moves {
                let file = json!({ "path": "big/b", "content": "a needle pushed between pages\n" });
                let moved = json!({ "repo": "wide", "files": [file], "message": "moved" });
                let commit = format!("c{height}");
                turn(chain, height, &[(commit.as_str(), "forge_commit", moved)]);
                answered(chain, thread, &commit);
                height += 2;
            }
            let hits = said["hits"].as_array().unwrap();
            pages.push(hits.len());
            commits.push(said["commit"].clone());
            found.extend(hits.iter().map(|hit| {
                (
                    hit["path"].clone(),
                    hit["line"].clone(),
                    hit["text"].clone(),
                )
            }));
            cursor = said["next"].clone();
            if cursor.is_null() {
                break;
            }
        }
        assert!(
            pages.len() > 2 && pages[0] < expected.len(),
            "{pattern:?}: pages of {pages:?} hits"
        );
        let pinned = commits.iter().all(|commit| *commit == commits[0]);
        assert!(pinned, "{pattern:?}: pages read commits {commits:?}");
        assert_eq!(found, expected, "{pattern:?}");
    }
}

#[test]
fn a_grep_under_a_prefix_no_path_starts_with_is_refused_naming_the_rev() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "no such path", Some(WINDOW));
    seeded(&world, thread);
    let no_dir = json!({ "repo": "notes", "rev": "dev", "pattern": "fn", "prefix": "nowhere/" });
    let no_name = json!({ "repo": "notes", "rev": "dev", "pattern": "fn", "prefix": "src/zz" });
    let no_hit = json!({ "repo": "notes", "rev": "dev", "pattern": "not here", "prefix": "src/", "mode": "lines" });
    turn(
        chain,
        7,
        &[
            ("g1", "forge_grep", no_dir),
            ("g2", "forge_grep", no_name),
            ("g3", "forge_grep", no_hit),
        ],
    );
    for (call, prefix) in [("g1", "nowhere/"), ("g2", "src/zz")] {
        let text = refusal(chain, thread, call);
        let said = format!("no such path at dev: {prefix}");
        assert!(text.contains(&said), "{call}: {text}");
    }
    let said = answered(chain, thread, "g3");
    assert_eq!(
        (said["hits"].clone(), said["next"].clone()),
        (json!([]), Value::Null)
    );
}

#[test]
fn a_forge_grep_reads_only_what_its_glob_names_and_skips_what_exclude_names_without_counting_it() {
    let world = narrow(256 << 10);
    let chain = &world.chain;
    let thread = world.opened("m1", "filtered grep", Some(WINDOW));
    let hay = "hay hay hay hay\n";
    let fixture = hay.repeat(::files::CHUNK_SIZE as usize / hay.len() + 1);
    let written = [
        ("crates/a-story/examples/story.txt", fixture.as_str()),
        ("crates/app/data.json", "{\"needle\": 1}\n"),
        ("crates/app/src/lib.rs", "fn needle() {}\n"),
        (
            "crates/app/src/story/mod.rs",
            "const NEEDLE: &str = \"needle\";\n",
        ),
    ];
    let content: Vec<Value> = written
        .iter()
        .map(|(path, text)| json!({ "path": path, "content": text }))
        .collect();
    let start =
        json!({ "repo": "filtered", "files": content, "message": "a fixture beside the code" });
    turn(chain, 3, &[("c1", "forge_commit", start)]);
    answered(chain, thread, "c1");
    let asked = |extra: Value| {
        let mut asked = json!({ "repo": "filtered", "pattern": "needle", "prefix": "crates/", "mode": "lines" });
        asked
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        asked
    };
    turn(
        chain,
        5,
        &[
            ("g1", "forge_grep", asked(json!({}))),
            ("g2", "forge_grep", asked(json!({ "glob": "*.rs" }))),
            (
                "g3",
                "forge_grep",
                asked(json!({ "glob": "crates/*/src/*.rs" })),
            ),
            ("g4", "forge_grep", asked(json!({ "exclude": "examples" }))),
            (
                "g5",
                "forge_grep",
                asked(json!({ "glob": "**/src/**", "exclude": "story" })),
            ),
        ],
    );
    let paths = |call: &str| {
        let said = answered(chain, thread, call);
        let hits = said["hits"].as_array().unwrap().iter();
        let paths: Vec<String> = hits
            .map(|hit| hit["path"].as_str().unwrap().to_owned())
            .collect();
        (paths, said["next"].is_null())
    };
    let (lib, module, data) = (
        "crates/app/src/lib.rs",
        "crates/app/src/story/mod.rs",
        "crates/app/data.json",
    );
    assert_eq!(paths("g1"), (Vec::new(), false));
    assert_eq!(paths("g2"), (vec![lib.to_owned(), module.to_owned()], true));
    assert_eq!(paths("g3"), (vec![lib.to_owned()], true));
    assert_eq!(
        paths("g4"),
        (
            vec![data.to_owned(), lib.to_owned(), module.to_owned()],
            true
        )
    );
    assert_eq!(paths("g5"), (vec![lib.to_owned()], true));
}

fn outlined_id(chain: &MockChain, thread: u64) -> String {
    answered(chain, thread, "r1")["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_forge_read_naming_no_slice_answers_a_long_file_as_its_outline_and_whole_reads_it_whole() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "long reads", Some(WINDOW));
    let bound = crate::tools::WHOLE_UP_TO as usize;
    let body = "    let x = 1;\n".repeat(bound / 15 + 1);
    let rust = format!("fn first() {{\n{body}}}\n\npub struct Second;\n");
    let edge = "y".repeat(bound);
    let files = json!({
        "repo": "long",
        "files": [
            { "path": "src/lib.rs", "content": rust },
            { "path": "edge.txt", "content": edge },
        ],
        "message": "long files",
    });
    turn(chain, 3, &[("b1", "forge_commit", files)]);
    answered(chain, thread, "b1");
    let read = |path: &str| json!({ "repo": "long", "path": path });
    let whole = json!({ "repo": "long", "path": "src/lib.rs", "whole": true });
    let sliced = json!({ "repo": "long", "path": "src/lib.rs", "whole": true, "lines": [1, 2] });
    turn(
        chain,
        5,
        &[
            ("r1", "forge_read", read("src/lib.rs")),
            ("r2", "forge_read", whole),
            ("r3", "forge_read", read("edge.txt")),
            ("r4", "forge_read", sliced),
        ],
    );
    let outlined = answered(chain, thread, "r1");
    let names: Vec<&str> = outlined["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["first", "Second"]);
    assert_eq!(
        outlined["total_lines"],
        json!(rust.split_inclusive('\n').count())
    );
    assert_eq!(outlined["size"], json!(rust.len()));
    assert_eq!(
        outlined["text"],
        Value::Null,
        "a long file's text is left out"
    );
    assert_eq!(answered(chain, thread, "r2")["text"], json!(rust));
    assert_eq!(
        answered(chain, thread, "r3")["text"],
        json!(edge),
        "a file at the bound reads whole"
    );
    let (text, failed) = result_of(chain, thread, "r4");
    assert!(failed && text.contains("each go alone"), "{text}");
    let id = outlined_id(chain, thread);
    turn(
        chain,
        7,
        &[("r5", "forge_read", json!({ "repo": "long", "id": id }))],
    );
    let by_id = answered(chain, thread, "r5");
    assert_eq!(
        by_id["symbols"].as_array().map(Vec::len),
        Some(2),
        "read by id, a long file is outlined as Rust"
    );
}

#[test]
fn a_forge_grep_for_several_patterns_names_each_hit_s_patterns_and_folds_ascii_case_on_ask() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "several patterns", Some(WINDOW));
    seeded(&world, thread);
    let patterns = json!(["FN ONE", "mod b"]);
    let folded = json!({ "repo": "notes", "rev": "dev", "patterns": patterns.clone(), "ignore_case": true, "prefix": "src/", "mode": "lines" });
    let exact = json!({ "repo": "notes", "rev": "dev", "patterns": patterns, "prefix": "src/", "mode": "lines" });
    let one = json!({ "repo": "notes", "rev": "dev", "pattern": "FN TWO", "ignore_case": true, "mode": "lines" });
    let none = json!({ "repo": "notes", "rev": "dev", "patterns": [] });
    turn(
        chain,
        7,
        &[
            ("g1", "forge_grep", folded),
            ("g2", "forge_grep", exact),
            ("g3", "forge_grep", one),
            ("g4", "forge_grep", none),
        ],
    );
    let b = json!({ "path": "src/lib.rs", "line": 2, "text": "pub mod b;", "patterns": ["mod b"] });
    let one =
        json!({ "path": "src/lib.rs", "line": 4, "text": "fn one() {}", "patterns": ["FN ONE"] });
    assert_eq!(answered(chain, thread, "g1")["hits"], json!([b, one]));
    assert_eq!(answered(chain, thread, "g2")["hits"], json!([b]));
    let two = json!({ "path": "src/lib.rs", "line": 5, "text": "fn two() {}" });
    assert_eq!(answered(chain, thread, "g3")["hits"], json!([two]));
    let text = refusal(chain, thread, "g4");
    assert!(
        text.contains("forge_grep looks for a pattern or patterns"),
        "{text}"
    );
}

#[test]
fn a_files_grep_for_several_patterns_names_each_hit_s_patterns_and_folds_ascii_case_on_ask() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "several patterns in files", Some(WINDOW));
    commit(chain, ADA, "/shared/notes.md", "Alpha\nbeta GAMMA\n");
    let folded = json!({ "patterns": ["alpha", "gamma"], "ignore_case": true, "prefix": "/shared/notes", "mode": "lines" });
    let exact =
        json!({ "patterns": ["alpha", "GAMMA"], "prefix": "/shared/notes", "mode": "lines" });
    let one = json!({ "pattern": "ALPHA", "ignore_case": true, "prefix": "/shared/notes", "mode": "lines" });
    let plain = json!({ "pattern": "Alpha", "prefix": "/shared/notes" });
    let counted = json!({ "pattern": "a", "prefix": "/shared/notes", "mode": "count" });
    turn(
        chain,
        3,
        &[
            ("f1", "files_grep", folded),
            ("f2", "files_grep", exact),
            ("f3", "files_grep", one),
            ("f4", "files_grep", plain),
            ("f5", "files_grep", counted),
        ],
    );
    let path = "/shared/notes.md";
    let alpha = json!({ "path": path, "line": 1, "text": "Alpha", "patterns": ["alpha"] });
    let gamma = json!({ "path": path, "line": 2, "text": "beta GAMMA", "patterns": ["gamma"] });
    assert_eq!(answered(chain, thread, "f1")["hits"], json!([alpha, gamma]));
    let upper = json!({ "path": path, "line": 2, "text": "beta GAMMA", "patterns": ["GAMMA"] });
    assert_eq!(answered(chain, thread, "f2")["hits"], json!([upper]));
    let bare = json!({ "path": path, "line": 1, "text": "Alpha" });
    assert_eq!(answered(chain, thread, "f3")["hits"], json!([bare]));
    assert_eq!(answered(chain, thread, "f4")["files"], json!([path]));
    let two = json!([{ "path": path, "hits": 2 }]);
    assert_eq!(answered(chain, thread, "f5")["files"], two);
}

#[test]
fn a_forge_grep_with_mixed_spans_judges_each_file_s_last_lines_in_that_file_alone() {
    let world = narrow(64);
    let chain = &world.chain;
    let thread = world.opened("m1", "mixed spans", Some(WINDOW));
    let big = format!(
        "find me\none{}\n{}find me\nlast one\n",
        "x".repeat(52),
        "\0".repeat(64)
    );
    let files = json!({
        "repo": "seams",
        "files": [
            { "path": "a.txt", "content": "x\nfirst one\n" },
            { "path": "b.txt", "content": "second\n" },
            { "path": "z.txt", "content": big },
        ],
        "message": "seams",
    });
    turn(chain, 3, &[("c1", "forge_commit", files)]);
    answered(chain, thread, "c1");
    let asked = json!({ "repo": "seams", "patterns": ["one", "first one\nsecond", "x\nfind me"], "mode": "lines" });
    turn(chain, 5, &[("g1", "forge_grep", asked)]);
    let said = answered(chain, thread, "g1");
    let first = json!({ "path": "a.txt", "line": 2, "text": "first one", "patterns": ["one"] });
    let text = format!("one{}", "x".repeat(52));
    let before = json!({ "path": "z.txt", "line": 2, "text": text, "patterns": ["one"] });
    let last = json!({ "path": "z.txt", "line": null, "offset": 136, "text": "last one", "patterns": ["one"] });
    assert_eq!(said["hits"], json!([first, before, last]));
    assert_eq!(said["skipped"], json!(1));
}

#[test]
fn a_review_lands_from_any_conversation_of_the_agent_while_another_is_bound_to_its_change_room() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "open a change", Some(WINDOW));
    seeded(&world, thread);
    let open = json!({ "repo": "notes", "from": "dev", "into": "main", "title": "dev's own" });
    turn(chain, 7, &[("o1", "forge_change_open", open)]);
    let n = answered(chain, thread, "o1")["number"].as_u64().unwrap();
    let bind = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: chat::namespace::id(forge_chat::PROGRAM, &format!("notes:{n}")),
        },
    };
    let room: u64 = abi::decode(&chain.submit(signed(ADA), PROGRAM, &bind).unwrap()).unwrap();
    assert_ne!(room, thread);
    let comment = json!({ "repo": "notes", "number": n, "body": "Looks fine." });
    turn(chain, 9, &[("o2", "forge_change_comment", comment)]);
    super::schedule::quiet(chain, thread, "o2");
    let asked = forge::Query::Change {
        repo: "notes".into(),
        n,
        page: PageRequest::first(8),
    };
    let forge::Reply::Change { reviews, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!("a change answers Change")
    };
    let landed: Vec<&str> = reviews
        .items
        .iter()
        .map(|row| row.draft.body.as_str())
        .collect();
    assert_eq!(landed, ["Looks fine."]);
}

#[test]
fn a_forge_grep_answers_paths_counts_or_lines_a_limit_a_page_and_cuts_long_lines() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "short greps", Some(WINDOW));
    let long = format!("{}needle{}\n", "x".repeat(600), "y".repeat(600));
    let files = json!({
        "repo": "short",
        "files": [
            { "path": "a.txt", "content": "needle\nhay\nneedle\n" },
            { "path": "b.txt", "content": long },
            { "path": "c.txt", "content": "needle\n" },
        ],
        "message": "short greps",
    });
    turn(chain, 3, &[("c1", "forge_commit", files)]);
    answered(chain, thread, "c1");
    let paths = json!({ "repo": "short", "pattern": "needle", "limit": 2 });
    let counts = json!({ "repo": "short", "pattern": "needle", "mode": "count" });
    let lines = json!({ "repo": "short", "pattern": "needle", "mode": "lines", "limit": 1 });
    let cut = json!({ "repo": "short", "pattern": "needle", "mode": "lines", "prefix": "b.txt" });
    turn(
        chain,
        5,
        &[
            ("g1", "forge_grep", paths),
            ("g2", "forge_grep", counts),
            ("g3", "forge_grep", lines),
            ("g4", "forge_grep", cut),
        ],
    );
    let said = answered(chain, thread, "g1");
    assert_eq!(said["files"], json!(["a.txt", "b.txt"]));
    let rest = json!({ "repo": "short", "pattern": "needle", "limit": 2, "cursor": said["next"] });
    let counted = answered(chain, thread, "g2");
    let each = json!([
        { "path": "a.txt", "hits": 2 },
        { "path": "b.txt", "hits": 1 },
        { "path": "c.txt", "hits": 1 },
    ]);
    assert_eq!((&counted["files"], &counted["next"]), (&each, &json!(null)));
    let first = answered(chain, thread, "g3");
    let one = json!([{ "path": "a.txt", "line": 1, "text": "needle" }]);
    assert_eq!(first["hits"], one);
    let second = json!({ "repo": "short", "pattern": "needle", "mode": "lines", "limit": 1, "cursor": first["next"] });
    let text = format!("…needle{}…", "y".repeat(494));
    let long = json!([{ "path": "b.txt", "line": 1, "text": text, "line_bytes": 1206 }]);
    assert_eq!(answered(chain, thread, "g4")["hits"], long);
    turn(
        chain,
        7,
        &[("g5", "forge_grep", rest), ("g6", "forge_grep", second)],
    );
    assert_eq!(answered(chain, thread, "g5")["files"], json!(["c.txt"]));
    let third = json!([{ "path": "a.txt", "line": 3, "text": "needle" }]);
    assert_eq!(answered(chain, thread, "g6")["hits"], third);
}
