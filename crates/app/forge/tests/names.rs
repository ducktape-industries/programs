//! The reads that answer text: refs by a prefix of their names, and a diff's files with their
//! counts and no hunks.
use crate::common;
use common::*;
use forge::{Content, FileStatus, RefName};

fn seeded() -> (MemorySandbox, Oid, Oid) {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("a", b"1\n2\n3\n"), ("old", b"x\n")]);
    let files: &[(&str, &[u8])] = &[("a", b"1\ntwo\n3\nfour\n"), ("new", b"n\n")];
    let next = file_commit(&mut store, &[root], 2, files);
    let sandbox = founded();
    create(&sandbox, "project", HashKind::Sha1);
    let zero = Hash::Sha1.zero();
    let refs = [
        (zero, root, "refs/heads/main"),
        (zero, next, "refs/heads/j-1/a"),
        (zero, next, "refs/heads/j-1/b"),
        (zero, root, "refs/heads/j-10"),
    ];
    let pack = pack_of(&store, &all_ids(&store));
    push(&sandbox, OWNER, "project", &refs, &pack).unwrap();
    (sandbox, root, next)
}

fn ref_names(sandbox: &MemorySandbox, prefix: &str, page: PageRequest) -> (Vec<RefName>, bool) {
    let query = Query::RefNames {
        repo: "project".into(),
        prefix: prefix.into(),
        page,
    };
    let reply: Reply = abi::decode(&ask(sandbox, &query).unwrap()).unwrap();
    let Reply::RefNames { page, .. } = reply else {
        panic!("{reply:?}");
    };
    (page.items, page.next.is_some())
}

fn names(refs: &[RefName]) -> Vec<&str> {
    refs.iter().map(|named| named.name.as_str()).collect()
}

#[test]
fn ref_names_answers_the_refs_a_prefix_starts_in_name_order_and_pages() {
    let (sandbox, root, next) = seeded();
    let (all, more) = ref_names(&sandbox, "", PageRequest::first(10));
    assert!(!more);
    assert_eq!(
        names(&all),
        [
            "refs/heads/j-1/a",
            "refs/heads/j-1/b",
            "refs/heads/j-10",
            "refs/heads/main"
        ]
    );
    let (ours, _) = ref_names(&sandbox, "refs/heads/j-1/", PageRequest::first(10));
    assert_eq!(names(&ours), ["refs/heads/j-1/a", "refs/heads/j-1/b"]);
    assert_eq!(ours[0].target, next.to_hex());
    let (both, _) = ref_names(&sandbox, "refs/heads/j-1", PageRequest::first(10));
    assert_eq!(
        names(&both),
        ["refs/heads/j-1/a", "refs/heads/j-1/b", "refs/heads/j-10"]
    );
    let (main, _) = ref_names(&sandbox, "refs/heads/main", PageRequest::first(10));
    assert_eq!(
        main,
        [RefName {
            name: "refs/heads/main".into(),
            target: root.to_hex()
        }]
    );
    assert!(
        ref_names(&sandbox, "refs/tags/", PageRequest::first(10))
            .0
            .is_empty()
    );

    let query = Query::RefNames {
        repo: "project".into(),
        prefix: "refs/heads/j-1".into(),
        page: PageRequest::first(2),
    };
    let reply: Reply = abi::decode(&ask(&sandbox, &query).unwrap()).unwrap();
    let Reply::RefNames { page, .. } = reply else {
        panic!("{reply:?}");
    };
    assert_eq!(names(&page.items), ["refs/heads/j-1/a", "refs/heads/j-1/b"]);
    let rest = PageRequest::resume(page.next, 2);
    let (last, more) = ref_names(&sandbox, "refs/heads/j-1", rest);
    assert_eq!((names(&last), more), (vec!["refs/heads/j-10"], false));
}

#[test]
fn diff_stat_is_diffs_files_and_counts_without_hunks() {
    let (sandbox, root, next) = seeded();
    let diff = Query::Diff {
        repo: "project".into(),
        base: Some(root.to_hex()),
        head: next.to_hex(),
        path: None,
        page: PageRequest::first(10),
    };
    let stat = Query::DiffStat {
        repo: "project".into(),
        base: Some(root.to_hex()),
        head: next.to_hex(),
        page: PageRequest::first(10),
    };
    let Reply::Diff {
        total_files, page, ..
    } = abi::decode(&ask(&sandbox, &diff).unwrap()).unwrap()
    else {
        panic!("a diff answers Diff");
    };
    let Reply::DiffStat {
        total_files: counted,
        page: stats,
        head,
        ..
    } = abi::decode(&ask(&sandbox, &stat).unwrap()).unwrap()
    else {
        panic!("a diff stat answers DiffStat");
    };
    assert_eq!((counted, total_files, head), (3, 3, next.to_hex()));
    let read: Vec<(&str, FileStatus, u64, u64)> = stats
        .items
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.status,
                file.additions,
                file.deletions,
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            ("a", FileStatus::Modified, 2, 1),
            ("new", FileStatus::Added, 1, 0),
            ("old", FileStatus::Deleted, 0, 1)
        ]
    );
    for (file, full) in stats.items.iter().zip(&page.items) {
        assert_eq!(file.content, Content::Text);
        assert_eq!(
            (file.additions, file.deletions, file.old_size, file.new_size),
            (full.additions, full.deletions, full.old_size, full.new_size)
        );
    }
}

