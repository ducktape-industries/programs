//! What the files_* tools leave: the chunks a file is kept in, its mode and meta, a link, a list that
//! stands beside others, and what another account made.
use super::guards::chain_with;
use super::*;

fn entry_at(chain: &MockChain, path: &str) -> EntryInfo {
    let asked = Query::Stat {
        path: path.into(),
        at: None,
    };
    let Reply::Stat {
        entry: Some(entry), ..
    } = chain.query(PROGRAM, &asked).unwrap()
    else {
        panic!("nothing is at {path}");
    };
    entry
}

fn is_executable(entry: &EntryInfo) -> bool {
    matches!(entry.node, Node::File { exec: true, .. })
}

fn chunks_of(chain: &MockChain, path: &str) -> Vec<BlobId> {
    let Node::File { file, .. } = entry_at(chain, path).node else {
        panic!("{path} is a file");
    };
    let whole = Query::Spans {
        file,
        offset: 0,
        len: u64::MAX,
    };
    let Reply::Spans(Some(spans)) = chain.query(PROGRAM, &whole).unwrap() else {
        panic!("{path} is kept in spans");
    };
    spans.spans.into_iter().map(|span| span.blob).collect()
}

fn files_holds(chain: &MockChain, id: &BlobId) -> bool {
    let host = chain.host(PROGRAM).borrow();
    let alone = (host.holders.get(id)).is_some_and(|holders| holders.contains(PROGRAM));
    let on_a_line = (host.lines.iter()).any(|((holder, _), held)| holder == PROGRAM && held == id);
    alone || on_a_line
}

fn head(chain: &MockChain) -> SnapshotRow {
    let Reply::Head(Some(head)) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!("a snapshot stands");
    };
    head
}

#[test]
fn a_files_chunks_are_files_to_keep_until_it_is_written_again() {
    let chain = chain();
    let first = "a".repeat(CHUNK_SIZE as usize) + "b";
    sent(&chain, ADA, ToolOp::Write(text("/shared/big", &first))).unwrap();
    let mut whole = read("/shared/big");
    whole.whole = Some(true);
    let (answer, _) = asked(&chain, ToolQuery::Read(whole)).unwrap();
    assert_eq!(answer["text"], json!(first));
    let chunks = chunks_of(&chain, "/shared/big");
    assert_eq!(chunks.len(), 2, "a chunk's length and one byte");
    assert!(chunks.iter().all(|id| files_holds(&chain, id)));

    sent(&chain, ADA, ToolOp::Write(text("/shared/big", "second"))).unwrap();
    assert_eq!(holds(&chain, "/shared/big"), Some(json!("second")));
    assert!(!chunks.iter().any(|id| files_holds(&chain, id)));
}

#[test]
fn a_refused_write_leaves_the_file_as_it_was_and_no_chunk() {
    let chain = chain();
    let path = "/shared/stale";
    let old = put(&chain, path, b"old", false, &[]);
    put(&chain, path, b"new", false, &[]);
    let mut late = text(path, "refused bytes");
    late.base = Some(abi::hex(old.digest()));
    assert_eq!(
        sent(&chain, ADA, ToolOp::Write(late)).unwrap_err().code,
        code::STALE
    );
    assert_eq!(holds(&chain, path), Some(json!("new")));
    let chunk = ::program::blob_id(HashKind::Sha256, CHUNK, b"refused bytes").unwrap();
    assert!(!chain.keeps_blob(&chunk));
}

#[test]
fn a_folder_is_not_written_over_and_a_link_to_one_is() {
    let chain = chain();
    put(&chain, "/shared/notes/june", b"rain", false, &[]);
    let refused = sent(&chain, ADA, ToolOp::Write(text("/shared/notes", "all"))).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains("is a folder"), "{refused:?}");
    let mut linked = text("/shared/notes", "");
    (linked.content, linked.link_to) = (None, Some("/shared/notes/june".into()));
    assert!(sent(&chain, ADA, ToolOp::Write(linked.clone())).is_err());
    assert_eq!(holds(&chain, "/shared/notes/june"), Some(json!("rain")));

    linked.path = "/shared/latest".into();
    linked.link_to = Some("/shared/notes".into());
    sent(&chain, ADA, ToolOp::Write(linked)).unwrap();
    sent(&chain, ADA, ToolOp::Write(text("/shared/latest", "sun"))).unwrap();
    assert_eq!(holds(&chain, "/shared/latest"), Some(json!("sun")));
    assert_eq!(holds(&chain, "/shared/notes/june"), Some(json!("rain")));
}

