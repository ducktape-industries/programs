//! The program natively over `MockHost`: commits, reads at the head and pruned answers at
//! older snapshots, chunked files, paging and diffs.
use identity_role::mock::HostIdentity as _;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use ::program::{BlobId, Env, Error, ExecCtx, HashKind, MockHost, Program, QueryCtx, code};
use identity_role::{Kind, Profile};

use crate::*;

mod confirming;
mod costs;
mod custody;
mod extensions;
mod file_limit;
mod folders;
mod grep;
mod growth;
mod guards;
mod inside;
mod letting_go;
mod lines;
mod lists;
mod names;
mod personal;
mod previews;
mod sealed;
mod shareable;
mod tags;
mod tools;
mod two_writers;
mod waking;
mod watchers;
mod wide;
mod workspace;

fn profile(number: u64, name: &str) -> Profile {
    Profile {
        number,
        name: name.into(),
        kind: Kind::User,
    }
}

thread_local! {
    static ROOTS: RefCell<Vec<paths::Root>> = RefCell::new(founded());
    static ASKED: Cell<u64> = const { Cell::new(0) };
    static RENAMED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}

fn founded() -> Vec<paths::Root> {
    use paths::{Owner, Root};
    vec![
        Root {
            name: "home".into(),
            depth: 1,
            owner: Some(Owner::EachAccount),
        },
        Root {
            name: "shared".into(),
            depth: 0,
            owner: None,
        },
        Root {
            name: "chat".into(),
            depth: 2,
            owner: Some(Owner::Program("chat".into())),
        },
        Root {
            name: "files".into(),
            depth: 1,
            owner: Some(Owner::Program(PROGRAM.into())),
        },
    ]
}

pub(crate) struct Roster;

impl Program for Roster {
    const NAME: &'static str = programs::PROGRAM;
    type Op = programs_role::Op;
    type Query = programs_role::Query;
    type Reply = programs_role::Reply;

    fn execute(_: &ExecCtx, _: programs_role::Op) -> Result<(), Error> {
        Err(::program::invalid("the roster stand-in takes no op"))
    }

    fn query(ctx: &QueryCtx, query: programs_role::Query) -> Result<programs_role::Reply, Error> {
        let program = match query {
            programs_role::Query::Program(asked) => {
                let renames = RENAMED.with(|renamed| renamed.borrow().clone());
                let renamed = renames.into_iter().find(|(from, _)| *from == asked);
                renamed.map_or(asked, |(_, to)| to)
            }
            programs_role::Query::Names { names, .. } => {
                let holder = programs_role::Holder::Account(1);
                return Ok(programs_role::mock::held(names, Some(holder)));
            }
            _ => {
                return Err(::program::invalid(
                    "the roster stand-in answers Program and Names",
                ));
            }
        };
        let for_its_own_params = u64::from(program == PROGRAM);
        ASKED.with(|asked| asked.set(asked.get() + for_its_own_params));
        let params = ROOTS.with(|roots| abi::encode(&*roots.borrow()));
        let entry = programs_role::Entry {
            program,
            code: BlobId::Sha256([0; 32]),
            params,
        };
        Ok(programs_role::Reply::Program {
            height: ctx.env().height,
            entry: Some(entry),
        })
    }
}

fn host() -> MockHost {
    let host = MockHost::default();
    host.identity(vec![profile(1, "ada"), profile(2, "bo")]);
    host.sibling::<Roster>(programs::PROGRAM, &MockHost::default());
    let walked = crate::state::ExtensionWalk::Done;
    crate::state::EXTENSION_WALK.put(&host.exec(ada()), &walked);
    crate::state::NAMES_WALK.put(&host.exec(ada()), &crate::state::NamesWalk::Done);
    crate::state::NAMED_BY_PATH_WHOLE.put(&host.exec(ada()), &true);
    crate::state::STANDS_WHOLE.put(&host.exec(ada()), &true);
    host
}

#[test]
fn a_commit_asks_the_programs_role_for_files_params_once() {
    let host = host();
    let changes = vec![
        put(&host, "/home/ada/a", "a"),
        put(&host, "/shared/b", "b"),
        Change::Mkdir {
            path: "/docs".into(),
        },
    ];
    ASKED.with(|asked| asked.set(0));
    commit(&host, ada(), None, changes).unwrap();
    assert_eq!(ASKED.with(Cell::get), 1);
}

#[test]
fn the_namespace_roots_are_the_ones_files_params_name() {
    ROOTS.with(|roots| {
        *roots.borrow_mut() = vec![paths::Root {
            name: "srv".into(),
            depth: 1,
            owner: Some(paths::Owner::Program("forge".into())),
        }]
    });
    let host = host();
    for path in ["/srv", "/srv/site"] {
        let op = Op::Commit {
            base: None,
            message: "work".into(),
            changes: vec![put(&host, path, "x")],
        };
        assert_eq!(refused(&host, ada(), op).code, code::UNAUTHORIZED, "{path}");
    }
    let changes = vec![
        put(&host, "/srv/site/index.html", "x"),
        put(&host, "/home", "x"),
        put(&host, "/chat", "x"),
    ];
    commit(&host, ada(), None, changes).unwrap();
}

type Index = (u8, BTreeMap<String, crate::page::Held>);

fn index_at(host: &MockHost, id: &BlobId) -> Option<Index> {
    let state = host.borrow();
    let blob = &state.blobs[id];
    (blob.kind == crate::page::INDEX).then(|| abi::decode(&blob.body).unwrap())
}

fn pages_of(host: &MockHost, lines: &[u8], folder: &BlobId) -> BTreeMap<Vec<u8>, BlobId> {
    let mut pages = BTreeMap::new();
    let Some((height, held)) = index_at(host, folder) else {
        return pages;
    };
    for (first, page) in held {
        pages.insert(crate::lines::page(lines, height - 1, &first), page.id);
        pages.extend(pages_of(host, lines, &page.id));
    }
    pages
}

fn levels_of(host: &MockHost, folder: &BlobId) -> u8 {
    index_at(host, folder).map_or(0, |(height, _)| height)
}

