//! What a question may cost: a grep's page ends by what it opened and sought in, however few bytes
//! that was, and the pages lose and repeat nothing; paths asked together read no folder above them,
//! and those committed together each once; and the newest changes of paths read nothing of what a commit changed
//! beside them.
use super::*;
use crate::objects::{Tree, put_on};
use crate::page::TREE;
use crate::state::{DIFFS, HEAD};

const MANY: usize = 12_000;

fn node(host: &MockHost, path: &str) -> Node {
    let paths = vec![path.to_owned()];
    let Reply::Entries(entries) = ask(host, Query::Entries { paths }).unwrap() else {
        panic!("Entries answers entries")
    };
    match entries.into_iter().flatten().next().unwrap().node {
        NodeRow::File { file, size, exec } => Node::File { file, size, exec },
        other => panic!("{path} is {other:?}"),
    }
}

fn folder(host: &MockHost, entries: BTreeMap<String, Node>) -> Node {
    let held = entries.len() as u64;
    let folder = Tree {
        entries,
        access: BTreeMap::new(),
    };
    let body = abi::encode(&folder);
    let on_its_own_line = body.clone();
    let tree = put_on(&host.exec(ada()), TREE, body, on_its_own_line).unwrap();
    Node::Dir {
        tree,
        entries: held,
    }
}

fn stands_at_many(host: &MockHost, entries: BTreeMap<String, Node>) {
    let ctx = host.exec(ada());
    let mut head = HEAD.get(&ctx).unwrap().unwrap();
    let held = ctx.blob_get(head.root).unwrap();
    let mut root: Tree = abi::decode(&held.body).unwrap();
    root.entries.insert("many".into(), folder(host, entries));
    head.root = put_on(&ctx, TREE, abi::encode(&root), b"root".to_vec()).unwrap();
    HEAD.put(&ctx, &head);
}

fn pages(host: &MockHost, patterns: &[&str], prefix: &str) -> (usize, Vec<(String, u64)>) {
    let mut found = Vec::new();
    let mut page = PageRequest::first(50);
    for read in 1.. {
        let query = Query::GrepAny {
            patterns: patterns.iter().map(|pattern| pattern.to_string()).collect(),
            fold: Fold::Exact,
            prefix: prefix.into(),
            at: None,
            page,
        };
        let Reply::Found { hits, .. } = ask(host, query).unwrap() else {
            panic!("a grep for patterns answers Found")
        };
        found.extend(hits.items.into_iter().map(|hit| (hit.path, hit.line)));
        let Some(next) = hits.next else {
            return (read, found);
        };
        page = PageRequest::resume(Some(next), 50);
    }
    unreachable!()
}

fn hay_and_needle(host: &MockHost) -> (Node, Node) {
    let changes = vec![
        put(host, "/shared/hay", "hay\n"),
        put(host, "/shared/needle", "hay\nneedle\n"),
    ];
    commit(host, ada(), None, changes).unwrap();
    (node(host, "/shared/hay"), node(host, "/shared/needle"))
}

#[test]
fn more_files_than_one_look_opens_are_not_read_at_all_however_small() {
    let host = host();
    let notice = put(&host, "/shared/notice.md", "the shop");
    commit(&host, ada(), None, vec![notice]).unwrap();
    let small = node(&host, "/shared/notice.md");
    let many = (0..MANY).map(|n| (format!("{n:05}.md"), small.clone()));
    stands_at_many(&host, many.collect());
    let asked = Query::LinksInside(store::found::LinksInside {
        texts: vec!["shop".into()],
        limit: 5,
    });
    let Reply::LinksInside(inside) = ask(&host, asked).unwrap() else {
        panic!("LinksInside answers what it read")
    };
    assert!(inside.unread.is_some());
    assert_eq!(inside.found, [store::found::Held::default()]);
}

#[test]
fn a_grep_over_many_small_files_ends_its_page_by_the_files_it_opened() {
    let host = host();
    let (hay, needle) = hay_and_needle(&host);
    let mut files: BTreeMap<String, Node> = (0..MANY)
        .map(|n| (format!("{n:05}"), hay.clone()))
        .collect();
    files.insert("last".into(), needle);
    stands_at_many(&host, files);
    let (read, found) = pages(&host, &["needle"], "/many/");
    assert_eq!(found, [("/many/last".to_owned(), 2)]);
    assert_eq!(read, 2);
}

