//! An agent's workspace in files: `forge_commit` takes a files file or a whole directory, read
//! at one snapshot.
use forge::EntryKind::{Directory, Executable, File};

use super::forge_commit::{forged, log, names};
use super::*;

fn put(chain: &MockChain, path: &str, text: &str, exec: bool, meta: &[(&str, &str)]) -> BlobId {
    let base = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let commit = files::Op::Commit {
        base,
        message: "workspace".into(),
        changes: vec![files::Change::Put {
            path: path.into(),
            exec,
            meta: meta
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            content: files::Content::Chunks {
                size: text.len() as u64,
                chunks: text
                    .as_bytes()
                    .chunks(files::CHUNK_SIZE as usize)
                    .map(|chunk| chain.put_blob(files::CHUNK, chunk.to_vec()).unwrap())
                    .collect(),
            },
        }],
    };
    abi::decode(&chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap()).unwrap()
}

fn turn(chain: &MockChain, height: u64, calls: &[(&str, &str, Value)]) {
    chain.at(height, 0);
    let uses: Vec<Value> = calls
        .iter()
        .map(|(id, tool, input)| tool_use(id, tool, input.clone()))
        .collect();
    model_says(chain, Value::Array(uses), "tool_use");
    chain.at(height + 1, 0);
    for (id, _, _) in calls {
        let_call_run(chain, id);
    }
}

