//! What leaves the tree lets go of its lines a page a commit and a page a booked call, whatever it
//! held, while the head keeps every object it reads, on lines of its own where a path is made
//! again before those are let go.
use ::program::ProgramId;

use super::*;
use crate::letting_go::LET_GO_A_CALL;
use crate::lines::{chunks as chunk_lines, first_named, left_for_good, of, own, went_out};
use crate::objects::put_file;
use crate::paths::{join, segments};
use crate::state::{
    BY_EXTENSION, COUNT, EXTENSION_OF, FOLLOWING, KEPT, LEAVING, LINED_AGAIN, Leaving, MOVED_TO,
    ON_LINES, Place, SWEEPING, Sweeping,
};

fn held_lines(host: &MockHost) -> BTreeMap<Vec<u8>, BlobId> {
    let files: ProgramId = PROGRAM.into();
    host.borrow()
        .lines
        .iter()
        .filter(|((holder, line), _)| *holder == files && line.starts_with(b"n"))
        .map(|((_, line), id)| (line.clone(), *id))
        .collect()
}

fn file(folder: &str, n: usize) -> String {
    format!("{folder}/{n}.md")
}

fn filled(host: &MockHost, folder: &str, files: usize, said: &str) -> Vec<Change> {
    (0..files)
        .map(|n| put(host, &file(folder, n), &format!("{said} {folder} {n}")))
        .collect()
}

fn change(host: &MockHost, changes: Vec<Change>) {
    commit(host, ada(), head(host), changes).unwrap();
}

fn removed(path: &str) -> Change {
    Change::Remove { path: path.into() }
}

fn moved(from: &str, to: &str) -> Change {
    Change::Move {
        from: from.into(),
        to: to.into(),
    }
}

fn booked(host: &MockHost) -> Option<u64> {
    let mut emitted = host.take_emissions();
    let scheduler = MockHost::role(abi::role::SCHEDULER);
    emitted.retain(|message| message.target == scheduler);
    let [message] = emitted.as_slice() else {
        assert!(emitted.is_empty(), "{emitted:?}");
        return None;
    };
    let scheduler_role::Op::Book {
        when: scheduler_role::When::Height(height),
        payload,
        ..
    } = abi::decode(&message.payload).unwrap()
    else {
        panic!("not booked for a height")
    };
    assert_eq!(abi::decode::<Op>(&payload).unwrap(), Op::SweepRemoved);
    Some(height)
}

fn sweep_at(host: &MockHost, height: u64) -> bool {
    let env = Env { height, ..ada() };
    host.attempt(|| Files::execute(&host.exec(env), Op::SweepRemoved))
        .unwrap();
    abi::decode(&host.take_output()).unwrap()
}

fn sweep(host: &MockHost) -> bool {
    sweep_at(host, ada().height)
}

fn swept(host: &MockHost) -> usize {
    let mut calls = 1;
    while sweep(host) {
        calls += 1;
    }
    let ctx = host.exec(ada());
    assert!(LEAVING.all(&ctx).unwrap().is_empty());
    assert!(FOLLOWING.all(&ctx).unwrap().is_empty());
    calls
}

fn head_entries(host: &MockHost) -> Vec<EntryInfo> {
    let query = Query::Find {
        prefix: "/".into(),
        at: None,
        page: PageRequest::every(),
    };
    let Reply::Listing { entries, .. } = ask(host, query).unwrap() else {
        panic!("not a listing")
    };
    entries.items
}

fn lines_the_head_reads(host: &MockHost) -> BTreeMap<Vec<u8>, BlobId> {
    let ctx = host.query(MockHost::env(PROGRAM));
    let Reply::Head(Some(head)) = ask(host, Query::Head).unwrap() else {
        panic!("no head")
    };
    let mut read = BTreeMap::from([(own(crate::lines::ROOT), head.root)]);
    for entry in head_entries(host) {
        let lines = of(&ctx, &segments(&entry.path).unwrap()).unwrap();
        match entry.node {
            Node::Symlink { .. } => {}
            Node::Dir { tree, .. } => {
                read.extend(pages_of(host, &lines, &tree));
                read.insert(own(&lines), tree);
            }
            Node::File { file, .. } => {
                let object = crate::objects::file_at(&ctx, &file, crate::objects::At::Head);
                for id in object.unwrap().chunks {
                    read.insert([chunk_lines(&lines), abi::encode(&id)].concat(), id);
                }
                read.insert(own(&lines), file);
            }
        }
    }
    read
}

