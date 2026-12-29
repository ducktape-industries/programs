//! What one commit takes in from files: a file of ten megabytes on a network founded with the default
//! limits, whose bytes are stored once, and of more a refusal in words, in the op's own answer.
use crate::common;
use common::*;
use forge::tool::{CommitArgs, FileArg, ToolOp};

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

fn from_files(path: &str, source: &str) -> Op {
    Op::Tool(ToolOp::Commit(CommitArgs {
        repo: REPO.into(),
        branch: None,
        from: None,
        merge: None,
        files: vec![FileArg {
            path: path.into(),
            content: None,
            source: Some(source.into()),
            executable: None,
            edits: None,
            copy: None,
            blob: None,
        }],
        remove: None,
        message: "Photos of the seedlings".into(),
        base: None,
        snapshot: None,
    }))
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
fn refused_unread(sandbox: &MemorySandbox, op: &Op, said: &[&str]) {
    let refusal = refused(sandbox, OWNER, op);
    assert_eq!(refusal.code, code::CAPACITY, "{refusal:?}");
    for part in said {
        assert!(refusal.message.contains(part), "{}", refusal.message);
    }
    assert!(sandbox.chain.reads().is_empty(), "nothing is read of it");
    let there = ask(sandbox, &Query::Repo { repo: REPO.into() });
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
    refused_unread(&sandbox, &op, &said);
}

#[test]
fn files_that_come_to_too_much_together_go_in_several_commits() {
    let sandbox = with_files();
    for (of, name) in ["ash", "elm", "oak"].iter().enumerate() {
        let path = format!("/shared/photos/{name}.raw");
        keeps(&sandbox, &path, &photo(6, of as u8));
    }

    let said = ["3 files of 18000000 bytes together", "several commits"];
    refused_unread(&sandbox, &from_files("photos", "/shared/photos"), &said);

    for name in ["ash", "elm", "oak"] {
        let source = format!("/shared/photos/{name}.raw");
        act(&sandbox, OWNER, &from_files(name, &source)).unwrap();
        once_read(&sandbox);
    }
    let log = Query::Log {
        repo: REPO.into(),
        from: forge::Revision::Ref(MAIN.into()),
        exclude: None,
        page: PageRequest::first(10),
    };
    match abi::decode(&ask(&sandbox, &log).unwrap()).unwrap() {
        Reply::Log { page, .. } => assert_eq!(page.items.len(), 3),
        other => panic!("{other:?}"),
    }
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
