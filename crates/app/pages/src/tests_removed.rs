//! Removed pages natively over `program::MockHost`: a removal takes its page alone, one from before
//! that still hides the pages its rows put under it, and no answer names those parents.
use ::program::{Env, Error, MockHost, Program, QueryCtx};

use std::collections::BTreeSet;

use crate::state::{ALONE, BLOCKS, OPEN_BLOCK, PAGES, REMOVED};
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

#[test]
fn written_names_the_pages_whose_row_title_or_removal_a_block_wrote() {
    let keys = vec![
        PAGES.key(&7u64),
        BLOCKS.key(&(8u64, TITLE)),
        BLOCKS.key(&(9u64, 3u64)),
        REMOVED.key(&10u64),
        OPEN_BLOCK.key(&(7u64, 4u64)),
        OPEN_BLOCK.key(&(8u64, 5u64)),
    ];
    assert_eq!(written::pages(&keys), BTreeSet::from([7, 8, 10]));
    assert_eq!(written::editing(&keys, 7), BTreeSet::from([4]));
}
