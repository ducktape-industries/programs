//! files_write makes its chunks in the block that runs the call, from the bytes the call carries:
//! no relay, no preparation, and the original agent's commit in the same call.
use super::*;

fn stat(chain: &MockChain, path: &str) -> Option<files::EntryInfo> {
    let files::Reply::Stat { entry, .. } = chain
        .query(
            files::PROGRAM,
            &files::Query::Stat {
                path: path.into(),
                at: None,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    entry
}

fn spans_of(chain: &MockChain, path: &str) -> files::Spans {
    let info = stat(chain, path).unwrap();
    let files::Node::File { file, .. } = info.node else {
        panic!()
    };
    let whole = files::Query::Spans {
        file,
        offset: 0,
        len: u64::MAX,
    };
    let files::Reply::Spans(Some(spans)) = chain.query(files::PROGRAM, &whole).unwrap() else {
        panic!()
    };
    spans
}

fn chunks_of(chain: &MockChain, path: &str) -> Vec<BlobId> {
    let spans = spans_of(chain, path).spans;
    spans.into_iter().map(|span| span.blob).collect()
}

fn held_by(chain: &MockChain, program: &str, id: &BlobId) -> bool {
    let host = chain.host(program).borrow();
    let alone = host
        .holders
        .get(id)
        .is_some_and(|holders| holders.contains(program));
    let on_a_line = host
        .lines
        .iter()
        .any(|((holder, _), held)| holder == program && held == id);
    alone || on_a_line
}

fn written_by_the_model(
    chain: &MockChain,
    thread: u64,
    height: u64,
    call: &str,
    path: &str,
    content: &str,
) {
    chain.at(height, 0);
    model_says(
        chain,
        json!([tool_use(
            call,
            "files_write",
            json!({ "path": path, "content": content })
        )]),
        "tool_use",
    );
    let (text, failed) = result_of(chain, thread, call);
    assert!(!failed, "{text}");
}

fn content_of(chain: &MockChain, path: &str) -> Vec<u8> {
    let file = spans_of(chain, path);
    let host = chain.host(&harness()).borrow();
    let bytes: Vec<u8> = file
        .spans
        .iter()
        .flat_map(|span| host.blobs[&span.blob].body.clone())
        .collect();
    assert_eq!(file.size, bytes.len() as u64);
    bytes
}

#[test]
fn files_write_commits_ordered_multichunk_content_in_its_own_block() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("in-place", "write", Some(WINDOW));
    let content = "a".repeat(files::CHUNK_SIZE as usize) + "b";
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "big",
            "files_write",
            json!({ "path": "/shared/big", "content": content })
        )]),
        "tool_use",
    );
    assert!(assigned(chain, RELAY).is_empty(), "no relay");
    assert!(chain.preparations().is_empty(), "no preparation");
    assert!(chain.reads().is_empty(), "no read");
    let (text, failed) = result_of(chain, thread, "big");
    assert!(!failed, "{text}");
    assert_eq!(content_of(chain, "/shared/big"), content.as_bytes());
    let chunks = chunks_of(chain, "/shared/big");
    let host = chain.host(&harness()).borrow();
    assert_eq!(chunks.len(), 2, "1 MiB and one byte make two chunks");
    for id in &chunks {
        assert_eq!(host.blobs[id].kind, files::CHUNK);
    }
}

#[test]
fn a_refused_commit_leaves_the_file_as_it_was() {
    let world = world();
    let chain = &world.chain;
    let stale = commit(chain, ADA, "/shared/stale", "old");
    commit(chain, ADA, "/shared/stale", "new");
    let thread = world.opened("stale", "write", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "stale",
            "files_write",
            json!({
                "path": "/shared/stale",
                "content": "mine",
                "base": abi::hex(stale.digest()),
            })
        )]),
        "tool_use",
    );
    let (text, failed) = result_of(chain, thread, "stale");
    assert!(failed, "{text}");
    assert_eq!(content_of(chain, "/shared/stale"), b"new");
}

fn refused_write(chain: &MockChain, thread: u64, height: u64, call: &str, input: Value) -> String {
    chain.at(height, 0);
    model_says(
        chain,
        json!([tool_use(call, "files_write", input)]),
        "tool_use",
    );
    let (text, failed) = result_of(chain, thread, call);
    assert!(failed, "{text}");
    text
}

