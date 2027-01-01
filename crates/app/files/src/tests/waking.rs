//! What stands at a path now, by the rows of that path: they say what the head's tree says whatever a
//! commit did, a walk gives what stood before them theirs, and a question about one path reads no row
//! that a commit elsewhere moves.
use std::collections::BTreeSet;

use ::program::{MockChain, Standing};
use shareable_trait::Shareable;

use super::guards::{chain, run};
use super::*;
use crate::letting_go::LET_GO_A_CALL;
use crate::now::{Tree, walk_on};
use crate::objects::{At, Folders};
use crate::paths::segments;
use crate::state::{EXTENSION_WALK, ExtensionWalk, FOLDERS, HEAD, STANDS, STANDS_WHOLE};

fn removed(path: &str) -> Change {
    Change::Remove { path: path.into() }
}

fn moved(from: &str, to: &str) -> Change {
    Change::Move {
        from: from.into(),
        to: to.into(),
    }
}

fn link(path: &str, target: &str) -> Change {
    Change::Symlink {
        path: path.into(),
        target: target.into(),
    }
}

fn change(host: &MockHost, changes: Vec<Change>) -> BlobId {
    commit(host, ada(), head(host), changes).unwrap()
}

type Changes = fn(&MockHost) -> Vec<Change>;

static HISTORY: [(&str, Changes); 12] = [
    ("files, the folders made for them and a link", |host| {
        vec![
            put(host, "/shared/a/b/c", "c"),
            put(host, "/shared/a/b/d", "d"),
            put(host, "/shared/a/e", "e"),
            link("/shared/a/l", "b"),
        ]
    }),
    ("a folder removed", |_| vec![removed("/shared/a/b")]),
    ("one made there again, for another file", |host| {
        vec![put(host, "/shared/a/b/d", "again")]
    }),
    ("a folder moved with all in it", |_| {
        vec![moved("/shared/a", "/shared/m/a")]
    }),
    ("another folder made where it was", |host| {
        vec![put(host, "/shared/a/e", "new")]
    }),
    ("a folder moved and changed in one commit", |host| {
        vec![
            moved("/shared/m/a", "/shared/n"),
            put(host, "/shared/n/e", "over"),
            removed("/shared/n/l"),
        ]
    }),
    ("a folder removed and made again in one commit", |host| {
        vec![removed("/shared/n/b"), put(host, "/shared/n/b/f", "f")]
    }),
    ("a file where a folder was", |host| {
        vec![put(host, "/shared/n/b", "a file")]
    }),
    ("a folder where a file was", |host| {
        vec![removed("/shared/n/b"), put(host, "/shared/n/b/g", "g")]
    }),
    ("a link where a folder was", |_| {
        vec![link("/shared/a", "n")]
    }),
    ("a folder with nothing in it", |_| {
        vec![Change::Mkdir {
            path: "/shared/empty".into(),
        }]
    }),
    ("a folder moved out of one that goes", |_| {
        vec![moved("/shared/n/b", "/shared/b"), removed("/shared/n")]
    }),
];

// two accounts by turns, so that whose a path is differs from what stands beside it
fn change_in_turn(host: &MockHost, turn: usize, changes: Changes) {
    let by = match turn % 2 {
        0 => ada(),
        _ => bo(),
    };
    commit(host, by, head(host), changes(host)).unwrap();
}

fn in_the_head(host: &MockHost) -> BTreeSet<String> {
    let query = Query::Find {
        prefix: "/".into(),
        at: None,
        page: PageRequest::every(),
    };
    let Reply::Listing { entries, .. } = ask(host, query).unwrap() else {
        panic!("not a listing")
    };
    entries.items.into_iter().map(|entry| entry.path).collect()
}

fn with_a_row(host: &MockHost) -> BTreeSet<String> {
    let rows = STANDS.all(&host.query(ada())).unwrap();
    rows.into_iter().map(|(path, _)| path).collect()
}

fn with_a_tree(host: &MockHost) -> Vec<String> {
    let rows = FOLDERS.all(&host.query(ada())).unwrap();
    rows.into_iter().map(|(path, _)| path).collect()
}