#[test]
fn a_write_or_an_edit_keeps_the_mode_and_the_meta_unless_it_is_given_a_mode() {
    let chain = chain();
    let path = "/shared/run.sh";
    let meta = [("source.program", "chat")];
    let kept: BTreeMap<String, String> = BTreeMap::from([("source.program".into(), "chat".into())]);
    put(&chain, path, b"June\n", true, &meta);
    let mut edit = mended(path, "June\n");
    edit.edits[0].with = Some("August".into());
    sent(&chain, ADA, ToolOp::Edit(edit)).unwrap();
    assert_eq!(holds(&chain, path), Some(json!("August\n")));
    let edited = entry_at(&chain, path);
    assert!(is_executable(&edited));
    assert_eq!(edited.meta, kept);

    sent(&chain, ADA, ToolOp::Write(text(path, "echo two\n"))).unwrap();
    let written = entry_at(&chain, path);
    assert!(is_executable(&written));
    assert_eq!(written.meta, kept);

    let mut plain = text(path, "echo three\n");
    plain.executable = Some(false);
    sent(&chain, ADA, ToolOp::Write(plain)).unwrap();
    let plain = entry_at(&chain, path);
    assert!(!is_executable(&plain));
    assert_eq!(plain.meta, kept);

    let mut new = text("/shared/new.sh", "echo\n");
    sent(&chain, ADA, ToolOp::Write(new.clone())).unwrap();
    assert!(!is_executable(&entry_at(&chain, "/shared/new.sh")));
    new.executable = Some(true);
    sent(&chain, ADA, ToolOp::Write(new)).unwrap();
    assert!(is_executable(&entry_at(&chain, "/shared/new.sh")));
}

#[test]
fn an_edit_applies_its_steps_in_order_or_none_of_them() {
    let chain = chain();
    let path = "/shared/board.md";
    let board = "# Board\n- J-1 open\n- J-2 open\n";
    put(&chain, path, board.as_bytes(), false, &[]);
    let step = |replace: Option<&str>, with: Option<&str>| EditArg {
        replace: replace.map(Into::into),
        with: with.map(Into::into),
        after: None,
        before: None,
        insert: None,
        append: None,
    };
    let after = EditArg {
        after: Some("# Board\n".into()),
        insert: Some("Owner: ada\n".into()),
        ..step(None, None)
    };
    let before = EditArg {
        before: Some("- J-2".into()),
        insert: Some("- J-1b open\n".into()),
        ..step(None, None)
    };
    let append = EditArg {
        append: Some("- J-3 open\n".into()),
        ..step(None, None)
    };
    let edit = |edits: Vec<EditArg>| {
        ToolOp::Edit(EditArgs {
            edits,
            ..mended(path, board)
        })
    };
    let twice = edit(vec![step(Some(" open"), Some(" done"))]);
    let why = sent(&chain, ADA, twice).unwrap_err().message;
    assert!(why.contains("2 times, at lines 2, 3"), "{why}");
    let nowhere = edit(vec![append.clone(), step(Some("- J-9"), Some("- J-10"))]);
    let refused = sent(&chain, ADA, nowhere).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    assert!(refused.message.contains("edit 2"), "{}", refused.message);
    assert_eq!(holds(&chain, path), Some(json!(board)));

    let done = step(Some("- J-1 open"), Some("- J-1 done"));
    let answer = sent(&chain, ADA, edit(vec![done, after, before, append])).unwrap();
    assert_eq!(
        answer,
        json!({ "snapshot": abi::hex(head(&chain).id.digest()) }),
        "the snapshot it made, never the text"
    );
    assert_eq!(
        holds(&chain, path),
        Some(json!(
            "# Board\nOwner: ada\n- J-1 done\n- J-1b open\n- J-2 open\n- J-3 open\n"
        ))
    );
}