#[test]
fn a_whole_write_over_what_another_account_left_takes_the_base_it_was_read_at() {
    let world = world();
    let chain = &world.chain;
    let path = "/shared/plan.md";
    commit(chain, ADA, path, "Ada's plan");
    let thread = world.opened("plan", "add your part", Some(WINDOW));
    chain.at(3, 0);
    let words = "Ada's plan, with one more line";
    let edited = commit(chain, ADA, path, words);

    let blind = json!({ "path": path, "content": "the agent's plan" });
    let refused = refused_write(chain, thread, 4, "blind", blind);
    assert!(refused.starts_with(code::STALE), "{refused}");
    assert!(refused.contains("block 3"), "{refused}");
    let base = abi::hex(edited.digest());
    assert!(refused.contains(&base), "{refused}");
    assert_eq!(content_of(chain, path), words.as_bytes());

    chain.at(5, 0);
    let both = format!("{words}\nand the agent's part");
    let read = json!({ "path": path, "content": both, "base": base });
    model_says(
        chain,
        json!([tool_use("read", "files_write", read)]),
        "tool_use",
    );
    let (text, failed) = result_of(chain, thread, "read");
    assert!(!failed, "{text}");
    assert_eq!(content_of(chain, path), both.as_bytes());

    written_by_the_model(chain, thread, 6, "own", path, "the agent's own, again");
    assert_eq!(content_of(chain, path), b"the agent's own, again");
}

#[test]
fn files_write_sets_the_mode_it_is_given() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("listed", "write", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "listed",
            "files_write",
            json!({
                "path": "/shared/listed",
                "content": "x",
                "executable": true,
            })
        )]),
        "tool_use",
    );
    let (text, failed) = result_of(chain, thread, "listed");
    assert!(!failed, "{text}");
    let info = stat(chain, "/shared/listed").unwrap();
    let files::Node::File { exec, .. } = info.node else {
        panic!()
    };
    assert!(exec);
    assert_eq!(content_of(chain, "/shared/listed"), b"x");
}

#[test]
fn a_write_given_no_message_says_what_it_wrote() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("unsaid", "write", Some(WINDOW));
    written_by_the_model(chain, thread, 3, "unsaid", "/shared/notes/week.md", "x");
    let files::Reply::Head(Some(head)) = chain.query(files::PROGRAM, &files::Query::Head).unwrap()
    else {
        panic!()
    };
    assert_eq!(head.message, "Write week.md");
}

#[test]
fn a_written_files_chunks_are_files_to_keep_so_writing_it_again_lets_the_old_ones_go() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("again", "write", Some(WINDOW));
    let first = "a".repeat(files::CHUNK_SIZE as usize) + "first";
    written_by_the_model(chain, thread, 3, "first", "/shared/again", &first);
    let first_chunks = chunks_of(chain, "/shared/again");
    assert_eq!(first_chunks.len(), 2);
    for id in &first_chunks {
        assert!(
            held_by(chain, files::PROGRAM, id),
            "files holds what it keeps"
        );
        assert!(!held_by(chain, &harness(), id), "harness holds none of it");
    }
    written_by_the_model(chain, thread, 4, "second", "/shared/again", "second");
    assert_eq!(content_of(chain, "/shared/again"), b"second");
    for id in &first_chunks {
        let held = held_by(chain, files::PROGRAM, id) || held_by(chain, &harness(), id);
        assert!(!held, "a replaced chunk is held by no one");
    }
}

#[test]
fn a_refused_commit_lets_its_chunks_go() {
    let world = world();
    let chain = &world.chain;
    let stale = commit(chain, ADA, "/shared/stale", "old");
    commit(chain, ADA, "/shared/stale", "new");
    let thread = world.opened("stale", "write", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "stale",
            "files_write",
            json!({
                "path": "/shared/stale",
                "content": "refused bytes",
                "base": abi::hex(stale.digest()),
            })
        )]),
        "tool_use",
    );
    let (text, failed) = result_of(chain, thread, "stale");
    assert!(failed, "{text}");
    let refused_chunk = chain
        .host(&harness())
        .borrow()
        .blobs
        .iter()
        .find(|(_, blob)| blob.body == b"refused bytes")
        .map(|(id, _)| *id)
        .expect("the call put its chunk");
    let held = held_by(chain, files::PROGRAM, &refused_chunk)
        || held_by(chain, &harness(), &refused_chunk);
    assert!(!held, "a chunk no commit named is held by no one");
}

fn refused_call(chain: &MockChain, thread: u64, call: &str) -> String {
    let (text, failed) = result_of(chain, thread, call);
    assert!(failed, "{call}: {text}");
    text
}

fn sent(chain: &MockChain, height: u64, call: &str, tool: &str, input: Value) {
    chain.at(height, 0);
    model_says(chain, json!([tool_use(call, tool, input)]), "tool_use");
    chain.at(height + 1, 0);
}

