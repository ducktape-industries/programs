//! The node's walk: each object comes after all it names, one that is settled ends the way there, and
//! what earlier roots reach is no later root's.
use std::collections::BTreeMap;

use gitcore::{Hash, Oid};

use super::Reach;

fn oid(n: u8) -> Oid {
    Oid::from_bytes(Hash::Sha1, &[n; 20]).unwrap()
}

fn over(names: &[(u8, &[u8])]) -> Reach {
    let names = names.iter().map(|(object, named)| {
        let named = named.iter().map(|n| oid(*n)).collect();
        (oid(*object), named)
    });
    Reach::over(names.collect::<BTreeMap<_, _>>())
}

#[test]
fn an_object_comes_after_all_it_names_and_once() {
    let names: &[(u8, &[u8])] = &[(1, &[2, 3]), (2, &[4]), (3, &[2, 4]), (4, &[])];
    let mut reach = over(names);
    let found = reach.from([oid(1), oid(3)]);
    let at = |object: &u8| found.iter().position(|found| *found == oid(*object));
    assert_eq!(found.len(), names.len());
    for (object, named) in names {
        assert!(named.iter().all(|named| at(named) < at(object)));
    }
}

#[test]
fn a_settled_object_ends_the_way_and_has_landed() {
    let mut reach = over(&[(1, &[2, 9]), (2, &[]), (5, &[])]);
    assert_eq!(reach.from([oid(9)]), Vec::new());
    assert!(reach.has_landed(&oid(9)));
    assert!(!reach.has_landed(&oid(1)));
    reach.from([oid(1)]);
    assert!(reach.has_landed(&oid(2)));
    assert!(!reach.has_landed(&oid(5)));
}

#[test]
fn what_earlier_roots_reach_is_left_out_of_the_rest() {
    let mut reach = over(&[(1, &[2]), (2, &[]), (3, &[2, 4]), (4, &[])]);
    assert_eq!(reach.from([oid(1)]), [oid(2), oid(1)]);
    assert_eq!(reach.the_rest(), [oid(4), oid(3)]);
}