#[test]
fn a_write_given_no_message_says_what_it_wrote() {
    let chain = chain();
    let week = text("/shared/notes/week.md", "x");
    sent(&chain, ADA, ToolOp::Write(week)).unwrap();
    assert_eq!(head(&chain).message, "Write week.md");
}

#[test]
fn a_path_opens_as_another_only_where_something_is_there() {
    let chain = chain();
    put(&chain, "/shared/june.md", b"June", false, &[]);
    let write = |content: Option<&str>, link_to: Option<&str>| {
        ToolOp::Write(WriteArgs {
            content: content.map(Into::into),
            link_to: link_to.map(Into::into),
            ..text("/shared/latest.md", "")
        })
    };
    sent(&chain, ADA, write(None, Some("/shared/june.md"))).unwrap();
    assert_eq!(holds(&chain, "/shared/latest.md"), Some(json!("June")));
    for (tool, says) in [
        (
            write(None, Some("/shared/july.md")),
            "nothing is at /shared/july.md",
        ),
        (write(None, Some("june.md")), "absolute path"),
        (
            write(Some("June"), Some("/shared/june.md")),
            "one of the two",
        ),
        (write(None, None), "one of the two"),
    ] {
        let why = sent(&chain, ADA, tool).unwrap_err().message;
        assert!(why.contains(says), "{why}");
    }
}

#[test]
fn a_folder_in_which_another_account_changed_something_is_theirs_too() {
    let chain = chain();
    let folder = |base| {
        ToolOp::Remove(RemoveArgs {
            path: "/shared/fair".into(),
            base,
            message: None,
        })
    };
    sent(&chain, BO, ToolOp::Write(text("/shared/fair/notes", "his"))).unwrap();
    chain.at(4, 0);
    let last = put(&chain, "/shared/fair/list", b"hers", false, &[]);
    let base = abi::hex(last.digest());
    let refused = sent(&chain, BO, folder(None)).unwrap_err();
    assert_eq!(refused.code, code::STALE);
    for said in ["ada (account 1)", "with base", &base] {
        assert!(refused.message.contains(said), "{}", refused.message);
    }
    assert_eq!(holds(&chain, "/shared/fair/list"), Some(json!("hers")));
    sent(&chain, BO, folder(Some(base))).unwrap();
    assert_eq!(holds(&chain, "/shared/fair/notes"), None);
}

#[test]
fn a_list_says_what_it_leaves_open_and_what_keeps_one_of_its_own() {
    let chain = chain();
    let listed = |path: &str| {
        ToolOp::Write(WriteArgs {
            write: Some(for_accounts(&[])),
            ..text(path, "x")
        })
    };
    let answer = sent(&chain, ADA, listed("/shared/plan/list.md")).unwrap();
    let open = answer["still_open"].as_str().unwrap();
    assert!(open.starts_with("/shared/plan, "), "{answer}");
    assert!(answer["read_by"].is_string(), "{answer}");

    let mut folder = set_list("/shared/plan");
    folder.write = Some(for_accounts(&[BO_S]));
    let answer = sent(&chain, ADA, ToolOp::SetList(folder)).unwrap();
    assert_eq!(
        answer["unchanged"]["paths"],
        json!(["/shared/plan/list.md"]),
        "{answer}"
    );
    let answer = sent(&chain, ADA, listed("/shared/plan/next.md")).unwrap();
    assert_eq!(answer["still_open"], Value::Null, "{answer}");
}

#[test]
fn a_list_is_set_and_taken_away_where_no_program_fills_the_access_role() {
    let unbound = (MockHost::roles().iter())
        .filter(|(role, _)| *role != abi::role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    let chain = chain_with(unbound);
    let mut mine = text("/shared/mine", "mine");
    mine.write = Some(WriteList {
        who: Who::OwnerWritesEveryoneReads,
        ..for_accounts(&[])
    });
    sent(&chain, ADA, ToolOp::Write(mine)).unwrap();
    assert_eq!(
        governs(&chain, "/shared/mine"),
        Some(ownership::Writers::Owner)
    );
    sent(&chain, ADA, ToolOp::SetList(set_list("/shared/mine"))).unwrap();
    assert_eq!(governs(&chain, "/shared/mine"), None);
}
