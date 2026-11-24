//! pages' tree natively over `program::MockHost`: a page made goes last among its siblings, a move
//! puts it where it is asked with the pages under it or is refused, and IndexTree places the pages
//! made before the tree.
use ::program::{Env, Error, MockHost, Program, QueryCtx, code};

use crate::state::{SPOT, TREE};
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

fn parent_of(host: &MockHost, page: PageId) -> Option<PageId> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let Reply::Page(Some(row)) = Pages::query(&ctx, Query::Page { page }).unwrap() else {
        panic!()
    };
    row.parent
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

fn index_tree(host: &MockHost, after: Option<Vec<u8>>, limit: u64) -> Option<Vec<u8>> {
    let op = Op::IndexTree {
        list: PageRequest::resume(after, limit),
    };
    Pages::execute(&host.exec(env(BO, 60)), op).unwrap();
    abi::decode(&host.take_output()).unwrap()
}

fn index_every_page(host: &MockHost, limit: u64) -> usize {
    let mut calls = 1;
    let mut after = index_tree(host, None, limit);
    while after.is_some() {
        after = index_tree(host, after, limit);
        calls += 1;
    }
    calls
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
    assert_eq!(parent_of(&host, 30), Some(10));
    move_page(&host, ADA, 10, Some(20), None).unwrap();
    assert_eq!(under(&host, None), [20]);
    assert_eq!(under(&host, Some(20)), [10]);
    assert_eq!(under(&host, Some(10)), [40, 30]);
    move_page(&host, ADA, 40, Some(10), Some(30)).unwrap();
    assert_eq!(under(&host, Some(10)), [30, 40]);
    move_page(&host, ADA, 40, Some(10), Some(30)).unwrap();
    assert_eq!(under(&host, Some(10)), [30, 40]);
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
        refused(move_page(&host, ADA, 30, None, Some(30))),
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
        refused(move_page(&host, BO, 40, None, None)),
        code::NOT_FOUND
    );
    assert_eq!(
        refused(move_page(&host, BO, 20, Some(10), None)),
        code::NOT_FOUND
    );
    assert_eq!(under(&host, None), [30, 20]);
}

#[test]
fn index_tree_places_the_pages_made_before_the_tree_in_id_order_a_call_at_a_time() {
    let host = MockHost::default();
    four_pages(&host);
    make(&host, ADA, 60, Place::Home(ADA), None);
    forget_the_tree(&host);
    assert!(tree(&host, Place::Shared).is_empty());
    assert_eq!(index_every_page(&host, 2), 3);
    assert_eq!(under(&host, None), [10, 20, 30]);
    assert_eq!(under(&host, Some(10)), [40]);
    assert_eq!(tree(&host, Place::Home(ADA)), [(None, 60)]);
    move_page(&host, ADA, 30, None, None).unwrap();
    let placed = tree(&host, Place::Shared);
    index_every_page(&host, 10);
    assert_eq!(tree(&host, Place::Shared), placed);
    assert_eq!(under(&host, None), [30, 10, 20]);
}
