//! A level an earlier build kept with its folders apart from its entries: it reads as it will once
//! moved, before its walk, page by page of it and after, and every op leaves the same rows whether
//! the walk went before it or after. So does one a build that knew only the one order has since changed.
use ::program::{Env, Error, ExecCtx, MockHost, Origin, Program};
use store::PageRequest;

use crate::levels::into_one_order_page;
use crate::state::{BY_NAME, ENTRIES, FOLDERS, LEVELS, NAMED, ORDER};
use crate::*;

const TECH: u64 = 21;
const ROOM: &str = "chat/general";
const PAGE: &str = "@ducktape-industries/pages/1796975457";
const SUB_PAGE: &str = "@ducktape-industries/pages/1796975458";
const TASK: &str = "@ducktape-industries/task/7";
const MOVED_PAGE: &str = "@ducktape-industries/pages/1796975459";
const SAME_PLACE: &str = "@ducktape-industries/pages/1796975460";
const IN_THE_DELETED: [&str; 3] = [
    "@ducktape-industries/pages/1796975461",
    "@ducktape-industries/pages/1796975462",
    "@ducktape-industries/pages/1796975463",
];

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

fn rename(host: &MockHost, folder: FolderId, name: &str) {
    let name = name.into();
    send(host, Op::RenameFolder { folder, name });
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
    for word in BY_NAME.scan(&ctx, BY_NAME.prefix_of(&())).unwrap() {
        BY_NAME.remove(&ctx, &word);
    }
}

fn as_it_was() -> (MockHost, FolderId, FolderId) {
    let (host, design, notes) = workspace();
    kept_apart_as_before(&host);
    (host, design, notes)
}

fn filed_by_a_build_of_one_order(host: &MockHost, address: &str, parent: Parent) {
    let ctx = run(host);
    let key = crate::address::read(address).unwrap().key();
    let row = ENTRIES.get(&ctx, &key).unwrap().unwrap();
    let held_by = crate::rules::holder(&parent).unwrap();
    let child = Child::Entry(address.into());
    ORDER.insert(&ctx, &(held_by, row.position.clone(), child));
    ENTRIES.put(&ctx, &key, &Entry { parent, ..row });
}

fn deleted_by_a_build_of_one_order(host: &MockHost, folder: FolderId) {
    let ctx = run(host);
    let row = FOLDERS.get(&ctx, &folder).unwrap().unwrap();
    NAMED.remove(&ctx, &(row.parent, row.name, folder));
    FOLDERS.remove(&ctx, &folder);
}

fn as_a_build_of_one_order_left_it() -> (MockHost, FolderId, FolderId) {
    let (host, design, notes) = workspace();
    let gone = make(&host, "gone", None, Spot::First);
    file(&host, MOVED_PAGE, Parent::Top, Spot::Last);
    file(&host, SAME_PLACE, Parent::Top, Spot::Last);
    for address in IN_THE_DELETED {
        let registration = Registration {
            address: address.into(),
            members: Vec::new(),
            under: None,
        };
        let env = Env {
            origin: Origin::Program("ducktape-industries/pages".into()),
            ..env()
        };
        let resources = vec![registration];
        host.attempt(|| Hierarchy::execute(&host.exec(env), Op::Register { resources }))
            .unwrap();
        file(&host, address, Parent::Folder(gone), Spot::Last);
    }
    kept_apart_as_before(&host);
    filed_by_a_build_of_one_order(&host, MOVED_PAGE, Parent::Folder(notes));
    filed_by_a_build_of_one_order(&host, SAME_PLACE, Parent::Top);
    deleted_by_a_build_of_one_order(&host, gone);
    (host, design, notes)
}

fn ungrouped(host: &MockHost) -> Vec<String> {
    let query = Query::Ungrouped {
        program: "ducktape-industries/pages".into(),
        page: PageRequest::every(),
    };
    let Reply::Ungrouped(page) = Hierarchy::query(&host.query(env()), query).unwrap() else {
        panic!("Ungrouped answers Ungrouped")
    };
    page.items
}