fn the_head_is_held(host: &MockHost, when: &str) {
    let held = held_lines(host);
    for (line, id) in lines_the_head_reads(host) {
        assert_eq!(held.get(&line), Some(&id), "{when}: {line:?}");
        assert!(host.borrow().blobs.contains_key(&id), "{when}: {id:?}");
    }
}

fn only_the_head_is_held(host: &MockHost) {
    assert_eq!(held_lines(host), lines_the_head_reads(host));
    let ctx = host.exec(ada());
    let places = crate::places::Places::of(&ctx);
    let mut indexed: Vec<String> = EXTENSION_OF
        .all(&ctx)
        .unwrap()
        .into_iter()
        .map(|(kept, _)| places.path_of(&kept).unwrap().unwrap())
        .collect();
    let mut by_extension: Vec<String> = BY_EXTENSION
        .all(&ctx)
        .unwrap()
        .into_iter()
        .map(|((_, _, kept), _)| places.path_of(&kept).unwrap().unwrap())
        .collect();
    by_extension.sort();
    indexed.sort();
    let mut standing: Vec<String> = (head_entries(host).into_iter())
        .map(|entry| entry.path)
        .collect();
    standing.sort();
    assert_eq!(indexed, standing);
    let mut files: Vec<String> = head_entries(host)
        .into_iter()
        .filter(|entry| matches!(entry.node, Node::File { .. }) && entry.path.ends_with(".md"))
        .map(|entry| entry.path)
        .collect();
    files.sort();
    assert_eq!(by_extension, files);
}

fn found(host: &MockHost) -> Vec<String> {
    let query = Query::FindByExtension {
        extension: "md".into(),
        page: PageRequest::every(),
    };
    let Reply::Listing { entries, .. } = ask(host, query).unwrap() else {
        panic!("not a listing")
    };
    entries.items.into_iter().map(|entry| entry.path).collect()
}

#[test]
fn the_commit_that_moves_a_folder_does_the_same_work_whatever_the_folder_holds() {
    let work_of = |files: usize| {
        let host = host();
        let changes = (0..files)
            .map(|n| put(&host, &format!("/shared/big/note{n:04}.md"), "read me"))
            .collect();
        change(&host, changes);
        let shared = first_named(crate::lines::ROOT, "shared");
        let big = first_named(&shared, "big");
        let beneath = || {
            let mut lines = held_lines(&host);
            lines.retain(|line, _| line.starts_with(&big));
            lines
        };
        let before = beneath();
        host.take_emissions();
        host.borrow_mut().work = Default::default();
        change(&host, vec![moved("/shared/big", "/shared/other")]);
        let work = ::program::Work {
            blob_piece_bytes: 0,
            ..host.borrow().work
        };
        assert_eq!(before, beneath());
        assert_eq!(booked(&host), Some(ada().height + 1));
        let path = format!("/shared/other/note{:04}.md", files - 1);
        assert_eq!(text(&host, &path, None).unwrap(), "read me");
        ask(&host, Query::Stat { path, at: None }).unwrap();
        searches(&host, "/shared/other");
        work
    };
    assert_eq!(work_of(300), work_of(900));
}

#[track_caller]
fn searches(host: &MockHost, under: &str) {
    let mut files: Vec<_> = head_entries(host)
        .into_iter()
        .map(|entry| entry.path)
        .filter(|path| path.ends_with(".md"))
        .collect();
    files.sort();
    let mut by_kind = super::extensions::pages(host, "md", 37).concat();
    by_kind.sort();
    assert_eq!(by_kind, files);
    let prefix = format!("{}/", under.trim_end_matches('/'));
    files.retain(|path| path.starts_with(&prefix));
    let mut by_name = super::names::pages(host, "md", under, 37).concat();
    by_name.sort();
    assert_eq!(by_name, files);
}

