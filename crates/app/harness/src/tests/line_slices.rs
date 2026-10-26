//! Files and forge slice replies stay small and preserve byte-range access to omitted text.
use super::forge_tools::{answered, turn, world};
use super::*;

fn stored(chain: &MockChain, text: &str) {
    let files::Reply::Head(head) = chain.query(files::PROGRAM, &files::Query::Head).unwrap() else {
        panic!()
    };
    let chunks = text
        .as_bytes()
        .chunks(files::CHUNK_SIZE as usize)
        .map(|bytes| chain.put_blob(files::CHUNK, bytes.to_vec()).unwrap())
        .collect();
    chain
        .submit(
            signed(ADA),
            files::PROGRAM,
            &files::Op::Commit {
                base: head.map(|row| row.id),
                message: "slice fixture".into(),
                changes: vec![files::Change::Put {
                    path: "/shared/slices.md".into(),
                    exec: false,
                    meta: Default::default(),
                    content: files::Content::Chunks {
                        size: text.len() as u64,
                        chunks,
                    },
                }],
            },
        )
        .unwrap();
}

fn check(chain: &MockChain, thread: u64, call: &str, selected: &str, start: usize) -> Value {
    let (raw, failed) = result_of(chain, thread, call);
    assert!(!failed, "{raw}");
    assert!(raw.len() < 4096, "{call} answered {} bytes", raw.len());
    let value: Value = serde_json::from_str(&raw).unwrap();
    let shown = value["text"].as_str().unwrap();
    assert!(selected.starts_with(shown));
    assert!(!shown.is_empty());
    assert!(shown.len() < selected.len());
    assert_eq!(value["slice_bytes"], json!(selected.len()));
    assert_eq!(value["next_offset"], json!(start + shown.len()));
    assert!(value["line_bytes"].as_u64().unwrap() > shown.len() as u64);
    value
}

#[test]
fn files_line_slices_clip_long_utf8_lines_without_leaking_outside_the_slice() {
    let world = world();
    let chain = &world.chain;
    let selected = format!("{}\n", "é\"\\\t".repeat(1800));
    let text = format!("outside before\n{selected}outside after\n");
    stored(chain, &text);
    let thread = world.opened("m1", "files slices", Some(WINDOW));
    turn(
        chain,
        3,
        &[(
            "long",
            "files_read",
            json!({"path":"/shared/slices.md","lines":[2,2]}),
        )],
    );
    let reply = check(chain, thread, "long", &selected, "outside before\n".len());
    assert_eq!(reply["lines"], json!([2, 2]));
    assert_eq!(reply["eof"], json!(false));
    let offset = reply["next_offset"].as_u64().unwrap();
    turn(
        chain,
        5,
        &[(
            "more",
            "files_read",
            json!({"path":"/shared/slices.md","offset":offset,"length":64,"snapshot":reply["snapshot"]}),
        )],
    );
    let remainder = answered(chain, thread, "more");
    assert!(
        text.as_bytes()[offset as usize..]
            .starts_with(remainder["text"].as_str().unwrap().as_bytes())
    );
}

#[test]
fn forge_line_slices_clip_long_lines_and_keep_small_ranges_exact() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "forge slices", Some(WINDOW));
    let selected = format!("{}\n", "x\"\\".repeat(2200));
    let text = format!("before\n{selected}after\n");
    turn(
        chain,
        3,
        &[(
            "seed",
            "forge_commit",
            json!({"repo":"notes","files":[{"path":"NOTES.md","content":text}],"message":"slice fixture"}),
        )],
    );
    answered(chain, thread, "seed");
    turn(
        chain,
        5,
        &[
            (
                "long",
                "forge_read",
                json!({"repo":"notes","path":"NOTES.md","lines":[2,2]}),
            ),
            (
                "small",
                "forge_read",
                json!({"repo":"notes","path":"NOTES.md","lines":[3,3]}),
            ),
        ],
    );
    let reply = check(chain, thread, "long", &selected, "before\n".len());
    assert_eq!(reply["lines"], json!([2, 2]));
    assert_eq!(answered(chain, thread, "small")["text"], json!("after\n"));
    turn(
        chain,
        7,
        &[(
            "more",
            "forge_read",
            json!({"repo":"notes","id":reply["id"],"offset":reply["next_offset"],"length":64}),
        )],
    );
    let remainder = answered(chain, thread, "more");
    let offset = reply["next_offset"].as_u64().unwrap() as usize;
    assert!(text.as_bytes()[offset..].starts_with(remainder["text"].as_str().unwrap().as_bytes()));
}

#[test]
fn many_lines_headings_and_items_share_the_budget_but_whole_reads_remain_explicit() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "other slices", Some(WINDOW));
    let body = "short line\n".repeat(900);
    let notes = format!("before\n## Read\n{body}## After\nafter\n");
    let rust = format!("fn selected() {{\n{} }}\n", "    call();\n".repeat(900));
    stored(chain, &notes);
    turn(
        chain,
        3,
        &[(
            "seed",
            "forge_commit",
            json!({"repo":"notes","files":[{"path":"NOTES.md","content":notes},{"path":"src/lib.rs","content":rust}],"message":"slice fixture"}),
        )],
    );
    answered(chain, thread, "seed");
    turn(
        chain,
        5,
        &[
            (
                "many",
                "files_read",
                json!({"path":"/shared/slices.md","lines":[3,902]}),
            ),
            (
                "heading",
                "files_read",
                json!({"path":"/shared/slices.md","heading":"## Read"}),
            ),
            (
                "forge_heading",
                "forge_read",
                json!({"repo":"notes","path":"NOTES.md","heading":"## Read"}),
            ),
            (
                "item",
                "forge_read",
                json!({"repo":"notes","path":"src/lib.rs","symbol":"selected"}),
            ),
            (
                "whole",
                "files_read",
                json!({"path":"/shared/slices.md","whole":true}),
            ),
            (
                "empty",
                "forge_read",
                json!({"repo":"notes","path":"NOTES.md","lines":[9999,9999]}),
            ),
        ],
    );
    for (call, selected, first, start) in [
        ("many", body.as_str(), 3, "before\n## Read\n".len()),
        (
            "heading",
            &notes["before\n".len()..notes.find("## After").unwrap()],
            2,
            "before\n".len(),
        ),
        (
            "forge_heading",
            &notes["before\n".len()..notes.find("## After").unwrap()],
            2,
            "before\n".len(),
        ),
        ("item", rust.as_str(), 1, 0),
    ] {
        let reply = answered(chain, thread, call);
        let (raw, failed) = result_of(chain, thread, call);
        assert!(!failed);
        assert!(raw.len() < 4096, "{call}: {}", raw.len());
        let shown = reply["text"].as_str().unwrap();
        assert!(selected.starts_with(shown));
        assert_eq!(reply["slice_bytes"], json!(selected.len()));
        assert_eq!(reply["next_offset"], json!(start + shown.len()));
        let last = first + shown.split_inclusive('\n').count() - 1;
        assert_eq!(reply["lines"], json!([first, last]));
        assert!(last < first + selected.split_inclusive('\n').count() - 1);
    }
    assert_eq!(answered(chain, thread, "whole")["text"], json!(notes));
    assert_eq!(answered(chain, thread, "empty")["text"], json!(""));
}