#[track_caller]
pub(super) fn rows_say_what_the_head_holds(host: &MockHost, after: &str) {
    let ctx = host.query(ada());
    let folders = Folders::of(&ctx);
    let head = Tree::Of(HEAD.get(&ctx).unwrap().unwrap().root, At::Head);
    for path in in_the_head(host).union(&with_a_row(host)) {
        let at = segments(path).unwrap();
        let by_its_rows = Tree::Now.node(&folders, &at).unwrap();
        let in_the_tree = head.node(&folders, &at).unwrap();
        assert_eq!(by_its_rows, in_the_tree, "{path}, after {after}");
        let by_its_rows = Tree::Now.itself(&folders, &at).unwrap();
        let in_the_tree = head.itself(&folders, &at).unwrap();
        assert_eq!(by_its_rows, in_the_tree, "{path}, after {after}");
    }
}

#[test]
fn rows_say_what_the_head_holds_whatever_a_commit_did_and_go_with_what_went() {
    let host = host();
    for (turn, (what, changes)) in HISTORY.into_iter().enumerate() {
        change_in_turn(&host, turn, changes);
        rows_say_what_the_head_holds(&host, what);
    }
    swept(&host);
    assert_eq!(with_a_row(&host), in_the_head(&host));
    assert_eq!(
        with_a_tree(&host),
        ["/shared", "/shared/b", "/shared/empty", "/shared/m"]
    );
}

#[test]
fn a_file_moved_to_where_a_folder_is_still_let_go_of_takes_that_folders_tree() {
    let host = host();
    let more_than_a_page = (0..=LET_GO_A_CALL).map(|n| format!("/shared/gone/a/{n}"));
    let mut first: Vec<Change> = more_than_a_page
        .map(|path| put(&host, &path, "a"))
        .collect();
    first.push(put(&host, "/shared/gone/in/f", "f"));
    first.push(put(&host, "/shared/kept/in", "a file"));
    change(&host, first);
    change(&host, vec![removed("/shared/gone")]);
    let waits = "/shared/gone/in".to_owned();
    assert!(
        with_a_tree(&host).contains(&waits),
        "a page did not reach it"
    );
    change(&host, vec![moved("/shared/kept", "/shared/gone")]);
    rows_say_what_the_head_holds(&host, "the move");
    swept(&host);
    assert_eq!(with_a_row(&host), in_the_head(&host));
    assert_eq!(with_a_tree(&host), ["/shared", "/shared/gone"]);
}

#[test]
fn a_folder_written_in_before_its_rows_followed_a_move_leaves_none_when_it_moves_on() {
    let host = host();
    let more_than_a_page = (0..2 * LET_GO_A_CALL).map(|n| format!("/shared/a/{n:03}"));
    let mut first: Vec<Change> = more_than_a_page
        .map(|path| put(&host, &path, "a"))
        .collect();
    first.push(put(&host, "/shared/a/last/in", "in"));
    change(&host, first);
    change(&host, vec![moved("/shared/a", "/shared/b")]);
    change(&host, vec![put(&host, "/shared/b/last/new", "new")]);
    rows_say_what_the_head_holds(&host, "a file in it");
    change(&host, vec![moved("/shared/b", "/shared/c")]);
    rows_say_what_the_head_holds(&host, "it moved on");
    swept(&host);
    assert_eq!(with_a_row(&host), in_the_head(&host));
    assert_eq!(
        with_a_tree(&host),
        ["/shared", "/shared/c", "/shared/c/last"]
    );
}

fn before_the_rows(host: &MockHost) {
    let ctx = host.exec(ada());
    for path in with_a_row(host) {
        STANDS.remove(&ctx, &path);
        FOLDERS.remove(&ctx, &path);
    }
    STANDS_WHOLE.remove(&ctx);
}

