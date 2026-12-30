//! Removed pages natively over `program::MockHost`: a removal takes its page alone, one from before
//! that still hides the pages its rows put under it, no answer names those parents, and the upgrade
//! that lets them go gives each hidden page a removal of its own; and a page brought back stands as
//! it was, for whoever could remove it, from the list of what that account removed.
use ::program::{Env, Error, MockHost, Program, QueryCtx};

use crate::state::{ALONE, PAGES, REMOVED, REMOVED_NEWEST_FIRST, SPOT, TREE};
use crate::*;

const ADA: u64 = 1;
const BO: u64 = 2;

fn env(account: u64) -> Env {
    Env {
        height: 10,
        ..MockHost::env(PROGRAM).signed([account as u8; 32], Some(account))
    }
}

fn run(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    Pages::execute(&host.exec(env(account)), op)
}

fn make(host: &MockHost, account: u64, page: PageId, place: Place) {
    let made = Op::CreatePage {
        page,
        place,
        parent: None,
        title: format!("page {page}"),
    };
    run(host, account, made).unwrap();
}

fn put_under_as_a_build_before_did(host: &MockHost, page: PageId, parent: PageId) {
    let ctx = host.exec(env(ADA));
    let mut row = PAGES.get(&ctx, &page).unwrap().unwrap();
    row.parent = Some(parent);
    PAGES.put(&ctx, &page, &row);
}

fn four_pages(host: &MockHost) {
    make(host, ADA, 30, Place::Shared);
    make(host, ADA, 10, Place::Shared);
    make(host, BO, 20, Place::Shared);
    make(host, BO, 40, Place::Shared);
    put_under_as_a_build_before_did(host, 40, 10);
}

fn found(host: &MockHost, page: PageId) -> Option<Page> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let Reply::Page(found) = Pages::query(&ctx, Query::Page { page }).unwrap() else {
        panic!()
    };
    found
}

fn removed_before_the_cut(host: &MockHost, page: PageId) {
    run(host, ADA, Op::RemovePage { page }).unwrap();
    ALONE.remove(&host.exec(env(ADA)), &page);
}

fn live(host: &MockHost, pages: &[PageId]) -> Vec<PageId> {
    (pages.iter().copied())
        .filter(|page| found(host, *page).is_some())
        .collect()
}

#[test]
fn a_removal_from_before_hides_every_page_under_it_and_no_answer_names_a_parent() {
    let host = MockHost::default();
    four_pages(&host);
    make(&host, ADA, 50, Place::Shared);
    put_under_as_a_build_before_did(&host, 50, 40);
    make(&host, ADA, 60, Place::Shared);
    put_under_as_a_build_before_did(&host, 60, 30);
    removed_before_the_cut(&host, 10);
    let every = [10, 20, 30, 40, 50, 60];
    assert_eq!(live(&host, &every), [20, 30, 60]);
    assert_eq!(
        pages_of(&host, Place::Shared, every.to_vec()),
        [20, 30, 60],
        "a list leaves the hidden pages out"
    );

    assert_eq!(found(&host, 60).unwrap().parent, None);
    let listed = listed(&host, Place::Shared, every.to_vec());
    assert!(listed.iter().all(|row| row.page.parent.is_none()));
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let asked = Query::Behind {
        account: BO,
        place: Place::Shared,
        list: PageRequest::every(),
    };
    let Reply::Unread(unread) = Pages::query(&ctx, asked).unwrap() else {
        panic!()
    };
    assert!(unread.items.iter().all(|row| row.page.parent.is_none()));

    let ctx = host.exec(env(BO));
    for (page, parent) in [(10, None), (40, Some(10)), (50, Some(40)), (60, Some(30))] {
        let position = vec![page as u8];
        TREE.put(&ctx, &(None, parent, position.clone()), &page);
        SPOT.put(&ctx, &page, &position);
    }
    let mut beside_a_workspace = env(BO);
    let roles = &mut beside_a_workspace.roles;
    *roles = (roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(
            hierarchy_trait::NAME.to_owned(),
            "workspace-tree".to_owned(),
        )])
        .collect();
    let run = || host.exec(beside_a_workspace.clone());
    moves::walked(run, crate::upgrade::MOVES);
    assert_eq!(
        live(&host, &every),
        [20, 30, 60],
        "what was hidden stays so"
    );
    let ctx = host.exec(env(BO));
    for (page, row) in PAGES.all(&ctx).unwrap() {
        assert_eq!(row.parent, None, "page {page}");
        assert_eq!(REMOVED.has(&ctx, &page), [10, 40, 50].contains(&page));
    }
    for gone in ["tree/", "spot/"] {
        assert!(
            ctx.scan(::program::Range::prefix(gone)).is_empty(),
            "{gone}"
        );
    }
}

#[test]
fn a_removal_takes_its_page_alone_whatever_was_removed_before() {
    let host = MockHost::default();
    four_pages(&host);
    removed_before_the_cut(&host, 10);
    make(&host, BO, 60, Place::Shared);
    put_under_as_a_build_before_did(&host, 60, 20);
    run(&host, BO, Op::RemovePage { page: 20 }).unwrap();
    assert_eq!(live(&host, &[20, 40, 60]), [60]);
}