#[test]
fn what_another_account_made_or_changed_last_is_removed_or_moved_only_with_the_base_it_names() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("tidy", "tidy up", Some(WINDOW));
    commit(chain, ADA, "/shared/fair/plan.md", "Ada's plan");
    written_by_the_model(chain, thread, 3, "beside", "/shared/fair/notes.md", "mine");
    chain.at(4, 0);
    let last = commit(chain, ADA, "/shared/fair/list.md", "Ada's list");
    let base = abi::hex(last.digest());

    let folder = json!({ "path": "/shared/fair" });
    let aside = json!({ "from": "/shared/fair/list.md", "to": "/shared/old.md" });
    let made_by_ada = json!({ "path": "/shared/fair/plan.md" });
    for (height, call, tool, input) in [
        (5, "folder", "files_remove", folder),
        (7, "aside", "files_move", aside),
        (9, "file", "files_remove", made_by_ada),
    ] {
        sent(chain, height, call, tool, input);
        let refused = refused_call(chain, thread, call);
        assert!(refused.contains("Ada (account"), "{call}: {refused}");
        assert!(refused.contains("with base"), "{call}: {refused}");
    }
    assert!(refused_call(chain, thread, "folder").contains(&base));
    assert_eq!(content_of(chain, "/shared/fair/list.md"), b"Ada's list");

    let own = json!({ "path": "/shared/fair/notes.md" });
    sent(chain, 11, "own", "files_remove", own);
    assert!(stat(chain, "/shared/fair/notes.md").is_none());
    let meant = json!({ "path": "/shared/fair/list.md", "base": base });
    world.mention("more", "and the list");
    sent(chain, 13, "meant", "files_remove", meant);
    assert!(stat(chain, "/shared/fair/list.md").is_none());
}

#[test]
fn an_agent_is_refused_a_write_of_its_own_settings_that_would_stop_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("in-place", "speak Korean", Some(WINDOW));
    let before = stat(chain, CONFIG).unwrap();
    let base = abi::hex(super::network::head(chain).digest());
    let made_up = "+++\nmodel = \"m\"\nvoice_language = \"ko\"\n+++\nYou are Scout.\n";
    let edit = json!({ "before": "max_tokens", "insert": "voice_language = \"ko\"\n" });
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            tool_use(
                "whole",
                "files_write",
                json!({ "path": CONFIG, "content": made_up, "base": base })
            ),
            tool_use(
                "part",
                "files_edit",
                json!({ "path": CONFIG, "edits": [edit] })
            ),
        ]),
        "tool_use",
    );
    for call in ["whole", "part"] {
        let_call_run(chain, call);
        let (text, failed) = result_of(chain, thread, call);
        assert!(failed, "{call}: {text}");
        assert!(
            text.contains("would stop you") && text.contains("voice_language"),
            "{call}: {text}"
        );
    }
    assert_eq!(stat(chain, CONFIG).unwrap(), before, "the file stands");
}

#[test]
fn files_edit_of_a_link_edits_the_file_it_opens_as_and_leaves_the_link() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, "/shared/june.md", "June");
    let thread = world.opened("link", "mend the newest report", Some(WINDOW));
    let link = json!({ "path": "/shared/latest.md", "link_to": "/shared/june.md" });
    let mend = json!({ "replace": "June", "with": "June, mended" });
    let edit = json!({ "path": "/shared/latest.md", "edits": [mend] });
    for (height, call, tool, input) in [
        (3, "link", "files_write", link),
        (5, "edit", "files_edit", edit),
    ] {
        sent(chain, height, call, tool, input);
        let_call_run(chain, call);
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{call}: {text}");
    }
    assert_eq!(content_of(chain, "/shared/june.md"), b"June, mended");
    let opens = stat(chain, "/shared/latest.md").unwrap();
    assert_eq!(opens.path, "/shared/june.md");
}

#[test]
fn files_write_makes_a_path_open_as_another_one_that_is_there() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, "/shared/june.md", "June");
    let thread = world.opened("link", "latest.md opens the newest report", Some(WINDOW));
    let write = |call: &str, asked: Value| {
        let mut input = json!({ "path": "/shared/latest.md" });
        for (key, value) in asked.as_object().unwrap() {
            input[key] = value.clone();
        }
        tool_use(call, "files_write", input)
    };
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            write("link", json!({ "link_to": "/shared/june.md" })),
            write("nowhere", json!({ "link_to": "/shared/july.md" })),
            write("beside", json!({ "link_to": "june.md" })),
            write(
                "both",
                json!({ "link_to": "/shared/june.md", "content": "June" })
            ),
            write("neither", json!({})),
        ]),
        "tool_use",
    );
    let (text, failed) = result_of(chain, thread, "link");
    assert!(!failed, "{text}");
    assert_eq!(content_of(chain, "/shared/latest.md"), b"June");
    for (call, why) in [
        ("nowhere", "nothing is at /shared/july.md"),
        ("beside", "absolute path"),
        ("both", "one of the two"),
        ("neither", "one of the two"),
    ] {
        let (text, failed) = result_of(chain, thread, call);
        assert!(failed, "{call}: {text}");
        assert!(text.contains(why), "{call}: {text}");
    }
}