#[test]
fn a_walk_gives_older_entries_their_rows_whatever_is_committed_meanwhile() {
    let is_whole = |host: &MockHost| STANDS_WHOLE.get(&host.query(ada())).unwrap();
    for head_start in 1..=6 {
        let host = host();
        let last_in_order = (0..20).map(|n| put(&host, &format!("/shared/z/{n}"), "z"));
        change(&host, last_in_order.collect());
        let mut history = HISTORY.into_iter().enumerate();
        for (turn, (_, changes)) in history.by_ref().take(3) {
            change_in_turn(&host, turn, changes);
        }
        before_the_rows(&host);
        let mut past = None;
        for _ in 0..head_start {
            past = walk_on(&host.exec(ada()), past, 1).unwrap();
        }
        for (turn, (what, changes)) in history {
            assert!(past.is_some(), "the walk goes on: {what}");
            change_in_turn(&host, turn, changes);
            past = walk_on(&host.exec(ada()), past, 1).unwrap();
        }
        assert_eq!(is_whole(&host), None);
        while past.is_some() {
            past = walk_on(&host.exec(ada()), past, 1).unwrap();
        }
        assert_eq!(is_whole(&host), Some(true));
        rows_say_what_the_head_holds(&host, "the walk");
        let more = vec![
            removed("/shared/b"),
            put(&host, "/shared/b/h", "h"),
            moved("/shared/z", "/shared/y"),
        ];
        change(&host, more);
        rows_say_what_the_head_holds(&host, "a commit past the walk");
    }
}

#[test]
fn an_upgrade_gives_what_stands_its_rows() {
    let host = host();
    for (turn, (_, changes)) in HISTORY.into_iter().enumerate().take(3) {
        change_in_turn(&host, turn, changes);
    }
    swept(&host);
    before_the_rows(&host);
    moves::walked(|| host.exec(ada()), crate::upgrade::MOVES);
    assert_eq!(with_a_row(&host), in_the_head(&host));
    rows_say_what_the_head_holds(&host, "an upgrade");
}

fn stands(host: &MockHost, path: &str) -> (Option<BlobId>, Option<EntryInfo>) {
    crate::queries::stands(&host.query(ada()), path).unwrap()
}

fn stat(host: &MockHost, path: &str, at: Option<BlobId>) -> Option<EntryInfo> {
    let path = path.into();
    let Reply::Stat { entry, .. } = ask(host, Query::Stat { path, at }).unwrap() else {
        panic!("Stat answers Stat")
    };
    entry
}

#[test]
fn what_stands_is_named_by_a_snapshot_it_can_be_read_in_through_a_link_too() {
    let host = host();
    let first = vec![
        put(&host, "/shared/kept/plan.md", "plan"),
        link("/shared/link", "kept"),
    ];
    let first = change(&host, first);
    let elsewhere = change(&host, vec![put(&host, "/shared/other", "o")]);
    let through = ["/shared/kept", "/shared/link"];
    for folder in through {
        let plan = format!("{folder}/plan.md");
        for path in [folder, &plan] {
            let (named, entry) = stands(&host, path);
            assert_eq!(named, Some(first), "{path}");
            assert!(entry.is_some(), "{path}");
            assert_eq!(entry, stat(&host, path, named), "{path} as of then");
            assert_eq!(entry, stat(&host, path, None), "{path} now");
        }
        assert_eq!(text(&host, &plan, Some(first)).unwrap(), "plan");
        assert_eq!(names(&host, folder, Some(first)), ["/shared/kept/plan.md"]);
        let nothing = format!("{folder}/none.md");
        assert_eq!(stands(&host, &nothing), (Some(first), None));
    }
    let again = change(&host, vec![put(&host, "/shared/kept/plan.md", "again")]);
    for folder in through {
        let (named, entry) = stands(&host, &format!("{folder}/plan.md"));
        assert_eq!(named, Some(again));
        assert_eq!(entry.unwrap().path, "/shared/kept/plan.md");
        let folder_now = stands(&host, folder);
        assert_eq!(folder_now.0, Some(again), "a folder is what it holds");
    }
    let turned = change(&host, vec![link("/shared/link", "other")]);
    let (named, entry) = stands(&host, "/shared/link");
    assert_eq!(
        (named, entry.unwrap().path),
        (Some(turned), "/shared/other".into())
    );
    assert_eq!(stands(&host, "/shared/other").0, Some(elsewhere));
    change(&host, vec![link("/shared/link", "link")]);
    let of = |at: Option<BlobId>| text(&host, "/shared/link", at).unwrap_err().code;
    assert_eq!(of(None), code::INVALID_INPUT, "it goes round now");
    assert_eq!(of(Some(turned)), code::NOT_FOUND, "it led to a file then");
}

const ADA: &[u8] = b"ada";