fn ada() -> Env {
    MockHost::env(PROGRAM)
}

fn bo() -> Env {
    MockHost::env(PROGRAM).signed(vec![2; 32], Some(2))
}

fn chunks(host: &MockHost, bytes: &[u8]) -> Content {
    let chunks = bytes
        .chunks(CHUNK_SIZE as usize)
        .map(|chunk| {
            host.exec(ada())
                .blob_put(HashKind::Sha256, CHUNK, chunk)
                .unwrap()
        })
        .collect();
    Content::Chunks {
        size: bytes.len() as u64,
        chunks,
    }
}

fn put(host: &MockHost, path: &str, text: &str) -> Change {
    Change::Put {
        path: path.into(),
        exec: false,
        meta: BTreeMap::new(),
        content: chunks(host, text.as_bytes()),
    }
}

fn commit(
    host: &MockHost,
    env: Env,
    base: Option<BlobId>,
    changes: Vec<Change>,
) -> Result<BlobId, Error> {
    let op = Op::Commit {
        base,
        message: "work".into(),
        changes,
    };
    host.attempt(|| Files::execute(&host.exec(env), op))?;
    Ok(abi::decode(&host.take_output()).unwrap())
}

fn swept(host: &MockHost) {
    let ctx = host.exec(ada());
    loop {
        host.attempt(|| Files::execute(&ctx, Op::SweepRemoved))
            .unwrap();
        if !abi::decode::<bool>(&host.take_output()).unwrap() {
            break;
        }
    }
}