fn at(height: u64, account: u64) -> Env {
    Env {
        height,
        time: height * 1_000,
        ..env(account)
    }
}

fn asked(host: &MockHost, query: Query) -> Reply {
    Pages::query(&host.query(MockHost::env(PROGRAM)), query).unwrap()
}

fn removed_by(host: &MockHost, account: u64, list: PageRequest) -> PageRows<RemovedPage> {
    match asked(host, Query::Removed { account, list }) {
        Reply::Removed(removed) => removed,
        other => panic!("{other:?}"),
    }
}

fn who_removed(host: &MockHost, page: PageId) -> Option<u64> {
    match asked(host, Query::RemovedBy { page }) {
        Reply::RemovedBy(account) => account,
        other => panic!("{other:?}"),
    }
}

fn every_removed(host: &MockHost, account: u64) -> Vec<PageId> {
    let every = removed_by(host, account, PageRequest::every());
    every.items.iter().map(|removed| removed.page).collect()
}

fn back(host: &MockHost, account: u64, page: PageId) -> Result<(), Error> {
    host.attempt(|| Pages::execute(&host.exec(env(account)), Op::BringBack { page }))
}

#[test]
fn a_page_brought_back_stands_with_all_it_held_and_is_found_and_edited_again() {
    let host = MockHost::default();
    make(&host, ADA, 10, Place::Shared);
    let written = Op::WriteMarkdown {
        page: 10,
        parent: None,
        after: None,
        tag: 1,
        text: "the harbour at noon".into(),
    };
    run(&host, BO, written).unwrap();
    let kept = Op::Freeze {
        page: 10,
        note: "before".into(),
        marks: Vec::new(),
    };
    run(&host, ADA, kept).unwrap();
    let list = PageRequest::every;
    let as_it_is_read = || {
        [
            Query::Page { page: 10 },
            Query::Blocks {
                page: 10,
                list: list(),
            },
            Query::Versions {
                page: 10,
                list: list(),
            },
            Query::Titles {
                place: Place::Shared,
                list: list(),
            },
            Query::Search {
                place: Place::Shared,
                text: "harbour".into(),
                list: list(),
            },
            Query::Discussable {
                kind: "page".into(),
                id: "10".into(),
            },
        ]
        .map(|query| asked(&host, query))
    };
    let before = as_it_is_read();
    run(&host, ADA, Op::RemovePage { page: 10 }).unwrap();
    assert_ne!(as_it_is_read(), before);

    back(&host, ADA, 10).unwrap();
    assert_eq!(as_it_is_read(), before);
    let retitled = Op::Reword {
        page: 10,
        tag: 2,
        changes: vec![Rewording {
            block: TITLE,
            find: "page 10".into(),
            with: "the harbour".into(),
        }],
    };
    run(&host, BO, retitled).unwrap();
}

#[test]
fn whoever_removes_a_page_brings_it_back_and_nobody_else() {
    let host = crate::tests::among_accounts();
    make(&host, ADA, 10, Place::Shared);
    make(&host, BO, 20, Place::Home(BO));
    for (page, theirs, anothers) in [(10, ADA, BO), (20, BO, ADA)] {
        run(&host, theirs, Op::RemovePage { page }).unwrap();
        let refused = back(&host, anothers, page).unwrap_err();
        assert_eq!(refused.code, ::program::code::UNAUTHORIZED);
        assert!(live(&host, &[page]).is_empty());
        assert_eq!(who_removed(&host, page), Some(theirs));
        back(&host, theirs, page).unwrap();
        assert_eq!(live(&host, &[page]), [page]);
        assert_eq!(who_removed(&host, page), None);
    }
    assert_eq!(who_removed(&host, 30), None);
    let never_made = back(&host, ADA, 30).unwrap_err();
    assert_eq!(never_made.code, ::program::code::NOT_FOUND);
}

#[test]
fn a_page_brought_back_twice_stands_once_and_may_be_removed_again() {
    let host = MockHost::default();
    make(&host, ADA, 10, Place::Shared);
    run(&host, ADA, Op::RemovePage { page: 10 }).unwrap();
    back(&host, ADA, 10).unwrap();
    host.take_emitted();
    back(&host, ADA, 10).unwrap();
    assert!(host.take_emitted().is_empty(), "nothing is said twice");
    assert!(every_removed(&host, ADA).is_empty());
    run(&host, ADA, Op::RemovePage { page: 10 }).unwrap();
    assert_eq!(every_removed(&host, ADA), [10]);
}