fn while_rows_follow(host: &MockHost, under: &str) {
    the_head_is_held(host, under);
    super::waking::rows_say_what_the_head_holds(host, under);
    searches(host, "/");
    searches(host, under);
}

#[test]
fn two_folders_moved_in_one_commit_share_one_page_of_work() {
    let host = host();
    let mut first = filled(&host, "/shared/a", 180, "a");
    first.extend(filled(&host, "/shared/b", 205, "b"));
    change(&host, first);
    change(
        &host,
        vec![
            moved("/shared/a", "/shared/deeper/one"),
            moved("/shared/b", "/shared/other"),
        ],
    );
    while_rows_follow(&host, "/shared/deeper");
    while_rows_follow(&host, "/shared/other");
    swept(&host);
    while_rows_follow(&host, "/shared/deeper");
    while_rows_follow(&host, "/shared/other");
    only_the_head_is_held(&host);
}

#[test]
fn folders_can_trade_places_and_move_again_before_the_first_page_has_been_followed_by_the_next() {
    let host = host();
    let mut first = filled(&host, "/shared/a", 180, "a");
    first.extend(filled(&host, "/shared/b", 205, "b"));
    change(&host, first);
    change(&host, vec![moved("/shared/a", "/shared/deeper/one")]);
    while_rows_follow(&host, "/shared/deeper");
    change(&host, vec![moved("/shared/b", "/shared/a")]);
    change(&host, vec![moved("/shared/deeper/one", "/shared/b")]);
    while_rows_follow(&host, "/shared/b");
    assert_eq!(
        text(&host, "/shared/a/95.md", None).unwrap(),
        "b /shared/b 95"
    );
    change(
        &host,
        vec![
            moved("/shared/b", "/shared/c"),
            put(&host, "/shared/c/0.md", "same commit"),
        ],
    );
    change(
        &host,
        vec![
            put(&host, "/shared/b/0.md", "new"),
            put(&host, "/shared/c/00.md", "during"),
        ],
    );
    assert_eq!(text(&host, "/shared/c/0.md", None).unwrap(), "same commit");
    while_rows_follow(&host, "/shared/b");
    while sweep(&host) {
        searches(&host, "/shared/c");
    }
    while_rows_follow(&host, "/shared/a");
    only_the_head_is_held(&host);
}

#[test]
fn a_moved_folder_can_go_back_and_its_parent_can_move_while_rows_follow_both() {
    let host = host();
    change(&host, filled(&host, "/shared/a/in", 250, "a"));
    change(&host, vec![moved("/shared/a/in", "/shared/a/out")]);
    change(&host, vec![moved("/shared/a/out", "/shared/a/in")]);
    change(&host, vec![moved("/shared/a", "/shared/b")]);
    while_rows_follow(&host, "/shared/b/in");
    change(&host, vec![removed("/shared/b")]);
    change(&host, vec![put(&host, "/shared/a/in/9.md", "new")]);
    while_rows_follow(&host, "/shared/a");
    swept(&host);
    only_the_head_is_held(&host);
    while_rows_follow(&host, "/shared/a");
}

#[test]
fn a_file_moved_out_keeps_its_chunks_when_the_folder_above_its_old_parent_goes() {
    let host = host();
    let contents = "x".repeat(CHUNK_SIZE as usize + 13);
    let mut first = filled(&host, "/shared/a/in", 149, "a");
    first.push(put(&host, "/shared/a/in/more/large.md", &contents));
    first.push(Change::Symlink {
        path: "/shared/a/latest".into(),
        target: "in/more/large.md".into(),
    });
    change(&host, first);
    change(&host, vec![moved("/shared/a", "/shared/b")]);
    assert_eq!(
        text(&host, "/shared/b/latest", None).unwrap().len(),
        contents.len()
    );
    change(
        &host,
        vec![moved("/shared/b/in/more/large.md", "/shared/still.md")],
    );
    change(&host, vec![removed("/shared/b")]);
    swept(&host);
    while_rows_follow(&host, "/shared");
    assert_eq!(
        text(&host, "/shared/still.md", None).unwrap().len(),
        contents.len()
    );
    change(&host, vec![removed("/shared/still.md")]);
    swept(&host);
    only_the_head_is_held(&host);
    assert!(LEAVING.all(&host.exec(ada())).unwrap().is_empty());
}