fn committed(chain: &MockChain, repo: &str, at: &str, dir: &str, name: &str) -> String {
    let asked = forge::Query::Tree {
        repo: repo.into(),
        at: at.into(),
        path: dir.as_bytes().to_vec(),
        page: PageRequest::first(16),
    };
    let forge::Reply::Tree { page, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let entry = page
        .items
        .into_iter()
        .find(|entry| entry.name == name.as_bytes())
        .expect(name);
    let asked = forge::Query::Blob {
        repo: repo.into(),
        oid: entry.oid,
        range: None,
    };
    let forge::Reply::Blob { blob, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    String::from_utf8(blob.bytes).unwrap()
}

fn child(chain: &MockChain, repo: &str, parent: &str) -> String {
    log(chain, repo)
        .into_iter()
        .find(|commit| commit.parents == [parent.to_owned()])
        .expect("a commit on top")
        .oid
}

#[test]
fn a_commit_takes_a_files_file_a_files_directory_and_inline_content_read_at_one_snapshot() {
    let world = forged(10_000);
    let chain = &world.chain;
    put(chain, "/home/Ada/ws/README.md", "# Notes\n", false, &[]);
    put(
        chain,
        "/home/Ada/ws/src/main.rs",
        "fn main() {}\n",
        false,
        &[],
    );
    let cut = put(chain, "/home/Ada/ws/src/bin/run.sh", "echo ok\n", true, &[]);
    keeps_every_snapshot(chain);
    let thread = world.opened("m1", "commit the workspace", Some(WINDOW));
    let start = json!({
        "repo": "notes",
        "files": [
            { "path": "README.md", "source": "/home/Ada/ws/README.md" },
            { "path": "code/", "source": "/home/Ada/ws/src/" },
            { "path": "LICENSE", "content": "MIT\n" },
        ],
        "message": "From the workspace",
    });
    turn(chain, 3, &[("c1", "forge_commit", start)]);
    let (text, failed) = result_of(chain, thread, "c1");
    assert!(!failed, "{text}");
    let said: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (
            said["ok"].clone(),
            said["pushed"].clone(),
            said["parent"].clone()
        ),
        (json!(true), json!("refs/heads/main"), Value::Null),
        "the result names the branch and the commit, never the contents"
    );
    assert!(said["commit"].is_string(), "{said}");
    let [first] = log(chain, "notes").try_into().unwrap();
    let top = [
        ("LICENSE".to_owned(), File),
        ("README.md".to_owned(), File),
        ("code".to_owned(), Directory),
    ];
    assert_eq!(names(chain, "notes", &first.oid, ""), top);
    assert_eq!(
        names(chain, "notes", &first.oid, "code"),
        [("bin".to_owned(), Directory), ("main.rs".to_owned(), File)]
    );
    assert_eq!(
        names(chain, "notes", &first.oid, "code/bin"),
        [("run.sh".to_owned(), Executable)],
        "a source keeps its files mode"
    );
    assert_eq!(
        committed(chain, "notes", &first.oid, "code", "main.rs"),
        "fn main() {}\n"
    );

    put(
        chain,
        "/home/Ada/ws/src/main.rs",
        "fn main() { run() }\n",
        false,
        &[],
    );
    let again = json!({
        "repo": "notes",
        "files": [{ "path": "code", "source": "/home/Ada/ws/src" }],
        "message": "The workspace again",
    });
    turn(chain, 5, &[("c2", "forge_commit", again)]);
    let (text, failed) = result_of(chain, thread, "c2");
    assert!(!failed, "{text}");
    let second = child(chain, "notes", &first.oid);
    assert_eq!(
        committed(chain, "notes", &second, "code", "main.rs"),
        "fn main() { run() }\n"
    );
    assert_eq!(
        names(chain, "notes", &second, ""),
        top,
        "a source directory never deletes what the workspace lacks"
    );

    let pinned = json!({
        "repo": "notes",
        "files": [{ "path": "old/main.rs", "source": "/home/Ada/ws/src/main.rs" }],
        "message": "As it was",
        "snapshot": abi::hex(cut.digest()),
    });
    turn(chain, 7, &[("c3", "forge_commit", pinned)]);
    let (text, failed) = result_of(chain, thread, "c3");
    assert!(!failed, "{text}");
    let third = child(chain, "notes", &second);
    assert_eq!(
        committed(chain, "notes", &third, "old", "main.rs"),
        "fn main() {}\n",
        "every source is read at the snapshot the call names"
    );
}

#[test]
fn a_missing_source_or_an_item_that_is_not_one_file_is_refused_and_nothing_is_committed() {
    let world = forged(10_000);
    let chain = &world.chain;
    let cut = put(chain, "/home/Ada/ws/a.md", "a\n", false, &[]);
    let thread = world.opened("m1", "commit", Some(WINDOW));
    let commit = |files: Value| json!({ "repo": "notes", "files": files, "message": "m" });
    let source = |path: &str| json!({ "path": path, "source": "/home/Ada/ws/a.md" });
    let calls = [
        (
            "c1",
            "forge_commit",
            commit(json!([{ "path": "b.md", "source": "/home/Ada/ws/b.md" }])),
        ),
        (
            "c2",
            "forge_commit",
            commit(json!([{ "path": "a.md", "source": "/home/Ada/ws/a.md", "content": "a\n" }])),
        ),
        (
            "c3",
            "forge_commit",
            commit(json!([{ "path": "a.md", "source": "/home/Ada/ws/a.md", "executable": true }])),
        ),
        (
            "c4",
            "forge_commit",
            commit(json!([source("a.md"), { "path": "a.md", "content": "b\n" }])),
        ),
        ("c5", "forge_commit", commit(json!([{ "path": "a.md" }]))),
    ];
    turn(chain, 3, &calls);
    let (missing, failed) = result_of(chain, thread, "c1");
    assert!(failed && missing.starts_with(code::NOT_FOUND), "{missing}");
    assert!(
        missing.contains("/home/Ada/ws/b.md") && missing.contains(&abi::hex(cut.digest())),
        "the refusal names the source and the snapshot it was read at: {missing}"
    );
    for (call, says) in [
        ("c2", "give only one of"),
        ("c3", "executable goes with content"),
        ("c4", "a.md is written twice"),
        ("c5", "give content, source, copy, blob or edits"),
    ] {
        let (text, failed) = result_of(chain, thread, call);
        assert!(failed && text.contains(says), "{call}: {text}");
    }
    let asked = forge::Query::Repo {
        repo: "notes".into(),
    };
    let refused = chain
        .query::<_, forge::Reply>(forge::PROGRAM, &asked)
        .unwrap_err();
    assert_eq!(
        refused.code,
        code::NOT_FOUND,
        "no call created the repository"
    );
}

#[test]
fn a_commit_whose_source_a_storage_has_reads_it_first() {
    let world = forged(10_000);
    let chain = &world.chain;
    let at = "/home/Ada/ws/notes.md";
    put(chain, at, "kept elsewhere\n", false, &[]);
    chain.stow_away(&copies::chunk(b"kept elsewhere\n"));
    let thread = world.opened("m1", "commit the notes", Some(WINDOW));
    let commit = json!({
        "repo": "notes",
        "message": "notes",
        "files": [{ "path": "notes.md", "source": at }],
    });
    blob_put::made(chain, 3, &[("c1", "forge_commit", commit)]);
    assert!(copies::files_are_asked(chain));
    copies::files_answer(chain);
    let (text, failed) = result_of(chain, thread, "c1");
    assert!(!failed, "{text}");
    let [first] = log(chain, "notes").try_into().unwrap();
    assert_eq!(
        committed(chain, "notes", &first.oid, "", "notes.md"),
        "kept elsewhere\n"
    );
}

#[test]
fn a_commit_whose_source_changes_while_it_is_read_is_refused_saying_so() {
    let world = forged(10_000);
    let chain = &world.chain;
    let at = "/home/Ada/ws/notes.md";
    put(chain, at, "first\n", false, &[]);
    chain.stow_away(&copies::chunk(b"first\n"));
    let thread = world.opened("m1", "commit the notes", Some(WINDOW));
    let commit = json!({
        "repo": "notes",
        "message": "notes",
        "files": [{ "path": "notes.md", "source": at }],
    });
    blob_put::made(chain, 3, &[("c1", "forge_commit", commit)]);
    assert!(copies::files_are_asked(chain));
    put(chain, at, "second\n", false, &[]);
    chain.drop_blob(&copies::chunk(b"first\n"));
    copies::files_answer(chain);
    let (why, failed) = result_of(chain, thread, "c1");
    assert!(failed && why.contains("changed while it was read"), "{why}");
}