fn refused(host: &MockHost, env: Env, op: Op) -> Error {
    host.refused(|| Files::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, query: Query) -> Result<Reply, Error> {
    Files::query(&host.query(MockHost::env(PROGRAM)), query)
}

fn head(host: &MockHost) -> Option<BlobId> {
    match ask(host, Query::Head).unwrap() {
        Reply::Head(row) => row.map(|row| row.id),
        other => panic!("{other:?}"),
    }
}

fn names(host: &MockHost, path: &str, at: Option<BlobId>) -> Vec<String> {
    let Reply::Listing { entries, .. } = ask(
        host,
        Query::List {
            path: path.into(),
            at,
            page: PageRequest::default(),
        },
    )
    .unwrap() else {
        panic!("not a listing")
    };
    entries.items.into_iter().map(|entry| entry.path).collect()
}

fn text(host: &MockHost, path: &str, at: Option<BlobId>) -> Result<String, Error> {
    let Reply::Contents(contents) = ask(
        host,
        Query::Read {
            path: path.into(),
            at,
            offset: 0,
            len: u64::MAX,
        },
    )?
    else {
        panic!("not contents")
    };
    Ok(String::from_utf8(contents.bytes).unwrap())
}

#[test]
fn a_commit_writes_files_that_a_reader_lists_stats_and_reads() {
    let host = host();
    let id = commit(
        &host,
        ada(),
        None,
        vec![
            put(&host, "/shared/a.txt", "hello\nworld"),
            put(&host, "/home/ada/notes/n.md", "x"),
        ],
    )
    .unwrap();
    assert_eq!(head(&host), Some(id));
    assert_eq!(names(&host, "/", None), ["/home", "/shared"]);
    assert_eq!(
        names(&host, "/home/ada/notes", None),
        ["/home/ada/notes/n.md"]
    );
    assert_eq!(text(&host, "/shared/a.txt", None).unwrap(), "hello\nworld");
    let Reply::Stat { snapshot, entry } = ask(
        &host,
        Query::Stat {
            path: "/".into(),
            at: None,
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(snapshot, Some(id));
    assert!(matches!(entry.unwrap().node, Node::Dir { entries: 2, .. }));
    let Reply::Contents(middle) = ask(
        &host,
        Query::Read {
            path: "/shared/a.txt".into(),
            at: None,
            offset: 3,
            len: 4,
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(
        (middle.bytes.as_slice(), middle.size, middle.eof),
        (&b"lo\nw"[..], 11, false)
    );
    let Reply::Head(Some(row)) = ask(&host, Query::Head).unwrap() else {
        panic!()
    };
    assert_eq!(
        (row.seq, row.author, row.parent),
        (1, Principal::Account(1), None)
    );
}

#[test]
fn an_empty_filesystem_lists_its_roots_and_has_nothing_to_read() {
    let host = host();
    assert_eq!(head(&host), None);
    for root in ["/", "/home", "/home/ada", "/shared"] {
        assert!(names(&host, root, None).is_empty(), "{root}");
    }
    let missing = ask(
        &host,
        Query::List {
            path: "/shared/x".into(),
            at: None,
            page: PageRequest::default(),
        },
    )
    .unwrap_err();
    assert_eq!(missing.code, code::NOT_FOUND);
    assert_eq!(
        text(&host, "/shared/x", None).unwrap_err().code,
        code::NOT_FOUND
    );
}

#[test]
fn an_account_writes_anywhere_but_the_namespace_roots_and_a_refusal_leaves_nothing() {
    let host = host();
    commit(
        &host,
        ada(),
        None,
        vec![
            put(&host, "/etc/passwd", "x"),
            put(&host, "/home/bo/notes", "x"),
        ],
    )
    .unwrap();
    let before = head(&host);
    for path in ["/home", "/home/ada", "/shared"] {
        let op = Op::Commit {
            base: None,
            message: String::new(),
            changes: vec![put(&host, "/shared/ok", "x"), put(&host, path, "x")],
        };
        assert_eq!(refused(&host, ada(), op).code, code::UNAUTHORIZED, "{path}");
    }
    assert_eq!(head(&host), before);
    let nobody = Env {
        sender: None,
        ..ada()
    };
    let op = Op::Commit {
        base: None,
        message: String::new(),
        changes: vec![put(&host, "/shared/x", "x")],
    };
    assert_eq!(refused(&host, nobody, op).code, code::UNAUTHORIZED);
    commit(
        &host,
        ada().root(),
        None,
        vec![put(&host, "/etc/motd", "hi")],
    )
    .unwrap();
    assert_eq!(text(&host, "/etc/motd", None).unwrap(), "hi");
}

#[test]
fn a_base_is_stale_only_for_the_paths_that_changed_since() {
    let host = host();
    let first = commit(&host, ada(), None, vec![put(&host, "/shared/x", "1")]).unwrap();
    commit(&host, bo(), None, vec![put(&host, "/shared/y", "2")]).unwrap();
    let op = Op::Commit {
        base: None,
        message: String::new(),
        changes: vec![put(&host, "/shared/x", "3")],
    };
    assert_eq!(refused(&host, bo(), op).code, code::STALE);
    commit(&host, bo(), Some(first), vec![put(&host, "/shared/x", "3")]).unwrap();
    assert_eq!(text(&host, "/shared/x", None).unwrap(), "3");
    assert_eq!(text(&host, "/shared/y", None).unwrap(), "2");
    let unknown = Op::Commit {
        base: Some(BlobId::Sha256([7; 32])),
        message: String::new(),
        changes: vec![put(&host, "/shared/z", "")],
    };
    assert_eq!(refused(&host, ada(), unknown).code, code::NOT_FOUND);
}

fn last_change(host: &MockHost, path: &str) -> Option<BlobId> {
    match ask(host, Query::LastChange { path: path.into() }).unwrap() {
        Reply::LastChange(row) => row.map(|row| row.id),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_path_names_the_commit_it_stands_as_it_does_since_and_a_commit_may_name_that_as_its_base() {
    let host = host();
    assert_eq!(last_change(&host, "/shared/x"), None, "nothing is there");
    let first = commit(&host, ada(), None, vec![put(&host, "/shared/x", "1")]).unwrap();
    let second = commit(&host, bo(), None, vec![put(&host, "/shared/d/y", "2")]).unwrap();
    assert_eq!(
        last_change(&host, "/shared/x"),
        Some(first),
        "another path changed since"
    );
    assert_eq!(last_change(&host, "/shared/d"), Some(second), "below it");
    assert_eq!(last_change(&host, "/shared"), Some(second));
    assert_eq!(last_change(&host, "/"), Some(second));
    assert_eq!(
        last_change(&host, "/shared/none"),
        Some(first),
        "no recorded commit changed it"
    );
    let third = commit(&host, bo(), Some(first), vec![put(&host, "/shared/x", "3")]).unwrap();
    assert_eq!(last_change(&host, "/shared/x"), Some(third));
    let removed = Change::Remove {
        path: "/shared/d".into(),
    };
    let fourth = commit(&host, ada(), Some(second), vec![removed]).unwrap();
    assert_eq!(last_change(&host, "/shared/d/y"), Some(fourth), "above it");
}

fn changed_since(host: &MockHost, path: &str, snapshot: BlobId) -> Result<Option<BlobId>, Error> {
    let asked = Query::ChangedSince {
        path: path.into(),
        snapshot,
    };
    match ask(host, asked)? {
        Reply::ChangedSince(row) => Ok(row.map(|row| row.id)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_path_read_at_a_snapshot_names_the_newest_commit_that_changed_it_since() {
    let host = host();
    let first = commit(&host, ada(), None, vec![put(&host, "/shared/d/x", "1")]).unwrap();
    let since = |path: &str, at: BlobId| changed_since(&host, path, at).unwrap();
    assert_eq!(
        since("/shared/d/x", first),
        None,
        "the head is what was read"
    );
    let other = commit(&host, bo(), None, vec![put(&host, "/shared/y", "2")]).unwrap();
    assert_eq!(since("/shared/d/x", first), None, "another path changed");
    assert_eq!(since("/shared/new", first), None, "nothing made it");
    assert_eq!(since("/shared", first), Some(other), "below it");
    assert_eq!(since("/", first), Some(other), "everything is below it");
    let again = commit(
        &host,
        bo(),
        Some(other),
        vec![put(&host, "/shared/d/x", "2")],
    )
    .unwrap();
    assert_eq!(since("/shared/d/x", first), Some(again));
    assert_eq!(since("/shared/d/x", other), Some(again));
    assert_eq!(since("/shared/d/x", again), None);
    let removed = commit(
        &host,
        bo(),
        Some(again),
        vec![Change::Remove {
            path: "/shared/d".into(),
        }],
    )
    .unwrap();
    assert_eq!(since("/shared/d/x", again), Some(removed), "above it");
    let unknown = changed_since(&host, "/shared/y", BlobId::Sha256([7; 32])).unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);
}

#[test]
fn a_commit_with_no_base_over_what_is_there_is_told_to_name_one() {
    let host = host();
    commit(&host, ada(), None, vec![put(&host, "/shared/x", "1")]).unwrap();
    for change in [
        put(&host, "/shared/x", "2"),
        Change::Remove {
            path: "/shared/x".into(),
        },
        Change::Move {
            from: "/shared/x".into(),
            to: "/shared/y".into(),
        },
    ] {
        let op = Op::Commit {
            base: None,
            message: String::new(),
            changes: vec![change],
        };
        let refusal = refused(&host, ada(), op);
        assert_eq!(refusal.code, code::STALE);
        for said in ["/shared/x is there already", "LastChange"] {
            assert!(refusal.message.contains(said), "{}", refusal.message);
        }
    }
}

#[test]
fn a_move_makes_the_folders_above_where_it_lands_as_a_put_does() {
    let host = host();
    commit(&host, ada(), None, vec![put(&host, "/shared/x", "1")]).unwrap();
    let base = head(&host);
    let moved = Change::Move {
        from: "/shared/x".into(),
        to: "/shared/data/2026/x".into(),
    };
    commit(&host, bo(), base, vec![moved]).unwrap();
    assert_eq!(text(&host, "/shared/data/2026/x", None).unwrap(), "1");
    let owner = |path: &str| match ask(&host, Query::Owner { path: path.into() }).unwrap() {
        Reply::Owner(owner) => owner,
        other => panic!("{other:?}"),
    };
    assert_eq!(owner("/shared/data/2026/x"), Some(Party::Account(1)));
    assert_eq!(
        owner("/shared/data"),
        Some(Party::Account(2)),
        "made by the move"
    );
}

#[test]
fn a_stale_refusal_names_the_commit_that_moved_the_path_or_a_folder_above_it() {
    let host = host();
    let first = commit(&host, ada(), None, vec![put(&host, "/shared/d/x", "1")]).unwrap();
    let rewrite = Op::Commit {
        base: Some(first),
        message: "bo rewrote x".into(),
        changes: vec![put(&host, "/shared/d/x", "2")],
    };
    host.attempt(|| Files::execute(&host.exec(bo()), rewrite))
        .unwrap();
    let rewrote: BlobId = abi::decode(&host.take_output()).unwrap();
    let late = Op::Commit {
        base: Some(first),
        message: String::new(),
        changes: vec![put(&host, "/shared/d/x", "3")],
    };
    let refusal = refused(&host, ada(), late);
    assert_eq!(refusal.code, code::STALE);
    let named = abi::hex(rewrote.digest());
    for said in [
        "/shared/d/x changed since the base snapshot",
        named.as_str(),
        "seq 2",
        "by account 2",
        "\"bo rewrote x\"",
        ") changed it;",
    ] {
        assert!(
            refusal.message.contains(said),
            "{said}: {}",
            refusal.message
        );
    }
    let moved = commit(
        &host,
        bo(),
        Some(rewrote),
        vec![Change::Move {
            from: "/shared/d".into(),
            to: "/shared/e".into(),
        }],
    )
    .unwrap();
    let named = abi::hex(moved.digest());
    for base in [rewrote, first] {
        let under = Op::Commit {
            base: Some(base),
            message: String::new(),
            changes: vec![put(&host, "/shared/d/x", "4")],
        };
        let refusal = refused(&host, ada(), under);
        assert_eq!(refusal.code, code::STALE);
        for said in [named.as_str(), "seq 3", "changed /shared/d above it;"] {
            assert!(
                refusal.message.contains(said),
                "{said}: {}",
                refusal.message
            );
        }
    }
    let again = commit(
        &host,
        bo(),
        Some(moved),
        vec![put(&host, "/shared/d/x", "5")],
    )
    .unwrap();
    let late = Op::Commit {
        base: Some(first),
        message: String::new(),
        changes: vec![put(&host, "/shared/d/x", "6")],
    };
    let refusal = refused(&host, ada(), late);
    assert_eq!(refusal.code, code::STALE);
    let named = abi::hex(again.digest());
    for said in [named.as_str(), "seq 4", ") changed it;"] {
        assert!(
            refusal.message.contains(said),
            "{said}: {}",
            refusal.message
        );
    }
}

#[test]
fn directories_are_made_moved_and_removed_and_each_rule_refuses_alone() {
    let host = host();
    commit(
        &host,
        ada(),
        None,
        vec![
            Change::Mkdir {
                path: "/shared/d".into(),
            },
            put(&host, "/shared/x", "x"),
        ],
    )
    .unwrap();
    let head_now = head(&host);
    commit(
        &host,
        ada(),
        head_now,
        vec![Change::Move {
            from: "/shared/x".into(),
            to: "/shared/d/x".into(),
        }],
    )
    .unwrap();
    assert_eq!(names(&host, "/shared", None), ["/shared/d"]);
    assert_eq!(text(&host, "/shared/d/x", None).unwrap(), "x");
    let base = head(&host);
    let attempt = |change: Change| Op::Commit {
        base,
        message: String::new(),
        changes: vec![change],
    };
    let cases = [
        (
            Change::Mkdir {
                path: "/shared/d".into(),
            },
            code::ALREADY_EXISTS,
        ),
        (
            Change::Remove {
                path: "/shared/none".into(),
            },
            code::NOT_FOUND,
        ),
        (
            Change::Move {
                from: "/shared/d".into(),
                to: "/shared/d/e".into(),
            },
            code::INVALID_INPUT,
        ),
        (put(&host, "/shared/d/x/y", "x"), code::WRONG_STATE),
    ];
    for (change, expected) in cases {
        assert_eq!(
            refused(&host, ada(), attempt(change.clone())).code,
            expected,
            "{change:?}"
        );
    }
    let twice = Op::Commit {
        base,
        message: String::new(),
        changes: vec![put(&host, "/shared/a", "1"), put(&host, "/shared/a", "2")],
    };
    assert_eq!(refused(&host, ada(), twice).code, code::INVALID_INPUT);
    commit(
        &host,
        ada(),
        base,
        vec![Change::Remove {
            path: "/shared/d".into(),
        }],
    )
    .unwrap();
    assert!(names(&host, "/shared", None).is_empty());
}

#[test]
fn a_large_file_names_its_chunks_and_reads_across_them() {
    let host = host();
    let full = vec![b'a'; CHUNK_SIZE as usize];
    let tail = b"tail".to_vec();
    let put = |bytes: &[u8]| -> BlobId {
        host.exec(ada())
            .blob_put(HashKind::Sha256, CHUNK, bytes)
            .unwrap()
    };
    let first = put(&full);
    let last = put(&tail);
    let size = CHUNK_SIZE + 4;
    let chunks = |chunks: Vec<BlobId>, size: u64| Change::Put {
        path: "/shared/big".into(),
        exec: true,
        meta: BTreeMap::from([("type".into(), "bytes".into())]),
        content: Content::Chunks { size, chunks },
    };
    let attempt = |change: Change| Op::Commit {
        base: None,
        message: String::new(),
        changes: vec![change],
    };
    let wrong_order = refused(&host, ada(), attempt(chunks(vec![last, first], size)));
    assert_eq!(wrong_order.code, code::INVALID_INPUT);
    let wrong_count = refused(&host, ada(), attempt(chunks(vec![first], size)));
    assert_eq!(wrong_count.code, code::INVALID_INPUT);
    let unheld = refused(
        &host,
        ada(),
        attempt(chunks(vec![first, BlobId::Sha256([1; 32])], size)),
    );
    assert_eq!(unheld.code, code::NOT_FOUND);
    commit(&host, ada(), None, vec![chunks(vec![first, last], size)]).unwrap();
    let Reply::Contents(across) = ask(
        &host,
        Query::Read {
            path: "/shared/big".into(),
            at: None,
            offset: CHUNK_SIZE - 2,
            len: 10,
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(across.bytes, b"aatail");
    assert!(across.eof);
    let Reply::Stat {
        entry: Some(entry), ..
    } = ask(
        &host,
        Query::Stat {
            path: "/shared/big".into(),
            at: None,
        },
    )
    .unwrap()
    else {
        panic!()
    };
    assert!(matches!(entry.node, Node::File { size: s, exec: true, .. } if s == size));
    assert_eq!(entry.meta["type"], "bytes");
}

// what one answer carries of a file and three bytes more, each chunk of it another blob
fn longer_than_a_part() -> String {
    let chunks = ('a'..).take((files_trait::PART / CHUNK_SIZE) as usize);
    let chunks = chunks.map(|each| each.to_string().repeat(CHUNK_SIZE as usize));
    chunks.collect::<String>() + "end"
}

fn asked_by_the_trait(host: &MockHost, query: &files_trait::Query) -> files_trait::Contents {
    let asked = ::program::within::Sealed::of::<files_trait::Op>(query).bytes();
    ::program::query::<Files>(&host.query(MockHost::env(PROGRAM)), &asked).unwrap();
    match abi::decode(&host.take_response()).unwrap() {
        files_trait::Reply::Contents(contents) => contents,
        other => panic!("{other:?}"),
    }
}

#[test]
fn another_program_reads_a_long_file_a_part_at_a_time_and_its_beginning_alone() {
    let host = host();
    let long = put(&host, "/shared/long", &longer_than_a_part());
    commit(&host, ada(), None, vec![long]).unwrap();
    let from = |offset| files_trait::Query::Read {
        path: "/shared/long".into(),
        at: None,
        offset,
    };
    let first = asked_by_the_trait(&host, &from(0));
    assert_eq!(
        (first.bytes.len() as u64, first.ends),
        (files_trait::PART, false)
    );
    let last = asked_by_the_trait(&host, &from(files_trait::PART));
    assert_eq!((last.bytes.as_slice(), last.ends), (&b"end"[..], true));

    host.borrow_mut().work = ::program::Work::default();
    let three = files_trait::Query::Begins {
        path: "/shared/long".into(),
        at: None,
        len: 3,
    };
    let begins = asked_by_the_trait(&host, &three);
    assert_eq!((begins.bytes.as_slice(), begins.ends), (&b"aaa"[..], false));
    assert!(host.borrow().work.blob_piece_bytes < 2 * CHUNK_SIZE);
}

#[test]
fn an_older_snapshot_answers_pruned_and_history_lists_newest_first() {
    let host = host();
    let first = commit(&host, ada(), None, vec![put(&host, "/shared/x", "old")]).unwrap();
    let second = commit(
        &host,
        ada(),
        Some(first),
        vec![put(&host, "/shared/x", "new")],
    )
    .unwrap();
    assert_eq!(
        text(&host, "/shared/x", Some(first)).unwrap_err().code,
        code::NOT_FOUND
    );
    assert_eq!(text(&host, "/shared/x", None).unwrap(), "new");
    let Reply::History(page) = ask(
        &host,
        Query::History {
            page: PageRequest::first(1),
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(page.items[0].id, second);
    assert_eq!(page.items[0].parent, Some(first));
    let Reply::History(rest) = ask(
        &host,
        Query::History {
            page: PageRequest::resume(page.next, 1),
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!((rest.items[0].id, rest.next), (first, None));
    let Reply::Snapshot(Some(row)) = ask(&host, Query::Snapshot { id: first }).unwrap() else {
        panic!()
    };
    assert_eq!(row.seq, 1);
    let unknown = text(&host, "/shared/x", Some(BlobId::Sha256([9; 32]))).unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);
}

#[test]
fn find_and_grep_page_in_path_order_and_keep_their_cursor_to_their_listing() {
    let host = host();
    let files: Vec<Change> = ["/shared/a/1", "/shared/a/2", "/shared/a-b", "/shared/b/3"]
        .into_iter()
        .map(|path| put(&host, path, &format!("needle in {path}\nhay\nneedle again")))
        .collect();
    commit(&host, ada(), None, files).unwrap();
    let mut found = Vec::new();
    let mut page = PageRequest::first(2);
    loop {
        let Reply::Listing { snapshot, entries } = ask(
            &host,
            Query::Find {
                prefix: "/shared/".into(),
                at: None,
                page,
            },
        )
        .unwrap() else {
            panic!()
        };
        found.extend(entries.items.into_iter().map(|entry| entry.path));
        let Some(next) = entries.next else {
            break;
        };
        page = PageRequest::resume(Some(next), 2);
        assert!(snapshot.is_some());
    }
    assert_eq!(
        found,
        [
            "/shared/a",
            "/shared/a/1",
            "/shared/a/2",
            "/shared/a-b",
            "/shared/b",
            "/shared/b/3"
        ]
    );
    let Reply::Hits { hits, .. } = ask(
        &host,
        Query::Grep {
            pattern: "needle".into(),
            prefix: "/shared/a".into(),
            at: None,
            page: PageRequest::first(2),
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(hits.items.len(), 2);
    assert_eq!(
        (hits.items[1].path.as_str(), hits.items[1].line),
        ("/shared/a/1", 3)
    );
    let Reply::Hits { hits: more, .. } = ask(
        &host,
        Query::Grep {
            pattern: "needle".into(),
            prefix: "/shared/a".into(),
            at: None,
            page: PageRequest::resume(hits.next.clone(), 2),
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(more.items[0].path, "/shared/a/2");
    let elsewhere = ask(
        &host,
        Query::Find {
            prefix: "/shared/".into(),
            at: None,
            page: PageRequest::resume(hits.next, 2),
        },
    )
    .unwrap_err();
    assert_eq!(elsewhere.code, code::STALE);
}

#[test]
fn a_diff_names_what_was_added_removed_and_modified_under_a_prefix() {
    let host = host();
    let from = commit(
        &host,
        ada(),
        None,
        vec![
            put(&host, "/shared/keep", "k"),
            put(&host, "/shared/edit", "1"),
            put(&host, "/shared/gone/x", "x"),
        ],
    )
    .unwrap();
    let to = commit(
        &host,
        ada(),
        Some(from),
        vec![
            put(&host, "/shared/edit", "2"),
            Change::Remove {
                path: "/shared/gone".into(),
            },
            put(&host, "/shared/new", "n"),
        ],
    )
    .unwrap();
    let Reply::Diff(entries) = ask(
        &host,
        Query::Diff {
            from,
            to,
            prefix: "/shared/".into(),
        },
    )
    .unwrap() else {
        panic!()
    };
    let seen: Vec<(&str, DiffKind)> = entries
        .iter()
        .map(|entry| (entry.path.as_str(), entry.kind))
        .collect();
    assert_eq!(
        seen,
        [
            ("/shared/edit", DiffKind::Modified),
            ("/shared/gone", DiffKind::Removed),
            ("/shared/new", DiffKind::Added),
        ]
    );
}

#[test]
fn an_overwritten_version_stays_only_at_a_path_of_its_own() {
    let host = host();
    let first = commit(&host, ada(), None, vec![put(&host, "/shared/x", "one")]).unwrap();
    let copy = vec![put(&host, "/shared/x-1", "one")];
    commit(&host, ada(), Some(first), copy).unwrap();
    let base = head(&host);
    commit(&host, ada(), base, vec![put(&host, "/shared/x", "two")]).unwrap();
    assert_eq!(text(&host, "/shared/x", None).unwrap(), "two");
    assert_eq!(text(&host, "/shared/x-1", None).unwrap(), "one");
    let old = text(&host, "/shared/x", Some(first)).unwrap_err();
    assert_eq!(old.code, code::NOT_FOUND);
    let Reply::Snapshot(row) = ask(&host, Query::Snapshot { id: first }).unwrap() else {
        panic!("a snapshot answers its record");
    };
    assert_eq!(row.map(|row| row.author), Some(Principal::Account(1)));
}

#[test]
fn a_dangling_symlink_stats_as_itself_and_a_commit_carries_a_change() {
    let host = host();
    commit(
        &host,
        ada(),
        None,
        vec![Change::Symlink {
            path: "/shared/link".into(),
            target: "/shared/elsewhere".into(),
        }],
    )
    .unwrap();
    let link = entry(&host, "/shared/link").unwrap().unwrap();
    assert_eq!(
        (link.path.as_str(), link.node),
        (
            "/shared/link",
            Node::Symlink {
                target: "/shared/elsewhere".into()
            }
        )
    );
    assert_eq!(
        text(&host, "/shared/link", None).unwrap_err().code,
        code::NOT_FOUND
    );
    let base = head(&host);
    let empty = Op::Commit {
        base,
        message: String::new(),
        changes: Vec::new(),
    };
    assert_eq!(refused(&host, ada(), empty).code, code::INVALID_INPUT);
}

fn entry(host: &MockHost, path: &str) -> Result<Option<EntryInfo>, Error> {
    let Reply::Stat { entry, .. } = ask(
        host,
        Query::Stat {
            path: path.into(),
            at: None,
        },
    )?
    else {
        panic!("not a stat")
    };
    Ok(entry)
}

fn grepped(host: &MockHost, pattern: &str, prefix: &str) -> Vec<String> {
    let Reply::Hits { hits, .. } = ask(
        host,
        Query::Grep {
            pattern: pattern.into(),
            prefix: prefix.into(),
            at: None,
            page: PageRequest::default(),
        },
    )
    .unwrap() else {
        panic!("not hits")
    };
    hits.items.into_iter().map(|hit| hit.path).collect()
}

fn found(host: &MockHost, prefix: &str) -> Vec<String> {
    let Reply::Listing { entries, .. } = ask(
        host,
        Query::Find {
            prefix: prefix.into(),
            at: None,
            page: PageRequest::default(),
        },
    )
    .unwrap() else {
        panic!("not a listing")
    };
    entries.items.into_iter().map(|entry| entry.path).collect()
}

#[test]
fn a_folder_moved_with_a_symlink_left_behind_reads_lists_stats_and_greps_at_its_old_path() {
    let host = host();
    commit(
        &host,
        ada(),
        None,
        vec![
            put(&host, "/shared/jobs/J-9/README.md", "an old link\n"),
            Change::Mkdir {
                path: "/shared/archive".into(),
            },
        ],
    )
    .unwrap();
    commit(
        &host,
        ada(),
        head(&host),
        vec![Change::Move {
            from: "/shared/jobs/J-9".into(),
            to: "/shared/archive/J-9".into(),
        }],
    )
    .unwrap();
    commit(
        &host,
        ada(),
        head(&host),
        vec![Change::Symlink {
            path: "/shared/jobs/J-9".into(),
            target: "/shared/archive/J-9".into(),
        }],
    )
    .unwrap();
    assert_eq!(
        text(&host, "/shared/jobs/J-9/README.md", None).unwrap(),
        "an old link\n"
    );
    assert_eq!(
        names(&host, "/shared/jobs/J-9", None),
        ["/shared/archive/J-9/README.md"]
    );
    let folder = entry(&host, "/shared/jobs/J-9").unwrap().unwrap();
    assert_eq!(folder.path, "/shared/archive/J-9");
    assert!(matches!(folder.node, Node::Dir { entries: 1, .. }));
    let file = entry(&host, "/shared/jobs/J-9/README.md").unwrap().unwrap();
    assert_eq!(file.path, "/shared/archive/J-9/README.md");
    let moved = ["/shared/archive/J-9/README.md"];
    assert_eq!(found(&host, "/shared/jobs/J-9"), ["/shared/jobs/J-9"]);
    assert!(grepped(&host, "old link", "/shared/jobs/J-9").is_empty());
    assert_eq!(grepped(&host, "old link", "/shared/jobs/J-9/"), moved);
    assert_eq!(grepped(&host, "old link", "/shared/"), moved);
    assert_eq!(found(&host, "/shared/jobs/J-9/"), moved);
    assert_eq!(found(&host, "/shared/jobs/"), ["/shared/jobs/J-9"]);
}

#[test]
fn a_symlink_resolves_relative_and_chained_targets_and_a_loop_is_refused() {
    let host = host();
    commit(
        &host,
        ada(),
        None,
        vec![
            put(&host, "/shared/a/f.txt", "x"),
            Change::Symlink {
                path: "/shared/b".into(),
                target: "a".into(),
            },
            Change::Symlink {
                path: "/shared/c".into(),
                target: "../shared/./b/f.txt".into(),
            },
            Change::Symlink {
                path: "/shared/top".into(),
                target: "/".into(),
            },
            Change::Symlink {
                path: "/shared/loop".into(),
                target: "/shared/loop/again".into(),
            },
        ],
    )
    .unwrap();
    assert_eq!(text(&host, "/shared/c", None).unwrap(), "x");
    assert_eq!(text(&host, "/shared/b/f.txt", None).unwrap(), "x");
    assert_eq!(
        entry(&host, "/shared/c").unwrap().unwrap().path,
        "/shared/a/f.txt"
    );
    assert_eq!(names(&host, "/shared/top", None), names(&host, "/", None));
    assert_eq!(
        names(&host, "/shared", None),
        [
            "/shared/a",
            "/shared/b",
            "/shared/c",
            "/shared/loop",
            "/shared/top"
        ]
    );
    assert_eq!(
        text(&host, "/shared/a/f.txt/more", None).unwrap_err().code,
        code::NOT_FOUND
    );
    for looping in ["/shared/loop", "/shared/loop/f.txt"] {
        assert_eq!(
            text(&host, looping, None).unwrap_err().code,
            code::INVALID_INPUT
        );
        assert_eq!(entry(&host, looping).unwrap_err().code, code::INVALID_INPUT);
    }
}

#[test]
fn a_pattern_holding_a_newline_finds_a_call_split_across_lines() {
    let host = host();
    let call = "fn main() {\n    run(\n        first,\n        second,\n    );\n}\n";
    let changes = vec![
        put(&host, "/shared/call.rs", call),
        put(&host, "/shared/crlf.rs", &call.replace('\n', "\r\n")),
        put(&host, "/shared/flat.rs", "run(first, second);\n"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let grep = |pattern: &str| {
        let query = Query::Grep {
            pattern: pattern.into(),
            prefix: "/shared/".into(),
            at: None,
            page: PageRequest::first(10),
        };
        let Reply::Hits { hits, .. } = ask(&host, query).unwrap() else {
            panic!("a grep answers Hits")
        };
        let found: Vec<(String, u64, String)> = hits
            .items
            .into_iter()
            .map(|hit| (hit.path, hit.line, hit.text))
            .collect();
        found
    };
    let split = "    run(\n        first,".to_owned();
    assert_eq!(
        grep("run(\n        first,"),
        [
            ("/shared/call.rs".to_owned(), 2, split.clone()),
            ("/shared/crlf.rs".to_owned(), 2, split),
        ]
    );
    let flat = (
        "/shared/flat.rs".to_owned(),
        1,
        "run(first, second);".to_owned(),
    );
    assert_eq!(grep("run(first"), [flat]);
}

#[test]
fn a_rare_pattern_over_more_bytes_than_a_page_reads_answers_partial_pages_that_resume_inside_a_file()
 {
    let host = host();
    let hay = "hay hay hay hay\n";
    let lines_a_chunk = CHUNK_SIZE as usize / hay.len();
    let mut big = hay.repeat(lines_a_chunk - 2);
    big.push_str(&format!("{:>31}\n", "alpha"));
    big.push_str("beta\n");
    big.push_str(&hay.repeat(1000));
    big.push_str("a needle past the first chunk\n");
    big.push_str(&hay.repeat(lines_a_chunk));
    big.push_str("needle\n");
    let small = "one needle\n".to_owned();
    let mut last = hay.repeat(lines_a_chunk + 7);
    last.push_str("the needle at the end");
    let files = [
        ("/shared/big/a", &big),
        ("/shared/big/b", &small),
        ("/shared/big/c", &last),
    ];
    let changes = files
        .iter()
        .map(|(path, text)| put(&host, path, text))
        .collect();
    commit(&host, ada(), None, changes).unwrap();
    for pattern in ["needle", "alpha\nbeta"] {
        let span = pattern.split('\n').count();
        let mut expected = Vec::new();
        for (path, text) in files {
            let lines: Vec<&str> = text.split('\n').collect();
            for (index, window) in lines.windows(span).enumerate() {
                let joined = window.join("\n");
                if joined.contains(pattern) {
                    expected.push((path.to_owned(), index as u64 + 1, joined));
                }
            }
        }
        let mut found = Vec::new();
        let mut pages = Vec::new();
        let mut page = PageRequest::first(50);
        loop {
            let query = Query::Grep {
                pattern: pattern.into(),
                prefix: "/shared/big/".into(),
                at: None,
                page,
            };
            let Reply::Hits { hits, .. } = ask(&host, query).unwrap() else {
                panic!("a grep answers Hits")
            };
            pages.push(hits.items.len());
            found.extend(
                hits.items
                    .into_iter()
                    .map(|hit| (hit.path, hit.line, hit.text)),
            );
            let Some(next) = hits.next else {
                break;
            };
            page = PageRequest::resume(Some(next), 50);
        }
        assert!(
            pages.len() > 2 && pages[0] < expected.len(),
            "{pattern:?}: pages of {pages:?} hits"
        );
        assert_eq!(found, expected, "{pattern:?}");
    }
}

#[test]
fn entries_at_paths_name_no_snapshot_and_spans_hold_a_file_s_bytes() {
    let host = host();
    let write = |path: &str, text: &str| {
        let change = put(&host, path, text);
        commit(&host, ada(), None, vec![change]).unwrap();
    };
    write("/shared/a.txt", "hello");
    let asked = Query::Entries {
        paths: vec!["/shared/a.txt".into(), "/shared/none.txt".into()],
    };
    let before = ask(&host, asked.clone()).unwrap();
    let Reply::Entries(entries) = &before else {
        panic!()
    };
    let [Some(entry), None] = entries.as_slice() else {
        panic!("{entries:?}")
    };
    let crate::NodeRow::File { file, .. } = entry.node else {
        panic!("{entry:?}")
    };
    write("/shared/elsewhere.txt", "another path");
    assert_eq!(ask(&host, asked).unwrap(), before, "another path's commit");
    let spans = |file| Query::Spans {
        file,
        offset: 1,
        len: 100,
    };
    let Reply::Spans(Some(held)) = ask(&host, spans(file)).unwrap() else {
        panic!()
    };
    assert_eq!(held.size, 5);
    let bytes: Vec<u8> = (held.spans.iter())
        .flat_map(|span| {
            let body = host.borrow().blobs[&span.blob].body.clone();
            body[span.from as usize..(span.from + span.len) as usize].to_vec()
        })
        .collect();
    assert_eq!(bytes, b"ello");
    let unheld = ask(&host, spans(BlobId::Sha256([9; 32]))).unwrap();
    assert_eq!(unheld, Reply::Spans(None));
}

#[test]
fn a_link_to_a_file_answers_the_spans_of_its_bytes_and_a_version_only_its_contents_move() {
    let host = host();
    let write = |path: &str, text: &str| {
        let change = put(&host, path, text);
        commit(&host, ada(), head(&host), vec![change]).unwrap();
    };
    let at = |path: &[&str]| {
        let asked = Query::LinkContents(store::contents::LinkContents {
            path: path.iter().map(|part| (*part).to_owned()).collect(),
            offset: 1,
            len: 3,
        });
        let Reply::LinkContents(held) = ask(&host, asked).unwrap() else {
            panic!()
        };
        held
    };
    write("/shared/page.html", "hello");
    let held = at(&["shared", "page.html"]).unwrap();
    assert_eq!(held.size, 5);
    let [span] = held.spans.as_slice() else {
        panic!("{held:?}")
    };
    assert_eq!((span.from, span.len), (1, 3));
    assert_eq!(&host.borrow().blobs[&span.blob].body[1..4], b"ell");
    write("/shared/elsewhere.txt", "another path");
    assert_eq!(at(&["shared", "page.html"]), Some(held.clone()));
    write("/shared/page.html", "jello");
    assert_ne!(at(&["shared", "page.html"]).unwrap().version, held.version);
    assert_eq!(at(&["shared"]), None, "a folder has no bytes of its own");
    assert_eq!(at(&["shared", "none.html"]), None);
}

#[test]
fn a_folder_and_an_extension_answer_the_same_until_what_they_hold_moves() {
    let host = host();
    let write = |path: &str, text: &str| {
        let change = put(&host, path, text);
        commit(&host, ada(), head(&host), vec![change]).unwrap();
    };
    for path in ["/shared/a/deep.txt", "/shared/b.txt", "/shared/c.grida"] {
        write(path, "first");
    }
    let folder = |after| Query::Folder {
        path: "/shared".into(),
        page: PageRequest {
            after,
            limit: Some(2),
        },
    };
    let boards = Query::WithExtension {
        extension: "grida".into(),
        page: PageRequest::every(),
    };
    let rows = |query: &Query| match ask(&host, query.clone()).unwrap() {
        Reply::Rows(page) => (page.items, page.next),
        other => panic!("{other:?}"),
    };
    let first = rows(&folder(None));
    let (items, Some(next)) = &first else {
        panic!("{first:?}")
    };
    assert_eq!(items[0].node, crate::NodeRow::Dir { entries: 1 });
    let second = folder(Some(next.clone()));
    let (rest, found) = (rows(&second), rows(&boards));
    assert_eq!(rest.0[0].path, "/shared/c.grida");
    write("/shared/a/deep.txt", "deeper");
    write("/home/ada/elsewhere.txt", "another folder");
    assert_eq!(
        rows(&folder(None)),
        first,
        "what a folder in it holds moved"
    );
    assert_eq!(rows(&second), rest, "a page goes on over a commit");
    assert_eq!(rows(&boards), found);
    write("/shared/c.grida", "second");
    assert_eq!(rows(&folder(None)), first, "the page before it stands");
    assert_ne!(rows(&second), rest);
    assert_ne!(rows(&boards), found);
}

#[test]
fn a_listing_answers_a_folders_folders_first_and_goes_on_through_the_rest() {
    let host = host();
    for path in [
        "/shared/a.txt",
        "/shared/b/deep.txt",
        "/shared/c.txt",
        "/shared/d/deep.txt",
        "/shared/e.txt",
    ] {
        let change = put(&host, path, "held");
        commit(&host, ada(), head(&host), vec![change]).unwrap();
    }
    let page = |after| {
        let query = Query::Listing {
            path: "/shared".into(),
            page: PageRequest::resume(after, 2),
        };
        let Reply::Rows(rows) = ask(&host, query).unwrap() else {
            panic!("a listing answers rows")
        };
        let paths = rows.items.into_iter().map(|row| row.path);
        (paths.collect::<Vec<_>>(), rows.next)
    };
    let (first, next) = page(None);
    assert_eq!(first, ["/shared/b", "/shared/d"]);
    let change = put(&host, "/shared/aa.txt", "since");
    commit(&host, ada(), head(&host), vec![change]).unwrap();
    let (second, next) = page(next);
    assert_eq!(second, ["/shared/a.txt", "/shared/aa.txt"]);
    let (third, next) = page(next);
    assert_eq!(third, ["/shared/c.txt", "/shared/e.txt"]);
    assert_eq!(next, None);
}