#[test]
fn a_folder_can_move_into_one_that_was_taken_out_of_it() {
    let host = host();
    let mut first = filled(&host, "/shared/a/in", 140, "in");
    first.push(put(&host, "/shared/a/one.md", "one"));
    change(&host, first);
    change(&host, vec![moved("/shared/a/in", "/shared/b")]);
    change(&host, vec![moved("/shared/a", "/shared/b/a")]);
    while_rows_follow(&host, "/shared/b");
    change(&host, vec![removed("/shared/b/a")]);
    swept(&host);
    while_rows_follow(&host, "/shared/b");
    change(&host, vec![removed("/shared/b")]);
    swept(&host);
    only_the_head_is_held(&host);
}

#[test]
fn the_commit_that_removes_a_folder_lets_go_of_one_page_whatever_the_folder_held() {
    let work_of = |files: usize| {
        let host = host();
        let mut changes = filled(&host, "/shared/big", files, "v1");
        changes.push(put(&host, "/shared/kept", "k"));
        commit(&host, ada(), None, changes).unwrap();
        host.take_emissions();
        let before = held_lines(&host).len();
        let done = |host: &MockHost| {
            let state = host.borrow();
            (state.work.sets, state.work.deletes, state.work.blob_gets)
        };
        let started = done(&host);
        change(&host, vec![removed("/shared/big")]);
        assert_eq!(names(&host, "/shared", None), ["/shared/kept"]);
        let next = Some(ada().height + 1);
        assert_eq!(booked(&host), next, "the rest is booked a block later");
        let ended = done(&host);
        (
            before - held_lines(&host).len(),
            ended.0 - started.0,
            ended.1 - started.1,
            ended.2 - started.2,
        )
    };
    let small = work_of(300);
    assert_eq!(small.0 as u64, LET_GO_A_CALL);
    assert_eq!(small, work_of(900));
}

#[test]
fn a_removed_folder_is_let_go_a_page_a_call_until_nothing_of_it_is_held() {
    let host = host();
    let mut changes = filled(&host, "/shared/big", 300, "v1");
    changes.extend(filled(&host, "/shared/big/inner/deep", 200, "v1"));
    changes.push(put(&host, "/shared/kept.md", "k"));
    commit(&host, ada(), None, changes).unwrap();
    change(&host, vec![removed("/shared/big")]);
    host.take_emissions();
    the_head_is_held(&host, "while it is let go");
    let folders_above_a_file = 3;
    let mut held = held_lines(&host).len();
    let mut height = ada().height;
    loop {
        height += 1;
        let any_left = sweep_at(&host, height);
        let next = any_left.then_some(height + 1);
        assert_eq!(
            booked(&host),
            next,
            "a call books the next while any is left"
        );
        let now = held_lines(&host).len();
        assert!((held - now) as u64 <= LET_GO_A_CALL + folders_above_a_file);
        held = now;
        if !any_left {
            break;
        }
    }
    only_the_head_is_held(&host);
    assert_eq!(found(&host), ["/shared/kept.md"]);
    assert!(!sweep(&host), "nothing is left to let go");
    assert_eq!(booked(&host), None);
}

