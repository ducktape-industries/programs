//! What is read at an annotated tag: an object of its own, which its ref points at, and which names a
//! commit or another tag. Every read of files at a commit answers the same at a tag of it.
use crate::common;
use common::*;
use forge::LineRead;

const REPO: &str = "project";

fn tag(store: &mut MemoryObjects, name: &str, (object, kind): (Oid, Kind)) -> Oid {
    let tag = Tag {
        object,
        kind,
        name: name.as_bytes().to_vec(),
        tagger: None,
        message: b"A release\n".to_vec(),
    };
    store.put(Kind::Tag, &tag.serialize()).unwrap()
}

fn holding(store: &MemoryObjects, refs: &[(Oid, &str)]) -> MemorySandbox {
    let sandbox = founded();
    create(&sandbox, REPO, HashKind::Sha1);
    let zero = Hash::Sha1.zero();
    let moves: Vec<(Oid, Oid, &str)> = refs.iter().map(|(at, name)| (zero, *at, *name)).collect();
    let pack = pack_of(store, &all_ids(store));
    push(&sandbox, OWNER, REPO, &moves, &pack).unwrap();
    sandbox
}

fn root_at(at: Oid) -> Query {
    Query::Tree {
        repo: REPO.into(),
        at: at.to_hex(),
        path: Vec::new(),
        page: PageRequest::first(8),
    }
}

fn answered(sandbox: &MemorySandbox, query: &Query) -> Reply {
    abi::decode(&ask(sandbox, query).unwrap()).unwrap()
}

fn folder_at(at: Oid, into: Option<Oid>) -> Query {
    Query::Folder {
        repo: REPO.into(),
        at: at.to_hex(),
        into: into.map(|into| into.to_hex()),
        path: Vec::new(),
        page: PageRequest::first(8),
    }
}

fn files_at(sandbox: &MemorySandbox, at: Oid) -> Vec<String> {
    let lines = Query::Lines {
        reads: vec![LineRead {
            repo: REPO.into(),
            at: at.to_hex(),
            path: b"notes".to_vec(),
            first: 1,
            last: 2,
        }],
        page: PageRequest::first(8),
    };
    let diff = Query::Diff {
        repo: REPO.into(),
        base: None,
        head: at.to_hex(),
        path: None,
        page: PageRequest::first(8),
    };
    let Reply::Lines { page: lines, .. } = answered(sandbox, &lines) else {
        panic!("lines answer lines");
    };
    let Reply::Diff { page: diff, .. } = answered(sandbox, &diff) else {
        panic!("a diff answers a diff");
    };
    vec![
        format!("{:?}", answered(sandbox, &root_at(at))),
        format!("{:?}", answered(sandbox, &folder_at(at, None))),
        format!("{:?}", lines.items[0].1.as_ref().expect("its lines")),
        format!("{:?}", diff.items),
    ]
}

#[test]
fn a_tag_and_a_tag_of_it_are_read_as_the_commit_they_name() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let head = file_commit(&mut store, &[], 1, &[("notes", b"one\ntwo\n")]);
    let release = tag(&mut store, "v1", (head, Kind::Commit));
    let again = tag(&mut store, "v1-signed", (release, Kind::Tag));
    let refs = [
        (head, "refs/heads/main"),
        (release, "refs/tags/v1"),
        (again, "refs/tags/v1-signed"),
    ];
    let sandbox = holding(&store, &refs);
    for tagged in [release, again] {
        assert_eq!(files_at(&sandbox, tagged), files_at(&sandbox, head));
    }
}

#[test]
fn a_folder_merged_from_or_into_a_tag_is_the_one_its_commit_would_leave() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (notes, ours, theirs) = (("notes", &b"one\n"[..]), "ours", "theirs");
    let base = file_commit(&mut store, &[], 1, &[notes]);
    let source = file_commit(&mut store, &[base], 2, &[notes, (ours, b"mine\n")]);
    let target = file_commit(&mut store, &[base], 3, &[notes, (theirs, b"yours\n")]);
    let from = tag(&mut store, "v2", (source, Kind::Commit));
    let onto = tag(&mut store, "v1", (target, Kind::Commit));
    let refs = [
        (target, "refs/heads/main"),
        (source, "refs/heads/next"),
        (from, "refs/tags/v2"),
        (onto, "refs/tags/v1"),
    ];
    let sandbox = holding(&store, &refs);
    let merged = |at, into| answered(&sandbox, &folder_at(at, Some(into)));
    let Reply::Folder { page, .. } = merged(source, target) else {
        panic!("a folder answers its files");
    };
    assert_eq!(page.items.len(), 3, "both sides' files: {page:?}");
    for (at, into) in [(from, target), (source, onto), (from, onto)] {
        assert_eq!(
            format!("{:?}", merged(at, into)),
            format!("{:?}", merged(source, target))
        );
    }
}

#[test]
fn a_tag_of_a_file_has_no_folder_to_read() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let head = file_commit(&mut store, &[], 1, &[("notes", b"one\n")]);
    let notes = blob(&mut store, b"one\n");
    let key = tag(&mut store, "key", (notes, Kind::Blob));
    let refs = [(head, "refs/heads/main"), (key, "refs/tags/key")];
    let sandbox = holding(&store, &refs);
    let refused = ask(&sandbox, &root_at(key)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{refused}");
}