#[test]
fn a_grep_over_many_folders_ends_its_page_by_the_folders_it_walked() {
    let host = host();
    let (_, needle) = hay_and_needle(&host);
    let empty = folder(&host, BTreeMap::new());
    let last = folder(&host, BTreeMap::from([("file".to_owned(), needle)]));
    let mut folders: BTreeMap<String, Node> = (0..MANY)
        .map(|n| (format!("{n:05}"), empty.clone()))
        .collect();
    folders.insert("last".into(), last);
    stands_at_many(&host, folders);
    let (read, found) = pages(&host, &["needle"], "/many/");
    assert_eq!(found, [("/many/last/file".to_owned(), 2)]);
    assert_eq!(read, 2);
}

#[test]
fn a_grep_of_a_file_of_short_lines_ends_its_page_at_a_line_and_loses_and_repeats_none() {
    let host = host();
    let every = 100_000;
    let short = "\n".repeat(every - 2) + "one\ntwo\n";
    let blocks = 7;
    let text = short.repeat(blocks);
    commit(&host, ada(), None, vec![put(&host, "/shared/a", &text)]).unwrap();
    let expected: Vec<(String, u64)> = (1..=blocks as u64)
        .flat_map(|block| {
            let one = block * every as u64 - 1;
            [one, one, one + 1]
        })
        .map(|line| ("/shared/a".to_owned(), line))
        .collect();
    let (read, found) = pages(&host, &["one", "one\ntwo", "two"], "/shared/");
    assert_eq!(found, expected);
    assert_eq!(read, 2);
}

#[test]
fn paths_asked_together_read_no_folder_above_them() {
    let host = host();
    let paths: Vec<String> = (0..50).map(|n| format!("/shared/deep/{n}")).collect();
    let changes = paths.iter().map(|path| put(&host, path, "x")).collect();
    commit(&host, ada(), None, changes).unwrap();
    host.borrow_mut().work = Default::default();
    let asked = paths.clone();
    let Reply::Entries(entries) = ask(&host, Query::Entries { paths: asked }).unwrap() else {
        panic!("Entries answers entries")
    };
    let stand = entries.into_iter().map(|entry| entry.unwrap().path);
    assert_eq!(stand.collect::<Vec<_>>(), paths);
    let files = paths.len() as u64;
    assert_eq!(host.borrow().work.blob_gets, files);
}

fn blobs_read_to_commit(host: &MockHost, changes: Vec<Change>) -> u64 {
    host.borrow_mut().work = Default::default();
    commit(host, ada(), None, changes).unwrap();
    host.borrow().work.blob_gets
}

#[test]
fn a_commit_reads_each_folder_above_its_paths_once_however_many_they_are() {
    let host = host();
    commit(&host, ada(), None, vec![put(&host, "/shared/deep/a", "x")]).unwrap();
    let link = |n: usize| Change::Symlink {
        path: format!("/shared/deep/{n}"),
        target: "a".into(),
    };
    let folders = 3;
    assert_eq!(blobs_read_to_commit(&host, vec![link(0)]), folders);
    let many = (1..100).map(link).collect();
    assert_eq!(blobs_read_to_commit(&host, many), folders);
    let one_more = vec![put(&host, "/shared/deep/b", "y")];
    assert_eq!(blobs_read_to_commit(&host, one_more), folders);
}

/// The scans of a commit that makes so many files, and of one that then puts others over them.
fn scans_to_commit(files: usize) -> Vec<u64> {
    let host = host();
    let commits = ["first", "second"].map(|text| {
        let put = |n: usize| {
            let path = format!("/shared/runs/9/out/part {}/result of case{n}.txt", n % 20);
            put(&host, &path, &format!("{text} {n}"))
        };
        let changes = (0..files).map(put).collect();
        host.borrow_mut().work = Default::default();
        commit(&host, ada(), head(&host), changes).unwrap();
        host.borrow().work.scans
    });
    commits.to_vec()
}

#[test]
fn a_commit_of_many_files_scans_no_more_than_one_of_a_few() {
    assert_eq!(scans_to_commit(400), scans_to_commit(100));
}

#[test]
fn the_newest_changes_of_paths_read_nothing_of_what_their_commits_changed() {
    let host = host();
    let made = commit(&host, ada(), None, vec![put(&host, "/shared/a", "x")]).unwrap();
    let recorded = DIFFS.key(&1_u64);
    let unread = host.borrow_mut().state.insert(recorded, vec![u8::MAX]);
    assert!(unread.is_some());
    let paths = vec!["/shared/a".to_owned(), "/shared".to_owned()];
    let Reply::LastChanges(ids) = ask(&host, Query::LastChanges { paths }).unwrap() else {
        panic!("LastChanges answers ids")
    };
    assert_eq!(ids, [Some(made), Some(made)]);
}
