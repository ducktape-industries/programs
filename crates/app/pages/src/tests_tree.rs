//! pages' tree natively over `program::MockHost`: a page made goes last among its siblings, a move
//! puts it where it is asked or is refused, a removal hides the pages under it only where it did
//! when it was written, and IndexTree places the pages made before.
use ::program::{Env, Error, MockHost, Program, QueryCtx, code};

use std::collections::BTreeSet;

use crate::state::{ALONE, BLOCKS, OPEN_BLOCK, PAGES, REMOVED, SPOT, TREE};
use crate::*;

const ADA: u64 = 1;
const BO: u64 = 2;

fn env(account: u64, height: u64) -> Env {
    Env {
        height,
        ..MockHost::env(PROGRAM).signed([account as u8; 32], Some(account))
    }
}

fn run(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    Pages::execute(&host.exec(env(account, 10)), op)
}

fn make(host: &MockHost, account: u64, page: PageId, place: Place, parent: Option<PageId>) {
    let made = Op::CreatePage {
        page,
        place,
        parent,
        title: format!("page {page}"),
    };
    run(host, account, made).unwrap();
}

fn move_page(
    host: &MockHost,
    account: u64,
    page: PageId,
    parent: Option<PageId>,
    after: Option<PageId>,
) -> Result<(), Error> {
    run(
        host,
        account,
        Op::MovePage {
            page,
            parent,
            after,
        },
    )
}

fn tree(host: &MockHost, place: Place) -> Vec<(Option<PageId>, PageId)> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let asked = Query::Tree {
        place,
        list: PageRequest::every(),
    };
    let Reply::Pages(listed) = Pages::query(&ctx, asked).unwrap() else {
        panic!()
    };
    listed
        .items
        .into_iter()
        .map(|listed| (listed.page.parent, listed.page.id))
        .collect()
}

fn under(host: &MockHost, parent: Option<PageId>) -> Vec<PageId> {
    tree(host, Place::Shared)
        .into_iter()
        .filter(|(above, _)| *above == parent)
        .map(|(_, page)| page)
        .collect()
}

fn found(host: &MockHost, page: PageId) -> Option<Page> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let Reply::Page(found) = Pages::query(&ctx, Query::Page { page }).unwrap() else {
        panic!()
    };
    found
}

fn four_pages(host: &MockHost) {
    make(host, ADA, 30, Place::Shared, None);
    make(host, ADA, 10, Place::Shared, None);
    make(host, BO, 20, Place::Shared, None);
    make(host, BO, 40, Place::Shared, Some(10));
}

fn forget_the_tree(host: &MockHost) {
    let ctx = host.exec(env(ADA, 50));
    for (key, _) in TREE.all(&ctx).unwrap() {
        TREE.remove(&ctx, &key);
    }
    for (key, _) in SPOT.all(&ctx).unwrap() {
        SPOT.remove(&ctx, &key);
    }
}

fn walk(host: &MockHost, op: fn(PageRequest) -> Op, limit: u64) -> usize {
    let mut calls = 0;
    let mut after = None;
    loop {
        let asked = op(PageRequest::resume(after, limit));
        Pages::execute(&host.exec(env(BO, 60)), asked).unwrap();
        calls += 1;
        after = abi::decode::<Option<Vec<u8>>>(&host.take_output()).unwrap();
        if after.is_none() {
            return calls;
        }
    }
}

fn removed_before_the_cut(host: &MockHost, page: PageId) {
    run(host, ADA, Op::RemovePage { page }).unwrap();
    ALONE.remove(&host.exec(env(ADA, 10)), &page);
}

fn index_tree(list: PageRequest) -> Op {
    Op::IndexTree { list }
}

#[test]
fn a_page_made_goes_last_among_its_siblings_and_the_tree_reads_them_in_order() {
    let host = MockHost::default();
    four_pages(&host);
    assert_eq!(under(&host, None), [30, 10, 20]);
    assert_eq!(under(&host, Some(10)), [40]);
    make(&host, ADA, 50, Place::Shared, Some(10));
    assert_eq!(under(&host, Some(10)), [40, 50]);
}