#[test]
fn a_path_made_again_while_it_is_let_go_keeps_all_that_is_put_there() {
    let host = host();
    let folder = "/shared/big";
    commit(&host, ada(), None, filled(&host, folder, 300, "v1")).unwrap();
    for round in ["v1", "v2", "v3"] {
        change(&host, vec![removed(folder)]);
        assert!(
            found(&host).is_empty(),
            "{round}: what was removed is found no more"
        );
        change(&host, filled(&host, folder, 40, round));
        the_head_is_held(&host, round);
        sweep(&host);
        change(&host, filled(&host, folder, 300, round));
        the_head_is_held(&host, round);
        assert_eq!(found(&host).len(), 300);
    }
    while sweep(&host) {
        the_head_is_held(&host, "as the rest is let go");
        assert_eq!(found(&host).len(), 300);
    }
    only_the_head_is_held(&host);
    for n in [0, 39, 40, 299] {
        let said = text(&host, &file(folder, n), None).unwrap();
        assert_eq!(said, format!("v3 {folder} {n}"));
    }
    change(&host, vec![removed(folder)]);
    swept(&host);
    only_the_head_is_held(&host);
    let ctx = host.exec(ada());
    assert!(LINED_AGAIN.all(&ctx).unwrap().is_empty());
    assert!(ON_LINES.all(&ctx).unwrap().is_empty());
    assert!(KEPT.all(&ctx).unwrap().is_empty());
    assert!(MOVED_TO.all(&ctx).unwrap().is_empty());
}

#[test]
fn what_a_removed_folder_held_stands_nowhere_though_the_folders_above_it_are_gone_first() {
    let once_moved = (
        ["/shared/p/f", "/shared/k"],
        vec![
            ("/shared/p/f", "/shared/f"),
            ("/shared/p", "/shared/k/p"),
            ("/shared/k", "/shared/f/k"),
        ],
        ["/shared/f/k", "/shared/f"],
    );
    let never_moved = (
        ["/shared/x", "/shared/x/g/t"],
        vec![("/shared/x/g", "/shared/g"), ("/shared/x", "/shared/g/t/x")],
        ["/shared/g/t", "/shared/g"],
    );
    for (made, moves, removes) in [once_moved, never_moved] {
        for are_in_one_commit in [false, true] {
            let host = host();
            let ctx = host.exec(ada());
            let [beside, folder] = made;
            let path = beside.into();
            change(&host, vec![Change::Mkdir { path }]);
            change(&host, filled(&host, folder, 40, "gone"));
            change(&host, vec![put(&host, "/shared/kept.md", "kept")]);
            for (from, to) in &moves {
                change(&host, vec![moved(from, to)]);
            }
            searches(&host, "/");
            let each = if are_in_one_commit { 2 } else { 1 };
            for removes in removes.chunks(each) {
                change(&host, removes.iter().map(|path| removed(path)).collect());
            }
            assert_eq!(LEAVING.all(&ctx).unwrap().len(), 1, "one is still let go");
            loop {
                searches(&host, "/");
                searches(&host, "/shared");
                if !sweep(&host) {
                    break;
                }
            }
            only_the_head_is_held(&host);
            assert!(KEPT.all(&ctx).unwrap().is_empty());
            assert!(MOVED_TO.all(&ctx).unwrap().is_empty());
        }
    }
}

#[test]
fn a_folder_removed_above_one_still_let_go_costs_its_commit_a_page_too() {
    let host = host();
    let mut changes = filled(&host, "/shared/a/big", 600, "v1");
    changes.push(put(&host, "/shared/a/small.md", "s"));
    commit(&host, ada(), None, changes).unwrap();
    change(&host, vec![removed("/shared/a/big")]);
    let before = held_lines(&host).len();
    change(&host, vec![removed("/shared/a")]);
    let let_go = before - held_lines(&host).len();
    assert!(let_go as u64 <= LET_GO_A_CALL, "{let_go}");
    assert!(swept(&host) > 2);
    only_the_head_is_held(&host);
}