#[test]
fn each_account_is_told_what_it_removed_the_last_first_a_page_at_a_time() {
    let host = MockHost::default();
    for page in [10, 20, 30] {
        make(&host, ADA, page, Place::Shared);
    }
    make(&host, BO, 40, Place::Shared);
    make(&host, ADA, 50, Place::Home(ADA));
    for (height, account, page) in [
        (11, ADA, 20),
        (12, BO, 40),
        (13, ADA, 50),
        (14, ADA, 10),
        (15, ADA, 30),
    ] {
        let removal = Op::RemovePage { page };
        Pages::execute(&host.exec(at(height, account)), removal).unwrap();
    }
    assert_eq!(every_removed(&host, ADA), [30, 10, 50, 20]);
    assert_eq!(every_removed(&host, BO), [40]);

    let first = removed_by(&host, ADA, PageRequest::first(3));
    let last_of_it = RemovedPage {
        page: 50,
        title: "page 50".into(),
        height: 13,
        time: Some(13_000),
    };
    assert_eq!(first.items.last(), Some(&last_of_it));
    let list = PageRequest {
        after: first.next,
        limit: Some(3),
    };
    let rest = removed_by(&host, ADA, list);
    assert_eq!(rest.items.len(), 1);
    assert_eq!(rest.next, None);

    back(&host, ADA, 10).unwrap();
    assert_eq!(every_removed(&host, ADA), [30, 50, 20]);
}

#[test]
fn the_upgrade_lists_what_was_removed_before_and_what_a_removal_from_before_hid() {
    let host = MockHost::default();
    four_pages(&host);
    removed_before_the_cut(&host, 10);
    run(&host, ADA, Op::RemovePage { page: 30 }).unwrap();
    let ctx = host.exec(env(ADA));
    for (row, _) in REMOVED_NEWEST_FIRST.all(&ctx).unwrap() {
        REMOVED_NEWEST_FIRST.remove(&ctx, &row);
    }
    assert!(every_removed(&host, ADA).is_empty());

    let mut beside_a_workspace = env(BO);
    let roles = &mut beside_a_workspace.roles;
    *roles = (roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(hierarchy::ROLE.to_owned(), "workspace-tree".to_owned())])
        .collect();
    moves::walked(
        || host.exec(beside_a_workspace.clone()),
        crate::upgrade::MOVES,
    );
    assert_eq!(every_removed(&host, ADA), [10, 30]);
    assert_eq!(every_removed(&host, BO), [40], "hidden under page 10");
    assert_eq!(who_removed(&host, 40), Some(BO));
    back(&host, ADA, 10).unwrap();
    assert_eq!(live(&host, &[10, 40]), [10]);
    back(&host, BO, 40).unwrap();
    assert_eq!(live(&host, &[10, 40]), [10, 40]);
}

fn listed(host: &MockHost, place: Place, pages: Vec<PageId>) -> Vec<Listed> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let asked = Query::PagesOf {
        place,
        pages,
        list: PageRequest::every(),
    };
    let Reply::Pages(listed) = Pages::query(&ctx, asked).unwrap() else {
        panic!()
    };
    listed.items
}

fn pages_of(host: &MockHost, place: Place, pages: Vec<PageId>) -> Vec<PageId> {
    (listed(host, place, pages).into_iter())
        .map(|listed| listed.page.id)
        .collect()
}

#[test]
fn pages_of_reads_the_live_pages_asked_of_a_place_in_the_order_asked() {
    let host = MockHost::default();
    four_pages(&host);
    make(&host, ADA, 60, Place::Home(ADA));
    assert_eq!(
        pages_of(&host, Place::Shared, vec![40, 99, 20]),
        [40, 20],
        "in the order asked; a page that is not there is left out"
    );
    run(&host, ADA, Op::RemovePage { page: 10 }).unwrap();
    assert_eq!(
        pages_of(&host, Place::Shared, vec![10, 40, 30]),
        [40, 30],
        "a removed page is left out"
    );
    assert!(
        pages_of(&host, Place::Shared, vec![60]).is_empty(),
        "a page of another place is left out"
    );
}

/// The op that takes a page away, which pages undoes where it lists what was removed.
fn taken_away(host: &MockHost, account: u64, tail: &[&str]) -> Option<Op> {
    let by_the_workspace = MockHost::env(PROGRAM).from_program("workspace-tree", None);
    let tail: Vec<String> = tail.iter().map(|part| (*part).to_owned()).collect();
    let ctx = host.query(by_the_workspace);
    let removal = <Pages as resource_trait::Resources>::removal(&ctx, &tail, account).unwrap()?;
    assert_eq!(removal.leaves, resource_trait::Leaves::AWayBack);
    Some(abi::decode(&removal.op).unwrap())
}

#[test]
fn whoever_may_remove_a_page_is_told_the_op_that_does_and_nobody_else_is() {
    let host = MockHost::default();
    make(&host, ADA, 10, Place::Shared);
    make(&host, BO, 20, Place::Home(BO));
    let removes = Op::RemovePage { page: 10 };
    assert_eq!(taken_away(&host, ADA, &["10"]), Some(removes));
    assert_eq!(taken_away(&host, BO, &["10"]), None);
    let removes = Op::RemovePage { page: 20 };
    assert_eq!(taken_away(&host, BO, &["20"]), Some(removes.clone()));
    run(&host, BO, removes).unwrap();
    for tail in [&["20"][..], &["30"], &["a page"], &["10", "4"], &[]] {
        assert_eq!(taken_away(&host, BO, tail), None);
        assert_eq!(taken_away(&host, ADA, tail), None);
    }
}