#[test]
fn a_move_puts_a_page_where_it_is_asked_with_the_pages_under_it() {
    let host = MockHost::default();
    four_pages(&host);
    move_page(&host, BO, 20, None, None).unwrap();
    assert_eq!(under(&host, None), [20, 30, 10]);
    move_page(&host, BO, 30, Some(10), Some(40)).unwrap();
    assert_eq!(under(&host, None), [20, 10]);
    assert_eq!(under(&host, Some(10)), [40, 30]);
    assert_eq!(found(&host, 30).and_then(|row| row.parent), Some(10));
    move_page(&host, ADA, 10, Some(20), None).unwrap();
    assert_eq!(under(&host, None), [20]);
    assert_eq!(under(&host, Some(20)), [10]);
    assert_eq!(under(&host, Some(10)), [40, 30]);
}

#[test]
fn a_move_under_itself_into_another_place_or_after_a_page_elsewhere_is_refused() {
    let host = MockHost::default();
    four_pages(&host);
    make(&host, ADA, 60, Place::Home(ADA), None);
    let before = tree(&host, Place::Shared);
    let refused = |result: Result<(), Error>| result.unwrap_err().code;
    assert_eq!(
        refused(move_page(&host, ADA, 10, Some(10), None)),
        code::INVALID_INPUT
    );
    assert_eq!(
        refused(move_page(&host, ADA, 10, Some(40), None)),
        code::INVALID_INPUT
    );
    assert_eq!(
        refused(move_page(&host, ADA, 20, Some(60), None)),
        code::INVALID_INPUT
    );
    assert_eq!(
        refused(move_page(&host, ADA, 30, None, Some(40))),
        code::INVALID_INPUT
    );
    assert_eq!(
        refused(move_page(&host, ADA, 30, Some(99), None)),
        code::NOT_FOUND
    );
    assert_eq!(
        refused(move_page(&host, BO, 60, None, None)),
        code::UNAUTHORIZED
    );
    assert_eq!(tree(&host, Place::Shared), before);
    run(&host, ADA, Op::RemovePage { page: 10 }).unwrap();
    assert_eq!(
        refused(move_page(&host, BO, 20, Some(10), None)),
        code::NOT_FOUND
    );
    assert_eq!(under(&host, None), [30, 20]);
    assert_eq!(
        under(&host, Some(10)),
        [40],
        "a page under a removed one stays: the removed page alone leaves"
    );
    move_page(&host, BO, 40, None, None).unwrap();
    assert_eq!(under(&host, None), [40, 30, 20]);
}

#[test]
fn a_removal_with_no_alone_row_hides_every_page_under_it_from_the_first_read() {
    let host = MockHost::default();
    four_pages(&host);
    make(&host, ADA, 50, Place::Shared, Some(40));
    removed_before_the_cut(&host, 10);
    assert!(found(&host, 10).is_none());
    assert!(
        found(&host, 40).is_none(),
        "the page under it, with no walk run"
    );
    assert!(found(&host, 50).is_none(), "and the page under that one");
    assert!(found(&host, 20).is_some());
    assert!(found(&host, 30).is_some());
    assert_eq!(
        pages_of(&host, Place::Shared, vec![10, 20, 30, 40, 50]),
        [20, 30],
        "a list leaves the hidden pages out"
    );
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    assert!(
        !REMOVED.has(&ctx, &40),
        "hidden by the removal above, as when it was written, not by a row of its own"
    );
}

#[test]
fn a_page_a_removal_with_no_alone_row_hides_is_neither_moved_out_nor_given_a_page() {
    let host = MockHost::default();
    four_pages(&host);
    make(&host, ADA, 50, Place::Shared, Some(40));
    removed_before_the_cut(&host, 10);
    let moved_out = move_page(&host, BO, 40, None, None).unwrap_err();
    assert_eq!(moved_out.code, code::NOT_FOUND);
    let moved_out = move_page(&host, ADA, 50, Some(30), None).unwrap_err();
    assert_eq!(moved_out.code, code::NOT_FOUND);
    let made_under = Op::CreatePage {
        page: 60,
        place: Place::Shared,
        parent: Some(40),
        title: "page 60".into(),
    };
    let made_under = run(&host, BO, made_under).unwrap_err();
    assert_eq!(made_under.code, code::NOT_FOUND);
    assert!(found(&host, 40).is_none(), "still hidden after the tries");
    assert!(found(&host, 50).is_none());
}

