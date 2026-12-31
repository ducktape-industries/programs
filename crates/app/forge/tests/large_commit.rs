//! What one commit takes in from files: a file of ten megabytes on a network founded with the default
//! limits, whose bytes are stored once, and of more a refusal in words, in the op's own answer, as is
//! whatever else can be refused before the files are read.
use crate::common;
use common::*;
use forge::tool::{CommitArgs, FileArg, ToolOp};
use text_reads::edits::EditArg;

const REPO: &str = "seedlings";
const MAIN: &str = "refs/heads/main";
const MEGABYTE: usize = 1_000_000;

fn with_files() -> MemorySandbox {
    let mut sandbox = MemorySandbox::as_founded_networks_are(MockHost::roles());
    sandbox.chain.seat::<files::Files>(files::PROGRAM);
    let bounds = Bounds {
        max_object_size: 256 << 20,
        ..bounds()
    };
    sandbox.chain.init(forge::PROGRAM, &bounds).unwrap();
    sandbox
}

fn photo(megabytes: usize, of: u8) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..megabytes * MEGABYTE)
        .map(|at| (at % 251) as u8)
        .collect();
    bytes[0] = of;
    bytes
}

fn keeps(sandbox: &MemorySandbox, path: &str, bytes: &[u8]) {
    let chunks = bytes.chunks(files::CHUNK_SIZE as usize);
    let head = match sandbox.chain.query(files::PROGRAM, &files::Query::Head) {
        Ok(files::Reply::Head(head)) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let put = files::Op::Commit {
        base: head,
        message: "Photos".into(),
        changes: vec![files::Change::Put {
            path: path.into(),
            exec: false,
            meta: BTreeMap::new(),
            content: files::Content::Chunks {
                size: bytes.len() as u64,
                chunks: chunks
                    .map(|chunk| held_blob(sandbox, files::CHUNK, chunk))
                    .collect(),
            },
        }],
    };
    let signed = Origin::Signed(OWNER.to_vec());
    (sandbox.chain.submit(signed, files::PROGRAM, &put)).unwrap();
}

fn file(path: &str) -> FileArg {
    FileArg {
        path: path.into(),
        content: None,
        source: None,
        executable: None,
        edits: None,
        copy: None,
        blob: None,
    }
}

fn sourced(path: &str, source: &str) -> FileArg {
    FileArg {
        source: Some(source.into()),
        ..file(path)
    }
}

fn written(path: &str, content: &str) -> FileArg {
    FileArg {
        content: Some(content.into()),
        ..file(path)
    }
}

fn of(files: Vec<FileArg>) -> CommitArgs {
    CommitArgs {
        repo: REPO.into(),
        branch: None,
        from: None,
        merge: None,
        files,
        remove: None,
        message: "Photos of the seedlings".into(),
        base: None,
        snapshot: None,
    }
}

fn commit(args: CommitArgs) -> Op {
    Op::Tool(ToolOp::Commit(args))
}

fn from_files(path: &str, source: &str) -> Op {
    commit(of(vec![sourced(path, source)]))
}

fn head(sandbox: &MemorySandbox) -> String {
    refs_of(sandbox, REPO)[MAIN].clone()
}

fn commits(sandbox: &MemorySandbox) -> usize {
    let log = Query::Log {
        repo: REPO.into(),
        from: forge::Revision::Ref(MAIN.into()),
        exclude: None,
        page: PageRequest::first(10),
    };
    match abi::decode(&ask(sandbox, &log).unwrap()).unwrap() {
        Reply::Log { page, .. } => page.items.len(),
        other => panic!("{other:?}"),
    }
}

fn once_read(sandbox: &MemorySandbox) {
    while !sandbox.chain.reads().is_empty() {
        sandbox.chain.answer_reads().unwrap();
    }
    assert_eq!(sandbox.chain.frames(), 0);
}

fn stored_bytes(sandbox: &MemorySandbox) -> usize {
    sandbox.forge.borrow().puts.iter().map(Vec::len).sum()
}

#[track_caller]
fn refused_unread(sandbox: &MemorySandbox, actor: &[u8], op: &Op, said: &[&str]) {
    let refusal = refused(sandbox, actor, op);
    for part in said {
        assert!(refusal.message.contains(part), "{}", refusal.message);
    }
    assert!(sandbox.chain.reads().is_empty(), "nothing is read of it");
}

#[track_caller]
fn too_much(sandbox: &MemorySandbox, op: &Op, said: &[&str]) {
    refused_unread(sandbox, OWNER, op, said);
    assert_eq!(refused(sandbox, OWNER, op).code, code::CAPACITY);
    is_not_there(sandbox, REPO);
}

#[track_caller]
fn is_not_there(sandbox: &MemorySandbox, repo: &str) {
    let there = ask(sandbox, &Query::Repo { repo: repo.into() });
    assert_eq!(there.unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn a_file_of_ten_megabytes_lands_and_its_bytes_are_stored_once() {
    let sandbox = with_files();
    let bytes = photo(10, 0);
    keeps(&sandbox, "/shared/rows.raw", &bytes);

    act(&sandbox, OWNER, &from_files("rows.raw", "/shared/rows.raw")).unwrap();
    let before = stored_bytes(&sandbox);
    once_read(&sandbox);

    assert!(refs_of(&sandbox, REPO).contains_key(MAIN));
    let blob = gitcore::oid_of(Hash::Sha1, Kind::Blob, &bytes).unwrap();
    assert!(holds(&sandbox, blob));
    let stored = stored_bytes(&sandbox) - before;
    assert!(stored < bytes.len() + MEGABYTE, "{stored} bytes");
}

#[test]
fn every_part_of_every_file_is_asked_at_once_and_opened_once_the_last_is_in() {
    let sandbox = with_files();
    let longer_than_a_part = photo(9, 0);
    keeps(&sandbox, "/shared/photos/long.raw", &longer_than_a_part);
    keeps(&sandbox, "/shared/photos/short.raw", &photo(1, 1));
    act(&sandbox, OWNER, &from_files("photos", "/shared/photos")).unwrap();

    let opened = || sandbox.forge.borrow().work.blob_gets;
    let is_answered = |id| {
        sandbox.chain.answer_read(id).unwrap();
        sandbox.chain.ready_read(id).unwrap();
    };
    let before = opened();
    let mut asked = sandbox.chain.reads();
    assert_eq!(asked.len(), 3);
    let (last, _) = asked.remove(1);
    asked.into_iter().for_each(|(id, _)| is_answered(id));
    assert_eq!(opened(), before);

    is_answered(last);
    assert_eq!(sandbox.chain.frames(), 0);
    let blob = gitcore::oid_of(Hash::Sha1, Kind::Blob, &longer_than_a_part).unwrap();
    assert!(holds(&sandbox, blob));
}

#[test]
fn a_file_no_run_holds_is_refused_in_the_ops_own_answer_and_leaves_no_repository() {
    let sandbox = with_files();
    keeps(&sandbox, "/shared/rows.raw", &photo(20, 0));

    let said = [
        "rows.raw is 20000000 bytes",
        "2000000000 fuel",
        "nothing was written",
        "Keep a file this large in files",
    ];
    let op = from_files("rows.raw", "/shared/rows.raw");
    too_much(&sandbox, &op, &said);
}

#[test]
fn what_the_bytes_of_a_file_dont_decide_is_refused_before_it_is_read() {
    let sandbox = with_files();
    keeps(&sandbox, "/shared/rows.raw", &photo(1, 0));
    let rows = || sourced("rows.raw", "/shared/rows.raw");
    let first = of(vec![written("README.md", "teh team\n")]);
    act(&sandbox, OWNER, &commit(first)).unwrap();
    let start = head(&sandbox);
    let aside = CommitArgs {
        branch: Some("aside".into()),
        ..of(vec![written("README.md", "our team\n")])
    };
    act(&sandbox, OWNER, &commit(aside)).unwrap();
    let second = of(vec![written("README.md", "the team\n")]);
    act(&sandbox, OWNER, &commit(second)).unwrap();

    let refuses = |args: CommitArgs, said: &str| {
        refused_unread(&sandbox, OWNER, &commit(args), &[said]);
    };
    let from_a_stranger = commit(of(vec![rows()]));
    refused_unread(&sandbox, STRANGER, &from_a_stranger, &["may not push"]);
    let on_an_older_commit = CommitArgs {
        base: Some(start),
        ..of(vec![rows()])
    };
    refuses(on_an_older_commit, "read it again and commit on top");
    let of_words_not_there = FileArg {
        edits: Some(vec![EditArg {
            replace: Some("teh".into()),
            with: Some("the".into()),
            after: None,
            before: None,
            insert: None,
            append: None,
        }]),
        ..file("README.md")
    };
    refuses(of(vec![rows(), of_words_not_there]), "README.md");
    refuses(of(vec![rows(), written("rows.raw", "")]), "written twice");
    let what_is_not_there = CommitArgs {
        remove: Some(vec!["gone.md".into()]),
        ..of(vec![rows()])
    };
    refuses(what_is_not_there, "there is no gone.md to remove");
    let what_clashes = CommitArgs {
        merge: Some("aside".into()),
        ..of(vec![rows()])
    };
    refuses(what_clashes, "unresolved conflicts");
    let under_a_branch = CommitArgs {
        branch: Some("aside/photos".into()),
        ..of(vec![rows()])
    };
    refuses(under_a_branch, "refs/heads/aside");
    let of_nothing_held = CommitArgs {
        repo: "garden".into(),
        from: Some("9f2c1e7ab04d5c36e8f1027a6b3d9c4e5f60718a".into()),
        ..of(vec![rows()])
    };
    refuses(of_nothing_held, "9f2c1e7ab04d5c36e8f1027a6b3d9c4e5f60718a");
    is_not_there(&sandbox, "garden");

    let asks_a_review = Op::RequireReview {
        repo: REPO.into(),
        required: true,
    };
    act(&sandbox, OWNER, &asks_a_review).unwrap();
    refuses(of(vec![rows()]), "protected branch");
}

#[test]
fn a_branch_that_moves_while_files_are_read_is_judged_as_it_stands_when_they_are_in() {
    let sandbox = with_files();
    keeps(&sandbox, "/shared/rows.raw", &photo(1, 0));
    let readme = |text: &str| commit(of(vec![written("README.md", text)]));
    act(&sandbox, OWNER, &readme("teh team\n")).unwrap();

    let on_this_commit_alone = CommitArgs {
        base: Some(head(&sandbox)),
        ..of(vec![sourced("rows.raw", "/shared/rows.raw")])
    };
    act(&sandbox, OWNER, &commit(on_this_commit_alone)).unwrap();
    act(&sandbox, OWNER, &readme("the team\n")).unwrap();
    let moved = head(&sandbox);
    once_read(&sandbox);
    assert_eq!(head(&sandbox), moved);

    act(&sandbox, OWNER, &from_files("rows.raw", "/shared/rows.raw")).unwrap();
    act(&sandbox, OWNER, &readme("our team\n")).unwrap();
    once_read(&sandbox);
    assert_eq!(commits(&sandbox), 4);
}

#[test]
fn files_that_come_to_too_much_together_go_in_several_commits() {
    let sandbox = with_files();
    for (of, name) in ["ash", "elm", "oak"].iter().enumerate() {
        let path = format!("/shared/photos/{name}.raw");
        keeps(&sandbox, &path, &photo(6, of as u8));
    }

    let said = ["3 files of 18000000 bytes together", "several commits"];
    too_much(&sandbox, &from_files("photos", "/shared/photos"), &said);

    for name in ["ash", "elm", "oak"] {
        let source = format!("/shared/photos/{name}.raw");
        act(&sandbox, OWNER, &from_files(name, &source)).unwrap();
        once_read(&sandbox);
    }
    assert_eq!(commits(&sandbox), 3);
}

#[test]
fn a_network_that_sets_no_limits_takes_a_file_of_any_size() {
    let sandbox = with_files();
    sandbox.limit_runs_to(None);
    keeps(&sandbox, "/shared/rows.raw", &photo(20, 0));

    act(&sandbox, OWNER, &from_files("rows.raw", "/shared/rows.raw")).unwrap();
    once_read(&sandbox);

    assert!(refs_of(&sandbox, REPO).contains_key(MAIN));
}
