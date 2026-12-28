//! The files of one folder, at a commit and as a merge would leave them.
use crate::common;
use common::*;

use abi::open::Open;
use forge::{FileRead, FolderFile};

const REPO: &str = "project";
const FOLDER: &[u8] = b".forge/workflows";

fn narrow() -> Bounds {
    Bounds {
        blob_bytes: 1 << 10,
        ..bounds()
    }
}

fn directory(store: &mut MemoryObjects, entries: &[(&str, Mode, Oid)]) -> Oid {
    let entries = entries
        .iter()
        .map(|(name, mode, id)| TreeEntry {
            mode: *mode,
            name: name.as_bytes().to_vec(),
            id: *id,
        })
        .collect();
    store
        .put(Kind::Tree, &Tree { entries }.serialize())
        .unwrap()
}

fn holding(store: &mut MemoryObjects, parents: &[Oid], time: i64, files: &[(&str, &[u8])]) -> Oid {
    let files: Vec<(&str, Mode, Oid)> = files
        .iter()
        .map(|(name, content)| (*name, Mode::Regular, blob(store, content)))
        .collect();
    let mut root = Vec::new();
    if !files.is_empty() {
        let folder = directory(store, &files);
        let outer = directory(store, &[("workflows", Mode::Directory, folder)]);
        root.push((".forge", Mode::Directory, outer));
    }
    root.push(("README.md", Mode::Regular, blob(store, b"# Project\n")));
    let tree = directory(store, &root);
    commit(store, tree, parents, time, "step")
}

fn pushed(store: &MemoryObjects, commits: &[Oid]) -> MemorySandbox {
    let sandbox = MemorySandbox::default();
    sandbox.chain.init(forge::PROGRAM, &narrow()).unwrap();
    create(&sandbox, REPO, HashKind::Sha1);
    let zero = Hash::Sha1.zero();
    let names: Vec<String> = (0..commits.len())
        .map(|n| format!("refs/heads/b{n}"))
        .collect();
    let refs: Vec<(Oid, Oid, &str)> = commits
        .iter()
        .zip(&names)
        .map(|(commit, name)| (zero, *commit, name.as_str()))
        .collect();
    let pack = pack_of(store, &all_ids(store));
    push(&sandbox, OWNER, REPO, &refs, &pack).unwrap();
    sandbox
}

fn page(
    sandbox: &MemorySandbox,
    at: Oid,
    into: Option<Oid>,
    path: &[u8],
    page: PageRequest,
) -> Result<store::PageResponse<Open<FolderFile>>, program::Error> {
    let query = Query::Folder {
        repo: REPO.into(),
        at: at.to_hex(),
        into: into.map(|into| into.to_hex()),
        path: path.to_vec(),
        page,
    };
    match abi::decode(&ask(sandbox, &query)?).unwrap() {
        Reply::Folder { page, .. } => Ok(page),
        other => panic!("{other:?}"),
    }
}

fn folder(sandbox: &MemorySandbox, at: Oid, into: Option<Oid>) -> Vec<(String, FileRead)> {
    let files = page(sandbox, at, into, FOLDER, PageRequest::default()).unwrap();
    assert_eq!(files.next, None);
    files
        .items
        .into_iter()
        .map(|file| {
            let FolderFile { name, read } = file.read().unwrap();
            (String::from_utf8(name).unwrap(), read.read().unwrap())
        })
        .collect()
}

fn text(name: &str, content: &str) -> (String, FileRead) {
    (name.into(), FileRead::Text(content.into()))
}

#[test]
fn a_folder_answers_its_own_files_with_their_text_and_nothing_below_or_beside_it() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let a = blob(&mut store, b"a\n");
    let raw = blob(&mut store, &[0, 159, 146, 150]);
    let long = blob(&mut store, &vec![b'x'; narrow().blob_bytes as usize + 1]);
    let link = blob(&mut store, b"a.toml");
    let below = directory(&mut store, &[("deep.toml", Mode::Regular, a)]);
    let workflows = directory(
        &mut store,
        &[
            ("a.toml", Mode::Regular, a),
            ("link.toml", Mode::Symlink, link),
            ("long.toml", Mode::Regular, long),
            ("raw.toml", Mode::Executable, raw),
            ("shared", Mode::Directory, below),
        ],
    );
    let dot_forge = directory(&mut store, &[("workflows", Mode::Directory, workflows)]);
    let root = directory(
        &mut store,
        &[
            (".forge", Mode::Directory, dot_forge),
            ("beside.toml", Mode::Regular, a),
        ],
    );
    let tip = commit(&mut store, root, &[], 1, "step");
    let sandbox = pushed(&store, &[tip]);

    let size = narrow().blob_bytes + 1;
    assert_eq!(
        folder(&sandbox, tip, None),
        [
            text("a.toml", "a\n"),
            ("long.toml".into(), FileRead::Oversize { size }),
            ("raw.toml".into(), FileRead::Binary),
        ]
    );
}