#[test]
fn a_file_is_let_go_a_page_of_its_chunks_a_call() {
    let host = host();
    commit(&host, ada(), None, vec![put(&host, "/shared/x", "x")]).unwrap();
    let ctx = host.exec(ada());
    let upload = host.exec(MockHost::env("upload"));
    let chunks: Vec<BlobId> = (0..600u32)
        .map(|n| {
            upload
                .blob_put(HashKind::Sha256, CHUNK, n.to_be_bytes())
                .unwrap()
        })
        .collect();
    let object = FileObj {
        size: CHUNK_SIZE * chunks.len() as u64,
        chunks: chunks.clone(),
        meta: BTreeMap::new(),
    };
    let shared = first_named(crate::lines::ROOT, "shared");
    let lines = first_named(&shared, "huge");
    let id = put_file(&ctx, abi::encode(&object), &lines).unwrap();
    for chunk in &chunks {
        upload.blob_release(*chunk);
    }
    let leaving = Leaving {
        path: "/shared/huge".into(),
        node: Node::File {
            file: id,
            size: object.size,
            exec: false,
        },
        next: Place::default(),
    };
    LEAVING.put(&ctx, &lines, &leaving);
    let its_lines = chunks.len() as u64 + 1;
    for call in 1..=its_lines / LET_GO_A_CALL {
        assert!(sweep(&host));
        let held = held_lines(&host);
        let left = held.keys().filter(|line| line.starts_with(&lines));
        assert_eq!(left.count() as u64, its_lines - call * LET_GO_A_CALL);
    }
    assert!(!sweep(&host));
    assert!(!host.borrow().blobs.contains_key(&id));
    assert!(
        chunks
            .iter()
            .all(|id| !host.borrow().blobs.contains_key(id))
    );
    only_the_head_is_held(&host);
}

#[test]
fn a_moved_folder_reads_where_it_landed_while_its_rows_follow() {
    let host = host();
    commit(&host, ada(), None, filled(&host, "/shared/d", 300, "v1")).unwrap();
    change(&host, vec![moved("/shared/d", "/shared/m")]);
    the_head_is_held(&host, "moved");
    change(&host, vec![moved("/shared/m", "/shared/d")]);
    the_head_is_held(&host, "moved back");
    while sweep(&host) {
        the_head_is_held(&host, "as the rest is let go");
    }
    only_the_head_is_held(&host);
    let said = text(&host, "/shared/d/299.md", None).unwrap();
    assert_eq!(said, "v1 /shared/d 299");
}

#[test]
fn a_commit_writing_over_more_files_than_a_page_reads_as_written_and_ends_on_the_heads_lines() {
    let host = host();
    commit(&host, ada(), None, filled(&host, "/shared/d", 300, "v1")).unwrap();
    change(&host, filled(&host, "/shared/d", 300, "v2"));
    the_head_is_held(&host, "written over");
    swept(&host);
    only_the_head_is_held(&host);
    for n in 0..300 {
        let said = text(&host, &file("/shared/d", n), None).unwrap();
        assert_eq!(said, format!("v2 /shared/d {n}"));
    }
}

fn call_never_ran(host: &MockHost, seen: u64) {
    let at = ada().height;
    SWEEPING.put(
        &host.exec(ada()),
        &Sweeping {
            at,
            seen,
            given: abi::open::Later(0),
        },
    );
}

fn marked_before_an_older_build_wrote_there(host: &MockHost, folder: &str) {
    let ctx = host.exec(ada());
    let path = segments(folder).unwrap();
    let standing = head_entries(host);
    let entry = standing.iter().find(|entry| entry.path == folder).unwrap();
    let leaving = Leaving {
        path: join(&path),
        node: entry.node.clone(),
        next: Place::default(),
    };
    LEAVING.put(&ctx, &of(&ctx, &path).unwrap(), &leaving);
    call_never_ran(host, 0);
}

#[test]
fn what_an_older_build_wrote_on_the_lines_of_a_removed_folder_is_never_let_go() {
    let written_there = || {
        let host = host();
        commit(&host, ada(), None, filled(&host, "/shared/d", 3, "v1")).unwrap();
        marked_before_an_older_build_wrote_there(&host, "/shared/d");
        host
    };
    let called = written_there();
    let held = held_lines(&called);
    assert!(!sweep(&called));
    assert_eq!(held_lines(&called), held);

    let committed = written_there();
    change(&committed, vec![put(&committed, "/shared/e", "e")]);
    assert!(LEAVING.all(&committed.exec(ada())).unwrap().is_empty());
    the_head_is_held(&committed, "after a commit");
}

fn an_older_build_commits(host: &MockHost, changes: Vec<Change>) {
    let ctx = host.exec(ada());
    let rows = LEAVING.all(&ctx).unwrap();
    let seen = SWEEPING.get(&ctx).unwrap().unwrap().seen;
    for (lines, _) in &rows {
        LEAVING.remove(&ctx, lines);
        left_for_good(&ctx, lines).unwrap();
    }
    change(host, changes);
    for (lines, leaving) in &rows {
        LEAVING.put(&ctx, lines, leaving);
        went_out(&ctx, lines);
    }
    call_never_ran(host, seen);
}

