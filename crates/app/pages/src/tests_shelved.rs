//! Pages beside a program in the `hierarchy` role that shares nothing with the Workspace: a page on a
//! shelf of somebody's own is read by them alone, one made beside it is theirs from the first, and it is
//! everyone's again once they said so.
use ::program::within::Sealed;
use ::program::{Error, MockChain, code};
use hierarchy_trait::{Child, Op as Arranged, Place as At, Query as Asked, Spot, Stands, Which};
use other_hierarchy::Shelves;

use crate::tests_filed::{ORTHORY, TECH, address, arranged_by, make, reads, signed};
use crate::*;

const SHELVES: &str = "shelves";

fn arranges(chain: &MockChain, by: u64, op: Arranged) -> Result<(), Error> {
    let op = Sealed::of::<Arranged>(&op);
    chain.submit(signed(by), SHELVES, &op).map(drop)
}

fn files(page: PageId, shelf: Option<u64>, shown: bool) -> Arranged {
    let place = match shelf {
        Some(shelf) => At::Under {
            above: Some(Child::Folder(shelf)),
            spot: Spot::Last,
        },
        None => At::Out,
    };
    Arranged::File {
        child: Child::Resource(address(page)),
        place,
        shown,
    }
}

fn stands(chain: &MockChain, reader: u64, page: PageId) -> Stands {
    let asked = Asked::Located {
        children: vec![Child::Resource(address(page))],
    };
    let asked = Sealed::of::<Arranged>(&asked);
    let answered: hierarchy_trait::Reply =
        (chain.query_as(signed(reader), SHELVES, &asked)).unwrap();
    match answered {
        hierarchy_trait::Reply::Located(mut stands) => stands.remove(0),
        other => panic!("{other:?}"),
    }
}

/// Page 7 on orthory's own shelf, the first there is.
fn on_a_shelf_of_orthorys() -> MockChain {
    let chain = arranged_by::<Shelves>(SHELVES);
    make(&chain, ORTHORY, 7, None).unwrap();
    assert_eq!(stands(&chain, TECH, 7), Stands::Loose);
    assert!(reads(&chain, TECH, 7));
    let shelf = Arranged::Word {
        folder: Which::New {
            within: None,
            kept: true,
        },
        name: Some("Mine".into()),
        description: None,
    };
    arranges(&chain, ORTHORY, shelf).unwrap();
    arranges(&chain, ORTHORY, files(7, Some(1), false)).unwrap();
    chain
}

#[test]
fn a_page_on_ones_own_shelf_is_ones_alone_and_so_is_one_made_under_it() {
    let chain = on_a_shelf_of_orthorys();
    make(&chain, ORTHORY, 9, Some(7)).unwrap();
    for page in [7, 9] {
        assert!(reads(&chain, ORTHORY, page));
        assert!(!reads(&chain, TECH, page), "page {page} read by another");
        assert_eq!(stands(&chain, TECH, page), Stands::Nowhere);
    }
    make(&chain, TECH, 10, Some(7)).expect_err("a page under one that is another's alone");
}

#[test]
fn a_page_comes_off_ones_own_shelf_for_everyone_once_its_owner_said_so() {
    let chain = on_a_shelf_of_orthorys();
    let refused = arranges(&chain, ORTHORY, files(7, None, false)).unwrap_err();
    assert_eq!(refused.code, code::STALE);
    assert!(!reads(&chain, TECH, 7));

    arranges(&chain, ORTHORY, files(7, None, true)).unwrap();
    assert!(reads(&chain, TECH, 7));
    assert_eq!(stands(&chain, TECH, 7), Stands::Loose);
}

#[test]
fn a_page_somebody_else_wrote_in_goes_on_no_shelf_of_ones_own() {
    let chain = on_a_shelf_of_orthorys();
    make(&chain, TECH, 8, None).unwrap();
    let refused = arranges(&chain, ORTHORY, files(8, Some(1), false)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(reads(&chain, TECH, 8));
}

#[test]
fn a_removed_page_stands_nowhere_until_it_is_back_where_it_was() {
    let chain = on_a_shelf_of_orthorys();
    let send = |op: Op| chain.submit(signed(ORTHORY), PROGRAM, &op).map(drop);
    send(Op::RemovePage { page: 7 }).unwrap();
    assert_eq!(stands(&chain, ORTHORY, 7), Stands::Nowhere);
    send(Op::BringBack { page: 7 }).unwrap();
    assert!(matches!(stands(&chain, ORTHORY, 7), Stands::At(_)));
    assert!(!reads(&chain, TECH, 7), "read by another once it was back");
}
