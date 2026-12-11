//! The node's walk: a root's closure is kept whatever order its objects come back in, an object
//! named twice is walked once, only what forge holds outside the closure is unreached, and a
//! refused round goes on with the walk only while the collection is open and named past its read.
use gitcore::{Hash, Oid};

use super::{Next, Reach, Round};

fn oid(n: u8) -> Oid {
    Oid::from_bytes(Hash::Sha1, &[n; 20]).unwrap()
}

#[test]
fn the_closure_of_the_roots_is_kept_and_the_rest_is_unreached() {
    let mut reach = Reach::default();
    reach.keep(oid(1));
    let mut walked = Vec::new();
    while !reach.walked() {
        for object in reach.next(2) {
            walked.push(object);
            let children = match object {
                o if o == oid(1) => vec![oid(2), oid(3)],
                o if o == oid(2) => vec![oid(3), oid(4)],
                _ => Vec::new(),
            };
            reach.found(children);
        }
    }
    walked.sort();
    assert_eq!(walked, vec![oid(1), oid(2), oid(3), oid(4)]);
    let held = [oid(1), oid(4), oid(5), oid(6)];
    assert_eq!(reach.unreached(&held), vec![oid(5), oid(6)]);
}

#[test]
fn a_resumed_walk_goes_on_from_the_batches_it_kept() {
    let mut reach = Reach::resumed([
        (vec![oid(1)], vec![oid(2), oid(3)]),
        (vec![oid(2)], vec![oid(4)]),
    ]);
    assert!(reach.reaches(&oid(1)) && reach.reaches(&oid(4)));
    let mut next = reach.next(8);
    next.sort();
    assert_eq!(next, vec![oid(3), oid(4)]);
    reach.found([oid(1), oid(5)]);
    assert_eq!(reach.next(8), vec![oid(5)]);
    assert!(reach.walked());
}

#[test]
fn a_name_folded_after_the_walk_keeps_its_own_closure() {
    let mut reach = Reach::default();
    reach.keep(oid(1));
    reach.next(8);
    reach.found([oid(7)]);
    assert_eq!(reach.next(8), vec![oid(7)]);
    assert!(reach.walked());
    assert!(reach.reaches(&oid(7)));
}

fn round(open: bool, stale: bool, cleared: bool) -> Round {
    Round {
        open,
        stale,
        cleared,
    }
}

#[test]
fn a_refused_round_goes_on_only_while_the_collection_is_open_and_named_past_the_read() {
    let refused: Result<(), &str> = Err("wrong_state");
    assert!(matches!(
        round(true, true, false).next(refused),
        Ok(Next::Again)
    ));
    assert!(matches!(
        round(true, false, false).next(refused),
        Err("wrong_state")
    ));
    assert!(matches!(
        round(true, false, true).next(refused),
        Err("wrong_state")
    ));
    assert!(matches!(
        round(false, true, false).next(refused),
        Ok(Next::Done)
    ));
}

#[test]
fn a_landed_round_goes_on_while_names_came_after_it_or_named_rows_are_left() {
    let landed: Result<(), &str> = Ok(());
    assert!(matches!(
        round(true, true, false).next(landed),
        Ok(Next::Again)
    ));
    assert!(matches!(
        round(true, false, true).next(landed),
        Ok(Next::Again)
    ));
    assert!(matches!(
        round(true, false, false).next(landed),
        Ok(Next::Done)
    ));
    assert!(matches!(
        round(false, false, false).next(landed),
        Ok(Next::Done)
    ));
}