#[test]
fn a_folder_pages_by_name() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = holding(&mut store, &[], 1, &[("a", b"1"), ("b", b"2"), ("c", b"3")]);
    let sandbox = pushed(&store, &[tip]);
    let mut after = None;
    let mut names = Vec::new();
    loop {
        let files = page(&sandbox, tip, None, FOLDER, PageRequest::resume(after, 2)).unwrap();
        assert!(files.items.len() <= 2);
        names.extend(files.items.iter().map(|file| file.read().unwrap().name));
        after = files.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(names, [b"a", b"b", b"c"]);
}

#[test]
fn a_folder_that_is_not_there_has_no_files_and_a_commit_that_is_not_is_refused() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = holding(&mut store, &[], 1, &[]);
    let sandbox = pushed(&store, &[tip]);
    assert_eq!(folder(&sandbox, tip, None), []);
    let nowhere = Oid::Sha1([7; 20]);
    page(&sandbox, nowhere, None, FOLDER, PageRequest::default()).unwrap_err();
}

#[test]
fn a_merge_leaves_each_sides_own_edits_and_says_which_file_does_not_merge() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = holding(
        &mut store,
        &[],
        1,
        &[
            ("both", b"1\n2\n3\n4\n5\n"),
            ("clash", b"base\n"),
            ("dropped", b"old\n"),
            ("kept", b"same\n"),
        ],
    );
    let target = holding(
        &mut store,
        &[base],
        2,
        &[
            ("both", b"one\n2\n3\n4\n5\n"),
            ("clash", b"theirs\n"),
            ("kept", b"same\n"),
            ("theirs", b"new\n"),
        ],
    );
    let change = holding(
        &mut store,
        &[base],
        3,
        &[
            ("both", b"1\n2\n3\n4\nfive\n"),
            ("clash", b"ours\n"),
            ("dropped", b"old\n"),
            ("kept", b"same\n"),
            ("ours", b"new\n"),
        ],
    );
    let sandbox = pushed(&store, &[base, target, change]);
    assert_eq!(
        folder(&sandbox, change, Some(target)),
        [
            text("both", "one\n2\n3\n4\nfive\n"),
            ("clash".into(), FileRead::Unmerged),
            text("kept", "same\n"),
            text("ours", "new\n"),
            text("theirs", "new\n"),
        ]
    );
}

#[test]
fn a_change_that_left_the_folder_alone_reads_its_targets_files() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = holding(&mut store, &[], 1, &[("ci", b"old\n")]);
    let target = holding(
        &mut store,
        &[base],
        2,
        &[("ci", b"new\n"), ("more", b"m\n")],
    );
    let untouched = holding(&mut store, &[base], 3, &[("ci", b"old\n")]);
    let sandbox = pushed(&store, &[base, target, untouched]);
    assert_eq!(
        folder(&sandbox, untouched, Some(target)),
        [text("ci", "new\n"), text("more", "m\n")]
    );
    assert_eq!(folder(&sandbox, untouched, None), [text("ci", "old\n")]);
}

#[test]
fn a_change_with_more_commits_than_a_folder_has_reads_merges_with_its_target() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = holding(
        &mut store,
        &[],
        1,
        &[("ours", b"old\n"), ("theirs", b"old\n")],
    );
    let target = holding(
        &mut store,
        &[base],
        2,
        &[("ours", b"old\n"), ("theirs", b"new\n")],
    );
    let mut change = base;
    for step in 0..narrow().tree_walk as i64 {
        change = holding(
            &mut store,
            &[change],
            3 + step,
            &[("ours", b"new\n"), ("theirs", b"old\n")],
        );
    }
    let sandbox = pushed(&store, &[base, target, change]);
    assert_eq!(
        folder(&sandbox, change, Some(target)),
        [text("ours", "new\n"), text("theirs", "new\n")]
    );
}