#[test]
fn a_row_left_of_a_removed_file_is_never_answered_though_nothing_is_being_let_go() {
    let with_rows_left = || {
        let host = host();
        commit(&host, ada(), None, filled(&host, "/shared/d", 300, "v1")).unwrap();
        change(&host, vec![removed("/shared/d")]);
        let new = put(&host, "/shared/d/new.md", "new");
        an_older_build_commits(&host, vec![new]);
        assert!(!sweep(&host), "what the older build wrote over is dropped");
        assert!(EXTENSION_OF.all(&host.exec(ada())).unwrap().len() > 1);
        the_head_is_held(&host, "after the older build");
        assert_eq!(found(&host), ["/shared/d/new.md"]);
        host
    };
    let removed_again = with_rows_left();
    change(&removed_again, vec![removed("/shared/d")]);
    assert!(found(&removed_again).is_empty());
    assert_eq!(
        held_lines(&removed_again),
        lines_the_head_reads(&removed_again)
    );

    let moved_away = with_rows_left();
    change(&moved_away, vec![moved("/shared/d", "/shared/m")]);
    assert_eq!(found(&moved_away), ["/shared/m/new.md"]);
    the_head_is_held(&moved_away, "after it moved");
    change(&moved_away, vec![removed("/shared/m")]);
    swept(&moved_away);
    assert!(found(&moved_away).is_empty());
    assert_eq!(held_lines(&moved_away), lines_the_head_reads(&moved_away));
}

#[test]
fn what_no_build_wrote_over_is_let_go_after_an_older_build_ran() {
    let host = host();
    let mut changes = filled(&host, "/shared/big", 300, "v1");
    changes.push(put(&host, "/shared/kept.md", "k"));
    commit(&host, ada(), None, changes).unwrap();
    change(&host, vec![removed("/shared/big")]);
    let removed_by = COUNT.get(&host.exec(ada())).unwrap().unwrap();
    change(&host, vec![put(&host, "/shared/else.md", "e")]);
    call_never_ran(&host, removed_by);
    host.take_emissions();
    change(&host, vec![put(&host, "/shared/kept.md", "k2")]);
    let next = Some(ada().height + 1);
    assert_eq!(booked(&host), next, "the next commit books the call again");
    swept(&host);
    only_the_head_is_held(&host);
}

#[test]
fn a_call_that_runs_late_lets_go_of_all_that_left_a_path_made_again_meanwhile() {
    let host = host();
    let folder = "/shared/big";
    commit(&host, ada(), None, filled(&host, folder, 300, "v1")).unwrap();
    change(&host, vec![removed(folder)]);
    change(&host, filled(&host, folder, 3, "v2"));
    let height = ada().height + 9;
    assert!(sweep_at(&host, height));
    swept(&host);
    only_the_head_is_held(&host);
}

#[test]
fn commits_a_block_book_one_call_between_them() {
    let host = host();
    let mut changes = filled(&host, "/shared/a", 300, "v1");
    changes.extend(filled(&host, "/shared/b", 300, "v1"));
    commit(&host, ada(), None, changes).unwrap();
    host.take_emissions();
    let next = ada().height + 1;
    change(&host, vec![removed("/shared/a")]);
    assert_eq!(booked(&host), Some(next));
    change(&host, vec![removed("/shared/b")]);
    assert_eq!(booked(&host), None);
    assert!(sweep(&host));
    assert_eq!(booked(&host), None, "the call booked goes on with both");
    assert!(sweep_at(&host, next));
    assert_eq!(booked(&host), Some(next + 1));
}

struct Turns(u64);