fn on(chain: &MockChain, changes: Vec<Change>) -> BlobId {
    let head = || {
        let Reply::Head(head) = chain.query(PROGRAM, &Query::Head).unwrap() else {
            panic!("Head answers the head")
        };
        head.map(|row| row.id)
    };
    let op = Op::Commit {
        base: head(),
        message: "work".into(),
        changes,
    };
    run(chain, ADA, &op).unwrap();
    head().unwrap()
}

fn holds(chain: &MockChain, path: &str, text: &str) -> Change {
    let chunk = chain.put_blob(CHUNK, text.as_bytes().to_vec()).unwrap();
    Change::Put {
        path: path.into(),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size: text.len() as u64,
            chunks: vec![chunk],
        },
    }
}

fn about(path: &str, at: BlobId) -> Vec<Query> {
    let steps = || segments(path).unwrap();
    let page = PageRequest::every;
    vec![
        Query::Entries {
            paths: vec![path.into()],
        },
        Query::Stat {
            path: path.into(),
            at: Some(at),
        },
        Query::ChangedSince {
            path: path.into(),
            snapshot: at,
        },
        Query::LastChange { path: path.into() },
        Query::LastChanges {
            paths: vec![path.into()],
        },
        Query::Owner { path: path.into() },
        Query::Guarded { path: path.into() },
        Query::GuardKey { path: path.into() },
        Query::Sealed { path: path.into() },
        Query::LinkPreview {
            path: steps(),
            lines: 3,
        },
        Query::LinkPreviews(store::labels::LinkPreviews {
            paths: vec![steps()],
            page: page(),
        }),
        Query::LinkThings(store::things::LinkThings {
            paths: vec![steps()],
            page: page(),
        }),
        Query::LinkContents(store::contents::LinkContents {
            path: steps(),
            offset: 0,
            len: 10,
        }),
    ]
}

fn within(folder: &str, at: BlobId) -> Vec<Query> {
    let page = PageRequest::every;
    vec![
        Query::Folder {
            path: folder.into(),
            page: page(),
        },
        Query::Listing {
            path: folder.into(),
            page: page(),
        },
        Query::List {
            path: folder.into(),
            at: Some(at),
            page: page(),
        },
    ]
}

fn asked(chain: &MockChain, query: &Query) -> (Reply, Standing) {
    let (reply, standing) = chain.stand(|| chain.query::<Query, Reply>(PROGRAM, query));
    (
        reply.unwrap_or_else(|refused| panic!("{query:?}: {refused:?}")),
        standing,
    )
}

