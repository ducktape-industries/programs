//! A folder of tens of thousands costs what one of a few hundred does: to put a file in it, to read,
//! list, find or seek in one, whatever stands beside it; and it is moved, let go of and put back on
//! its lines page by page.
use super::*;
use crate::letting_go::LET_GO_A_CALL;
use crate::objects::{Access, Tree, put_on};
use crate::page::TREE;
use crate::state::{FOLDERS, HEAD, STANDS};
use crate::tables::{FolderNow, Stands};

const FOLDER: &str = "/shared/many";
const PICTURE: &str = "/shared/picture.png";

fn name(n: usize) -> String {
    format!("{n:06}.png")
}

fn at(n: usize) -> String {
    format!("{FOLDER}/{}", name(n))
}

fn in_one_blob(files: usize) -> MockHost {
    let host = host();
    let same = [PICTURE, &at(0)].map(|path| put(&host, path, "a picture"));
    commit(&host, ada(), None, same.into()).unwrap();
    let ctx = host.exec(ada());
    let mut head = HEAD.get(&ctx).unwrap().unwrap();
    let tree = |id: &BlobId| abi::decode::<Tree>(&ctx.blob_get(*id).unwrap().body).unwrap();
    let mut root = tree(&head.root);
    let Some(Node::Dir { tree: shared, .. }) = root.entries.get("shared").cloned() else {
        panic!("no /shared")
    };
    let mut shared = tree(&shared);
    let Some(Node::Dir { tree: many, .. }) = shared.entries.get("many").cloned() else {
        panic!("no {FOLDER}")
    };
    let mut many = tree(&many);
    let picture = many.entries[&name(0)].clone();
    let made = Access {
        creator: Some(1),
        write: None,
    };
    many.entries = (0..files).map(|n| (name(n), picture.clone())).collect();
    many.access = (0..files).map(|n| (name(n), made.clone())).collect();
    let lines = |path: &[&str]| {
        let path: Vec<String> = path.iter().map(|name| name.to_string()).collect();
        crate::lines::own(&crate::lines::of(&ctx, &path).unwrap())
    };
    let held = |tree: &Tree, line: Vec<u8>| Node::Dir {
        tree: put_on(&ctx, TREE, abi::encode(tree), line).unwrap(),
        entries: tree.entries.len() as u64,
    };
    let stands = |path: &str, folder: &Node| {
        let Node::Dir { tree, entries } = *folder else {
            unreachable!()
        };
        FOLDERS.put(&ctx, &path.to_owned(), &FolderNow { tree, entries });
    };
    let folder = held(&many, lines(&["shared", "many"]));
    stands(FOLDER, &folder);
    shared.entries.insert("many".into(), folder);
    let folder = held(&shared, lines(&["shared"]));
    stands("/shared", &folder);
    root.entries.insert("shared".into(), folder);
    let file = Stands {
        since: head.seq,
        is: picture.into(),
        creator: Some(1),
    };
    (0..files).for_each(|n| STANDS.put(&ctx, &at(n), &file));
    let Node::Dir { tree: root, .. } = held(&root, lines(&[])) else {
        unreachable!()
    };
    head.root = root;
    HEAD.put(&ctx, &head);
    host
}

fn bytes_read_and_put<T>(host: &MockHost, act: impl FnOnce() -> T) -> (u64, usize) {
    let before: Vec<BlobId> = host.borrow().blobs.keys().copied().collect();
    host.borrow_mut().work = Default::default();
    act();
    let state = host.borrow();
    let put = state.blobs.iter().filter(|(id, _)| !before.contains(id));
    let put = put.map(|(_, blob)| blob.body.len()).sum();
    (state.work.blob_piece_bytes, put)
}

fn asks() -> Vec<(&'static str, Query)> {
    let path = || FOLDER.to_owned();
    let page = || PageRequest::first(20);
    vec![
        (
            "reads a file",
            Query::Read {
                path: at(77),
                at: None,
                offset: 0,
                len: 100,
            },
        ),
        (
            "lists it",
            Query::List {
                path: path(),
                at: None,
                page: page(),
            },
        ),
        (
            "lists it by name",
            Query::Folder {
                path: path(),
                page: page(),
            },
        ),
        (
            "lists it with its folders first",
            Query::Listing {
                path: path(),
                page: page(),
            },
        ),
        (
            "finds by the start of a name",
            Query::Find {
                prefix: format!("{FOLDER}/00007"),
                at: None,
                page: page(),
            },
        ),
        (
            "seeks in one file",
            Query::GrepFiles {
                patterns: vec!["picture".into()],
                fold: Fold::Exact,
                prefix: at(77),
                at: None,
                count: false,
                page: page(),
            },
        ),
    ]
}