fn each_place_is_kept_once(host: &MockHost) {
    let ctx = run(host);
    let in_order = ORDER.scan(&ctx, ORDER.prefix_of(&())).unwrap();
    let mut children: Vec<_> = in_order.iter().map(|row| format!("{:?}", row.2)).collect();
    children.sort();
    let placed = children.len();
    children.dedup();
    assert_eq!(children.len(), placed, "one child in two places");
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
    let mut place = None;
    while let Some(next) = into_one_order_page(&run(&host), place, 1).unwrap() {
        place = Some(next);
        assert_eq!(read(), before);
    }
    assert_eq!(read(), before);
    let left = LEVELS.scan(&run(&host), LEVELS.prefix_of(&())).unwrap();
    assert!(left.is_empty(), "{left:?}");
    each_place_is_kept_once(&host);
}

#[test]
fn a_row_a_build_of_one_order_left_behind_counts_nowhere_before_during_or_after_the_walk() {
    let (host, design, notes) = as_a_build_of_one_order_left_it();
    let places = [Parent::Top, Parent::Folder(design), Parent::Folder(notes)];
    let read = || places.each_ref().map(|place| level(&host, place));
    let before = read();
    assert_eq!(
        names(&before[0]),
        ["design", "notes", ROOM, PAGE, SAME_PLACE]
    );
    assert_eq!(names(&before[1]), [TASK]);
    assert_eq!(names(&before[2]), [MOVED_PAGE]);
    let mut place = None;
    while let Some(next) = into_one_order_page(&run(&host), place, 1).unwrap() {
        place = Some(next);
        assert_eq!(read(), before);
    }
    assert_eq!(read(), before);
    let left = LEVELS.scan(&run(&host), LEVELS.prefix_of(&())).unwrap();
    assert!(left.is_empty(), "{left:?}");
    each_place_is_kept_once(&host);
    assert_eq!(
        ungrouped(&host),
        IN_THE_DELETED,
        "what sat in a deleted folder is filed nowhere"
    );
}

#[test]
fn a_folder_renamed_before_the_walk_keeps_its_place_during_and_after_it() {
    for kept in [as_it_was, as_a_build_of_one_order_left_it] {
        let (host, design, notes) = kept();
        rename(&host, notes, "minutes");
        let places = [Parent::Top, Parent::Folder(design), Parent::Folder(notes)];
        let read = || places.each_ref().map(|place| level(&host, place));
        let renamed = read();
        assert_eq!(names(&renamed[0])[..2], ["design", "minutes"]);
        let mut place = None;
        while let Some(next) = into_one_order_page(&run(&host), place, 1).unwrap() {
            place = Some(next);
            assert_eq!(read(), renamed);
        }
        assert_eq!(read(), renamed);
        each_place_is_kept_once(&host);
    }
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
        rename(host, notes, "minutes");
        let addresses = vec![PAGE.to_owned()];
        send(host, Op::Unfile { addresses });
        send(host, Op::DeleteFolder { folder: design });
        let renamed = host.attempt(|| Hierarchy::renamed(&run(host), "chat", "rooms/chat"));
        renamed.unwrap();
        file(host, TASK, Parent::Top, Spot::Last);
        for filed in [MOVED_PAGE, SAME_PLACE] {
            file(host, filed, Parent::Folder(first), Spot::Last);
        }
        let addresses = vec![SAME_PLACE.to_owned()];
        send(host, Op::Unfile { addresses });
    };
    let walk = |host: &MockHost| moves::walked(|| run(host), crate::upgrade::MOVES);
    for kept in [as_it_was, as_a_build_of_one_order_left_it] {
        let (walked, design, notes) = kept();
        walk(&walked);
        every_op(&walked, design, notes);
        let (unwalked, design, notes) = kept();
        every_op(&unwalked, design, notes);
        let shown = |host: &MockHost| level(host, &Parent::Top);
        assert_eq!(shown(&unwalked), shown(&walked));
        walk(&unwalked);
        each_place_is_kept_once(&unwalked);
        assert_eq!(unwalked.borrow().state, walked.borrow().state);
    }
}