#[test]
fn a_commit_elsewhere_moves_no_row_that_a_question_about_a_path_read() {
    let chain = chain();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    STANDS_WHOLE.put(&ctx, &true);
    EXTENSION_WALK.put(&ctx, &ExtensionWalk::Done);
    drop(ctx);
    let first = vec![
        holds(&chain, "/shared/kept/plan.md", "the plan"),
        link("/shared/link", "kept"),
        holds(&chain, "/shared/beside/one.txt", "one"),
        holds(&chain, "/home/ada/two.txt", "two"),
    ];
    let first = on(&chain, first);
    let paths = [
        "/shared/kept",
        "/shared/kept/plan.md",
        "/shared/kept/none.md",
        "/shared/link",
        "/shared/link/plan.md",
        "/shared/none/at/all.md",
    ];
    let mut questions: Vec<Query> = paths.iter().flat_map(|path| about(path, first)).collect();
    questions.extend(within("/shared/kept", first));
    questions.extend(within("/shared/link", first));
    questions.push(Query::Read {
        path: "/shared/link/plan.md".into(),
        at: Some(first),
        offset: 0,
        len: 10,
    });
    questions.push(Query::Homes { accounts: vec![1] });
    questions.push(Query::LinksListed(store::things::LinksListed {
        page: PageRequest::every(),
    }));
    questions.push(Query::WithExtension {
        extension: "md".into(),
        page: PageRequest::every(),
    });
    let kept: Vec<_> = (questions.iter())
        .map(|query| (query, asked(&chain, query)))
        .collect();
    let by_the_trait: Vec<_> = (paths.iter())
        .map(|path| {
            let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
            let (stands, standing) = chain.stand(|| crate::queries::stands(&ctx, path).unwrap());
            (path, stands, standing)
        })
        .collect();
    let elsewhere: [(&str, Vec<Change>); 5] = [
        (
            "a new file",
            vec![holds(&chain, "/shared/beside/three.txt", "3")],
        ),
        (
            "a file written over",
            vec![holds(&chain, "/home/ada/two.txt", "2")],
        ),
        (
            "a file at a new path of its own",
            vec![holds(&chain, "/shared/new/deep/f.txt", "f")],
        ),
        (
            "a folder moved",
            vec![moved("/shared/beside", "/shared/new/beside")],
        ),
        ("a folder removed", vec![removed("/shared/new")]),
    ];
    for (what, changes) in elsewhere {
        on(&chain, changes);
        for (query, (reply, standing)) in &kept {
            let rows = chain.moved(standing);
            assert!(
                rows.is_empty(),
                "{what}, and {query:?} is asked again for {rows:?}"
            );
            assert_eq!(&asked(&chain, query).0, reply, "{what}: {query:?}");
        }
        for (path, stands, standing) in &by_the_trait {
            let rows = chain.moved(standing);
            assert!(
                rows.is_empty(),
                "{what}, and {path} is looked up again for {rows:?}"
            );
            let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
            assert_eq!(&crate::queries::stands(&ctx, path).unwrap(), stands);
        }
    }
    let whose_a_folder_is = Query::Owner {
        path: "/shared/kept".into(),
    };
    let (_, standing) = asked(&chain, &whose_a_folder_is);
    on(&chain, vec![holds(&chain, "/shared/kept/more.md", "more")]);
    let rows = chain.moved(&standing);
    assert!(rows.is_empty(), "a folder's owner stands on {rows:?}");
    let of_the_file = Query::Entries {
        paths: vec!["/shared/link/plan.md".into()],
    };
    let of_a_link = Query::Entries {
        paths: vec!["/shared/link".into()],
    };
    let of_nothing = Query::Entries {
        paths: vec!["/shared/none/at/all.md".into()],
    };
    let there = [
        (
            of_the_file,
            holds(&chain, "/shared/kept/plan.md", "another plan"),
        ),
        (of_a_link, link("/shared/link", "/home/ada")),
        (
            of_nothing,
            holds(&chain, "/shared/none/at/all.md", "there now"),
        ),
    ];
    for (query, there) in there {
        let (before, standing) = asked(&chain, &query);
        on(&chain, vec![there]);
        assert!(!chain.moved(&standing).is_empty(), "{query:?}");
        assert_ne!(asked(&chain, &query).0, before, "{query:?}");
    }
}

#[test]
fn a_file_shown_by_a_link_is_asked_again_as_it_changes_and_for_no_commit_elsewhere() {
    let plan = "/shared/kept/plan.md";
    let beside = "/shared/beside/one.txt";
    let chain = chain();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    STANDS_WHOLE.put(&ctx, &true);
    drop(ctx);
    let first = vec![
        holds(&chain, plan, "the plan"),
        holds(&chain, beside, "one"),
    ];
    on(&chain, first);
    let shown = || {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        let shown = <Files as Shareable>::shown(&ctx, "file", plan, None);
        shown.unwrap().expect("the file is shown")
    };
    let part = || {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        let part = <Files as Shareable>::file(&ctx, "file", plan, "1", 0);
        part.unwrap().expect("the file is read")
    };
    let (was_shown, of_shown) = chain.stand(shown);
    let (was_read, of_part) = chain.stand(part);
    assert_eq!(was_read.bytes, b"the plan");
    on(&chain, vec![holds(&chain, beside, "another")]);
    for (what, standing) in [("its name", &of_shown), ("its bytes", &of_part)] {
        let rows = chain.moved(standing);
        assert!(rows.is_empty(), "{what} is asked again for {rows:?}");
    }
    assert_eq!(shown(), was_shown);
    assert_eq!(part(), was_read);
    on(&chain, vec![holds(&chain, plan, "another plan")]);
    for (what, standing) in [("its name", &of_shown), ("its bytes", &of_part)] {
        assert!(!chain.moved(standing).is_empty(), "{what} moves with it");
    }
    assert_eq!(part().bytes, b"another plan");
}