#[test]
fn a_removal_with_an_alone_row_takes_its_page_alone_whatever_was_removed_before() {
    let host = MockHost::default();
    four_pages(&host);
    removed_before_the_cut(&host, 10);
    make(&host, BO, 60, Place::Shared, Some(20));
    run(&host, BO, Op::RemovePage { page: 20 }).unwrap();
    assert!(
        found(&host, 40).is_none(),
        "a removal from before still takes the page under it"
    );
    assert!(found(&host, 20).is_none());
    assert!(
        found(&host, 60).is_some(),
        "a page under one removed since stays"
    );
}

#[test]
fn index_tree_places_the_pages_made_before_the_tree_in_id_order_a_call_at_a_time() {
    let host = MockHost::default();
    four_pages(&host);
    make(&host, ADA, 60, Place::Home(ADA), None);
    forget_the_tree(&host);
    assert!(tree(&host, Place::Shared).is_empty());
    assert_eq!(walk(&host, index_tree, 2), 3);
    assert_eq!(under(&host, None), [10, 20, 30]);
    assert_eq!(under(&host, Some(10)), [40]);
    assert_eq!(tree(&host, Place::Home(ADA)), [(None, 60)]);
    move_page(&host, ADA, 30, None, None).unwrap();
    let placed = tree(&host, Place::Shared);
    walk(&host, index_tree, 10);
    assert_eq!(tree(&host, Place::Shared), placed);
    assert_eq!(under(&host, None), [30, 10, 20]);
}

fn spots(host: &MockHost, asked: Query) -> Vec<(PageId, Option<PageId>)> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let Reply::Spots(spots) = Pages::query(&ctx, asked).unwrap() else {
        panic!()
    };
    (spots.items.into_iter())
        .map(|spot| (spot.listed.page.id, spot.listed.page.parent))
        .collect()
}

fn spots_of(place: Place, pages: Vec<PageId>) -> Query {
    Query::SpotsOf {
        place,
        pages,
        list: PageRequest::every(),
    }
}

#[test]
fn spots_read_the_tree_each_with_its_spot_and_spots_of_reads_the_pages_asked_alone() {
    let host = MockHost::default();
    four_pages(&host);
    let whole = Query::Spots {
        place: Place::Shared,
        list: PageRequest::every(),
    };
    let tree: Vec<_> = (tree(&host, Place::Shared).into_iter())
        .map(|(parent, page)| (page, parent))
        .collect();
    assert_eq!(spots(&host, whole), tree);
    let asked = spots_of(Place::Shared, vec![40, 99, 20]);
    assert_eq!(
        spots(&host, asked),
        [(40, Some(10)), (20, None)],
        "in the order asked; a page that is not there is left out"
    );
    run(&host, ADA, Op::RemovePage { page: 10 }).unwrap();
    let asked = spots_of(Place::Shared, vec![10, 40, 30]);
    assert_eq!(
        spots(&host, asked),
        [(40, Some(10)), (30, None)],
        "a removed page alone is left out"
    );
}

fn pages_of(host: &MockHost, place: Place, pages: Vec<PageId>) -> Vec<PageId> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let asked = Query::PagesOf {
        place,
        pages,
        list: PageRequest::every(),
    };
    let Reply::Pages(listed) = Pages::query(&ctx, asked).unwrap() else {
        panic!()
    };
    (listed.items.into_iter())
        .map(|listed| listed.page.id)
        .collect()
}

#[test]
fn pages_of_reads_the_live_pages_asked_of_a_place_in_the_order_asked() {
    let host = MockHost::default();
    four_pages(&host);
    make(&host, ADA, 60, Place::Home(ADA), None);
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
fn written_names_the_pages_whose_row_title_removal_or_spot_a_block_wrote() {
    let keys = vec![
        PAGES.key(&7u64),
        BLOCKS.key(&(8u64, TITLE)),
        BLOCKS.key(&(9u64, 3u64)),
        REMOVED.key(&10u64),
        SPOT.key(&11u64),
        OPEN_BLOCK.key(&(7u64, 4u64)),
        OPEN_BLOCK.key(&(8u64, 5u64)),
    ];
    assert_eq!(written::pages(&keys), BTreeSet::from([7, 8, 10, 11]));
    assert_eq!(written::editing(&keys, 7), BTreeSet::from([4]));
}