impl Turns {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

fn stands(host: &MockHost, path: &str) -> bool {
    head_entries(host).iter().any(|entry| entry.path == path)
}

#[test]
fn whatever_commits_and_calls_come_in_any_order_the_head_is_held_and_at_the_end_nothing_else_is() {
    let folders = ["/s/a", "/s/a/in", "/s/b", "/s/b/in"];
    for seed in 1..=4 {
        let host = host();
        let mut turns = Turns(seed);
        let first = vec![Change::Mkdir { path: "/s".into() }];
        commit(&host, ada(), None, first).unwrap();
        for turn in 0..40 {
            let folder = folders[turns.below(folders.len())];
            let other = folders[turns.below(folders.len())];
            let act = turns.below(8);
            let changes = match act {
                0 | 1 => {
                    let files = 20 + turns.below(180);
                    filled(&host, folder, files, &format!("turn {turn}"))
                }
                2 if stands(&host, folder) => vec![removed(folder)],
                3 => vec![put(
                    &host,
                    &file(folder, turns.below(200)),
                    &format!("{turn}"),
                )],
                4 if stands(&host, folder) => vec![
                    put(&host, &file(folder, 0), &format!("{turn}")),
                    removed(folder),
                    put(&host, "/s/c.md", &format!("{turn}")),
                ],
                5 if stands(&host, folder) => vec![put(&host, folder, "a file now")],
                6 => vec![moved(folder, other)],
                _ => {
                    sweep(&host);
                    Vec::new()
                }
            };
            if !changes.is_empty() {
                let op = Op::Commit {
                    base: head(&host),
                    message: String::new(),
                    changes,
                };
                let _ = host.attempt(|| Files::execute(&host.exec(ada()), op));
                host.take_output();
            }
            searches(&host, "/");
            the_head_is_held(&host, &format!("seed {seed}, turn {turn}, act {act}"));
        }
        swept(&host);
        only_the_head_is_held(&host);
    }
}

#[test]
fn the_build_before_moves_on_the_same_lines_cannot_commit_or_sweep_them() {
    const BEFORE: store::Item<(u64, u64)> = store::Item::new("sweeping");
    let host = host();
    let ctx = host.exec(ada());
    change(&host, filled(&host, "/shared/d", 100, "d"));
    let seen = COUNT.get(&ctx).unwrap().unwrap();
    BEFORE.put(&ctx, &(ada().height, seen));
    assert_eq!(SWEEPING.get(&ctx).unwrap().unwrap().given.0, 0);
    change(&host, vec![moved("/shared/d", "/shared/m")]);
    assert!(BEFORE.get(&ctx).is_err());
    swept(&host);
    assert_eq!(SWEEPING.get(&ctx).unwrap().unwrap().at, 0);
    assert!(BEFORE.get(&ctx).is_err());
    only_the_head_is_held(&host);
}

#[test]
fn lines_set_apart_by_an_older_build_move_and_leave_too() {
    let host = host();
    let ctx = host.exec(ada());
    change(&host, filled(&host, "/shared/a", 7, "old"));
    let at = segments("/shared/a").unwrap();
    let first = of(&ctx, &at).unwrap();
    let mut again = first.clone();
    again.extend([0xff, 0xff]);
    for (line, id) in held_lines(&host) {
        if let Some(end) = line.strip_prefix(first.as_slice()) {
            ctx.blob_hold_on(id, [again.as_slice(), end].concat())
                .unwrap();
        }
    }
    LINED_AGAIN.put(&ctx, &first, &2);
    ctx.blob_release_lines(own(&first));
    assert_eq!(of(&ctx, &at).unwrap(), again);
    only_the_head_is_held(&host);
    change(&host, vec![moved("/shared/a", "/shared/b")]);
    change(&host, filled(&host, "/shared/a", 5, "new"));
    searches(&host, "/");
    assert_eq!(
        text(&host, "/shared/b/2.md", None).unwrap(),
        "old /shared/a 2"
    );
    change(&host, vec![removed("/shared/a"), removed("/shared/b")]);
    swept(&host);
    only_the_head_is_held(&host);
    assert!(LINED_AGAIN.all(&ctx).unwrap().is_empty());
    assert!(ON_LINES.all(&ctx).unwrap().is_empty());
    assert!(MOVED_TO.all(&ctx).unwrap().is_empty());
    assert!(KEPT.all(&ctx).unwrap().is_empty());
}