#[test]
fn a_folder_of_tens_of_thousands_costs_no_more_than_pages_of_it() {
    let host = in_one_blob(40_000);
    let puts = |n: usize| {
        let change = vec![put(&host, &at(n), "one more")];
        bytes_read_and_put(&host, || commit(&host, ada(), head(&host), change).unwrap())
    };
    puts(100_000);
    let three_pages = 3 * crate::page::FULL;
    for n in [100_001, 20_000, 0, 5] {
        let (read, put) = puts(n);
        assert!(read < 2 * three_pages as u64, "read {read} to put {n}");
        assert!(put < three_pages, "wrote {put} to put {n}");
    }
    for (what, query) in asks() {
        let (read, _) = bytes_read_and_put(&host, || ask(&host, query).unwrap());
        assert!(read < three_pages as u64, "read {read}: {what}");
    }
}

#[test]
fn a_find_goes_through_a_wide_folder_and_reads_each_page_of_it_about_once() {
    let host = in_one_blob(3_000);
    commit(&host, ada(), None, vec![put(&host, &at(3_000), "x")]).unwrap();
    let mut found = Vec::new();
    let mut page = PageRequest::first(100);
    let (read, _) = bytes_read_and_put(&host, || {
        loop {
            let query = Query::Find {
                prefix: "/shared/".into(),
                at: None,
                page: page.clone(),
            };
            let Reply::Listing { entries, .. } = ask(&host, query).unwrap() else {
                panic!("not a listing")
            };
            found.extend(entries.items.into_iter().map(|entry| entry.path));
            let Some(next) = entries.next else {
                return;
            };
            page = PageRequest::resume(Some(next), 100);
        }
    });
    let every = std::iter::once(FOLDER.to_owned())
        .chain((0..=3_000).map(at))
        .chain([PICTURE.to_owned()]);
    assert_eq!(found, every.collect::<Vec<_>>());
    let folder = 3_001 * 80;
    assert!(read < 6 * folder, "read {read}");
}

#[test]
fn a_wide_folder_moves_on_its_lines_and_is_let_go_page_by_page() {
    let host = host();
    let changes = (0..700).map(|n| put(&host, &at(n), &n.to_string()));
    commit(&host, ada(), None, changes.collect()).unwrap();
    let lines = || {
        let state = host.borrow();
        let lines = state.lines.iter();
        lines
            .filter(|((_, line), _)| line.starts_with(b"n"))
            .map(|((_, line), id)| (line.clone(), *id))
            .collect::<BTreeMap<_, _>>()
    };
    let of_the_folder = |to: &str| {
        let ctx = host.query(ada());
        let path = crate::paths::segments(to).unwrap();
        let lines = crate::lines::of(&ctx, &path).unwrap();
        let (_, entry) = crate::queries::stat(&ctx, to, None).unwrap();
        let Node::Dir { tree, entries } = entry.unwrap().node else {
            panic!("no folder at {to}")
        };
        assert_eq!(entries, 700);
        pages_of(&host, &lines, &tree)
    };
    let holds = |pages: &BTreeMap<Vec<u8>, BlobId>| {
        let held = lines();
        assert!(pages.len() > 2);
        assert!(pages.iter().all(|(line, id)| held.get(line) == Some(id)));
    };
    let left = of_the_folder(FOLDER);
    holds(&left);
    let to = "/shared/moved";
    let change = vec![Change::Move {
        from: FOLDER.into(),
        to: to.into(),
    }];
    commit(&host, ada(), head(&host), change).unwrap();
    let landed = of_the_folder(to);
    holds(&landed);

    let ctx = host.exec(ada());
    assert_eq!(left, landed);
    let before = lines();
    swept(&host);
    assert_eq!(lines(), before);
    holds(&landed);

    for (line, id) in &landed {
        ctx.blob_hold_on(*id, b"kept".to_vec()).unwrap();
        ctx.blob_hold_on(*id, [b"kept", line.as_slice()].concat())
            .unwrap();
        ctx.blob_release_lines(line.clone());
    }
    assert!(landed.keys().all(|line| !lines().contains_key(line)));
    let mut after = None;
    while let Some(held) = crate::hold::hold_next(&ctx, after).unwrap() {
        after = Some(held);
    }
    holds(&landed);
    assert_eq!(
        text(&host, &format!("{to}/{}", name(699)), None).unwrap(),
        "699"
    );
    let remove = Change::Remove { path: to.into() };
    commit(&host, ada(), head(&host), vec![remove]).unwrap();
    loop {
        let before = lines().len();
        host.attempt(|| Files::execute(&ctx, Op::SweepRemoved))
            .unwrap();
        let more = abi::decode::<bool>(&host.take_output()).unwrap();
        let let_go = before - lines().len();
        assert!(let_go as u64 <= LET_GO_A_CALL + 2, "{let_go}");
        if !more {
            break;
        }
    }
    assert!(left.keys().all(|line| !lines().contains_key(line)));
}
