//! A level an earlier build kept with its folders apart from its entries: it reads as it will once
//! moved, before its walk, page by page of it and after, and every op leaves the same rows whether
//! the walk went before it or after.
use ::program::{Env, Error, ExecCtx, MockHost, Program};
use store::PageRequest;

use crate::levels::into_one_order_page;
use crate::state::{ENTRIES, FOLDERS, LEVELS, ORDER};
use crate::*;

const TECH: u64 = 21;
const ROOM: &str = "chat/general";
const PAGE: &str = "@ducktape-industries/pages/1796975457";
const SUB_PAGE: &str = "@ducktape-industries/pages/1796975458";
const TASK: &str = "@ducktape-industries/task/7";

fn env() -> Env {
    Env {
        height: 77,
        ..MockHost::env(PROGRAM)
    }
}

fn run(host: &MockHost) -> ExecCtx {
    host.exec(env())
}

fn send(host: &MockHost, op: Op) {
    let env = env().signed(b"key-21".to_vec(), Some(TECH));
    let sent: Result<(), Error> = host.attempt(|| Hierarchy::execute(&host.exec(env), op));
    sent.unwrap();
}

fn make(host: &MockHost, name: &str, parent: Option<FolderId>, spot: Spot) -> FolderId {
    let op = Op::CreateFolder {
        name: name.into(),
        description: String::new(),
        parent,
        spot,
    };
    send(host, op);
    abi::decode(&host.borrow().output).unwrap()
}

fn file(host: &MockHost, address: &str, parent: Parent, spot: Spot) {
    let filings = vec![Filing {
        address: address.into(),
        parent,
        spot,
    }];
    send(host, Op::File { filings });
}

fn level(host: &MockHost, parent: &Parent) -> Vec<Placed> {
    let mut after = None;
    let mut level = Vec::new();
    loop {
        let query = Query::Level {
            parent: parent.clone(),
            page: PageRequest {
                after,
                limit: Some(1),
            },
        };
        let Reply::Level(page) = Hierarchy::query(&host.query(env()), query).unwrap() else {
            panic!("Level answers Level")
        };
        level.extend(page.items);
        after = page.next;
        if after.is_none() {
            return level;
        }
    }
}

fn names(level: &[Placed]) -> Vec<&str> {
    level
        .iter()
        .map(|placed| match placed {
            Placed::Folder(folder) => folder.name.as_str(),
            Placed::Entry(entry) => entry.address.as_str(),
        })
        .collect()
}

fn workspace() -> (MockHost, FolderId, FolderId) {
    let host = MockHost::default();
    crate::tests::renamed(&host, &[]);
    let design = make(&host, "design", None, Spot::Last);
    file(&host, ROOM, Parent::Top, Spot::Last);
    let notes = make(&host, "notes", None, Spot::Last);
    file(&host, PAGE, Parent::Top, Spot::Last);
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last);
    file(&host, TASK, Parent::Folder(design), Spot::Last);
    (host, design, notes)
}

fn kept_apart_as_before(host: &MockHost) {
    let ctx = run(host);
    for row in ORDER.scan(&ctx, ORDER.prefix_of(&())).unwrap() {
        ORDER.remove(&ctx, &row);
        let (held_by, position, child) = row;
        let list = match child {
            Child::Folder(_) => 0,
            Child::Entry(_) => 1,
        };
        LEVELS.insert(&ctx, &(held_by, list, position, child));
    }
}

fn as_it_was() -> (MockHost, FolderId, FolderId) {
    let (host, design, notes) = workspace();
    kept_apart_as_before(&host);
    (host, design, notes)
}

fn each_place_is_kept_once(host: &MockHost) {
    let ctx = run(host);
    let in_order = ORDER.scan(&ctx, ORDER.prefix_of(&())).unwrap();
    for (_, position, child) in in_order {
        let kept = match &child {
            Child::Folder(folder) => FOLDERS.get(&ctx, folder).unwrap().unwrap().position,
            Child::Entry(address) => {
                let key = crate::address::read(address).unwrap().key();
                ENTRIES.get(&ctx, &key).unwrap().unwrap().position
            }
        };
        assert_eq!(kept, position, "{child:?}");
    }
}

#[test]
fn a_level_kept_apart_reads_the_same_before_during_and_after_its_walk() {
    let (host, design, _) = as_it_was();
    let places = [
        Parent::Top,
        Parent::Folder(design),
        Parent::Entry(PAGE.into()),
    ];
    let read = || places.each_ref().map(|place| level(&host, place));
    let before = read();
    assert_eq!(names(&before[0]), ["design", "notes", ROOM, PAGE]);
    assert_eq!(names(&before[1]), [TASK]);
    assert_eq!(names(&before[2]), [SUB_PAGE]);
    while into_one_order_page(&run(&host), 1).unwrap() {
        assert_eq!(read(), before);
    }
    assert_eq!(read(), before);
    let left = LEVELS.scan(&run(&host), LEVELS.prefix_of(&())).unwrap();
    assert!(left.is_empty(), "{left:?}");
    each_place_is_kept_once(&host);
}

#[test]
fn every_op_leaves_the_same_rows_before_the_walk_and_after_it() {
    let every_op = |host: &MockHost, design: FolderId, notes: FolderId| {
        let first = make(host, "first", None, Spot::First);
        let after_notes = Spot::After(Child::Folder(notes));
        file(host, "chat/after-notes", Parent::Top, after_notes);
        let before_room = Spot::Before(Child::Entry(ROOM.into()));
        file(host, "chat/before-room", Parent::Top, before_room);
        file(host, ROOM, Parent::Folder(first), Spot::Last);
        let move_design = Op::MoveFolder {
            folder: design,
            parent: Some(notes),
            spot: Spot::Last,
        };
        send(host, move_design);
        let describe = Op::DescribeFolder {
            folder: notes,
            description: "what was said".into(),
        };
        send(host, describe);
        let addresses = vec![PAGE.to_owned()];
        send(host, Op::Unfile { addresses });
        send(host, Op::DeleteFolder { folder: design });
        let renamed = host.attempt(|| Hierarchy::renamed(&run(host), "chat", "rooms/chat"));
        renamed.unwrap();
        file(host, TASK, Parent::Top, Spot::Last);
    };
    let walk = |host: &MockHost| moves::walked(|| run(host), crate::upgrade::MOVES);
    let (walked, design, notes) = as_it_was();
    walk(&walked);
    every_op(&walked, design, notes);
    let (unwalked, design, notes) = as_it_was();
    every_op(&unwalked, design, notes);
    let shown = |host: &MockHost| level(host, &Parent::Top);
    assert_eq!(shown(&unwalked), shown(&walked));
    walk(&unwalked);
    each_place_is_kept_once(&unwalked);
    assert_eq!(unwalked.borrow().state, walked.borrow().state);
}