#[test]
fn ref_names_agrees_with_refs() {
    let (sandbox, _, _) = seeded();
    let (all, _) = ref_names(&sandbox, "", PageRequest::first(10));
    let named: BTreeMap<String, String> = all
        .into_iter()
        .map(|named| (named.name, named.target))
        .collect();
    assert_eq!(named, refs_of(&sandbox, "project"));
}

fn refs_after(sandbox: &MemorySandbox, after: Option<&str>, limit: u64) -> (Vec<RefName>, bool) {
    let query = Query::RefsAfter {
        repo: "project".into(),
        after: after.map(str::to_owned),
        limit,
    };
    let reply: Reply = abi::decode(&ask(sandbox, &query).unwrap()).unwrap();
    let Reply::RefsAfter { refs, more, .. } = reply else {
        panic!("{reply:?}");
    };
    (refs, more)
}

#[test]
fn refs_after_resumes_after_a_ref_name_across_forges_writes() {
    let (sandbox, root, _) = seeded();
    let (first, more) = refs_after(&sandbox, None, 2);
    assert_eq!(
        (names(&first), more),
        (vec!["refs/heads/j-1/a", "refs/heads/j-1/b"], true)
    );
    let zero = Hash::Sha1.zero();
    push(
        &sandbox,
        OWNER,
        "project",
        &[(zero, root, "refs/heads/j-2")],
        &[],
    )
    .unwrap();
    let (rest, more) = refs_after(&sandbox, Some("refs/heads/j-1/b"), 10);
    assert_eq!(
        (names(&rest), more),
        (
            vec!["refs/heads/j-10", "refs/heads/j-2", "refs/heads/main"],
            false
        )
    );
    assert_eq!(rest[1].target, root.to_hex());
    let (none, more) = refs_after(&sandbox, Some("refs/heads/main"), 10);
    assert!(none.is_empty());
    assert!(!more);
}

#[test]
fn refs_are_listed_under_a_prefix_and_read_by_their_whole_names_as_bytes() {
    let (sandbox, root, next) = seeded();
    let under = |after, limit| {
        let query = Query::RefsUnder {
            repo: "project".into(),
            prefix: b"refs/heads/j-1".to_vec(),
            page: PageRequest::resume(after, limit),
        };
        match abi::decode(&ask(&sandbox, &query).unwrap()).unwrap() {
            Reply::RefsUnder(page) => page,
            other => panic!("{other:?}"),
        }
    };
    let first = under(None, 2);
    let last = under(first.next.clone(), 2);
    let named = first.items.iter().chain(&last.items);
    let named: Vec<&[u8]> = named.map(|info| info.name.as_slice()).collect();
    assert_eq!(
        named,
        [
            &b"refs/heads/j-1/a"[..],
            b"refs/heads/j-1/b",
            b"refs/heads/j-10"
        ]
    );
    assert_eq!(last.next, None);
    let back = |after, limit| {
        let query = Query::RefsBack {
            repo: "project".into(),
            prefix: b"refs/heads/j-1".to_vec(),
            page: PageRequest::resume(after, limit),
        };
        match abi::decode(&ask(&sandbox, &query).unwrap()).unwrap() {
            Reply::RefsUnder(page) => page,
            other => panic!("{other:?}"),
        }
    };
    let newest = back(None, 1);
    assert_eq!(newest.items[0].name, b"refs/heads/j-10");
    let rest = back(newest.next.clone(), 2);
    let named: Vec<&[u8]> = rest.items.iter().map(|info| info.name.as_slice()).collect();
    assert_eq!(named, [&b"refs/heads/j-1/b"[..], b"refs/heads/j-1/a"]);
    assert_eq!(rest.next, None);

    let asked = ["refs/heads/main", "refs/heads/j", "refs/heads/j-1/b"];
    let query = Query::RefsNamed {
        repo: "project".into(),
        names: asked.map(|name| name.as_bytes().to_vec()).to_vec(),
    };
    let Reply::RefsNamed(found) = abi::decode(&ask(&sandbox, &query).unwrap()).unwrap() else {
        panic!("the refs named")
    };
    let found: Vec<(&[u8], &str)> = found
        .iter()
        .map(|info| (info.name.as_slice(), info.target.as_str()))
        .collect();
    let (root, next) = (root.to_hex(), next.to_hex());
    assert_eq!(
        found,
        [
            (&b"refs/heads/main"[..], root.as_str()),
            (b"refs/heads/j-1/b", next.as_str())
        ]
    );
}
