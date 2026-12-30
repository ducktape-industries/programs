//! A program is in the folder it always had on a computer, however often it was taken off there and whatever
//! it was called when it first came.

use ::program::{MockChain, MockHost};

use super::slots::{OPERATOR_KEY, OUTSIDER, granting, hosted, place, placed, renaming};
use super::{as_key, enacted, key};
use crate::folders::LEFT;
use crate::{Capability, MAX_PAGE, Op, PROGRAM, Query, Reply, Slot};

const NODE: u8 = 20;
const COMPUTE: &str = "compute";
const RENAMED: &str = "ducktape-industries/compute";

fn sent(chain: &MockChain, by: u8, op: &Op) {
    chain.submit(as_key(by), PROGRAM, op).unwrap();
}

fn slot(chain: &MockChain, program: &str, node: u8) -> Slot {
    let asked = Query::PlacedSlot {
        program: program.into(),
        node: key(node),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::PlacedSlot(slot) => slot.expect("it stands there"),
        other => panic!("PlacedSlot answers a slot, not {other:?}"),
    }
}

fn takes_off(chain: &MockChain, program: &str, node: u8) {
    let id = slot(chain, program, node).id;
    sent(chain, OPERATOR_KEY, &Op::Unplace { id });
}

/// As the views and requests of the release before `Place` put a program on a computer.
fn places_as_before(chain: &MockChain, node: u8, program: &str) {
    let yes = Op::AllowProgram {
        node: key(node),
        program: program.into(),
        add: vec![Capability::Process, Capability::Workdir],
        remove: Vec::new(),
    };
    let place = Op::PlaceFor {
        node: key(node),
        program: program.into(),
        callers: None,
    };
    sent(chain, OPERATOR_KEY, &yes);
    sent(chain, OPERATOR_KEY, &place);
}

fn left(chain: &MockChain) -> Vec<((String, Vec<u8>), String)> {
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    LEFT.all(&ctx).unwrap()
}

#[test]
fn a_program_taken_off_and_placed_again_is_in_the_folder_it_had_under_its_older_name() {
    let chain = placed();
    hosted(&chain, NODE);
    place(&chain, OPERATOR_KEY, NODE, COMPUTE).unwrap();
    renaming(&chain, COMPUTE, RENAMED).unwrap();
    let stood = slot(&chain, RENAMED, NODE);
    assert_eq!(stood.folder.as_deref(), Some(COMPUTE));
    let again = |places: &dyn Fn()| {
        takes_off(&chain, RENAMED, NODE);
        let there = (RENAMED.to_owned(), key(NODE));
        assert_eq!(left(&chain), [(there, COMPUTE.to_owned())]);
        places();
        let stands = slot(&chain, RENAMED, NODE);
        assert_ne!(stands.id, stood.id);
        assert_eq!(stands.folder, stood.folder);
        assert!(left(&chain).is_empty());
    };
    again(&|| place(&chain, OPERATOR_KEY, NODE, RENAMED).unwrap());
    again(&|| places_as_before(&chain, NODE, RENAMED));
}

#[test]
fn a_program_that_kept_its_name_goes_on_naming_no_folder() {
    let chain = placed();
    hosted(&chain, NODE);
    for _ in 0..2 {
        place(&chain, OPERATOR_KEY, NODE, COMPUTE).unwrap();
        assert_eq!(slot(&chain, COMPUTE, NODE).folder, None);
        takes_off(&chain, COMPUTE, NODE);
    }
}

#[test]
fn a_program_renamed_while_it_was_off_is_in_the_folder_it_left() {
    let chain = placed();
    let last = NODE + u8::try_from(MAX_PAGE).unwrap();
    for node in NODE..=last {
        hosted(&chain, node);
        place(&chain, OPERATOR_KEY, node, COMPUTE).unwrap();
        takes_off(&chain, COMPUTE, node);
    }
    renaming(&chain, COMPUTE, RENAMED).unwrap();
    let not_yet_moved = (COMPUTE.to_owned(), key(last));
    assert_eq!(left(&chain)[0].0, not_yet_moved);
    let books_the_rest = chain.host(PROGRAM).take_emissions();
    assert_eq!(books_the_rest.len(), 1);
    let stands_where_it_was = |node| {
        place(&chain, OPERATOR_KEY, node, RENAMED).unwrap();
        assert_eq!(slot(&chain, RENAMED, node).folder.as_deref(), Some(COMPUTE));
    };
    stands_where_it_was(last);
    let rest = Op::Follow {
        program: RENAMED.into(),
    };
    sent(&chain, OUTSIDER, &rest);
    takes_off(&chain, RENAMED, last);
    for node in NODE..=last {
        stands_where_it_was(node);
    }
    assert!(left(&chain).is_empty());
}

#[test]
fn nothing_is_kept_of_a_computer_off_the_list_or_of_a_program_the_network_no_longer_places() {
    let chain = placed();
    let [leaves, stays] = [NODE, NODE + 1];
    for node in [leaves, stays] {
        hosted(&chain, node);
        place(&chain, OPERATOR_KEY, node, COMPUTE).unwrap();
        takes_off(&chain, COMPUTE, node);
    }
    place(&chain, OPERATOR_KEY, leaves, "egress").unwrap();
    sent(&chain, leaves, &Op::Leave);
    let there = (COMPUTE.to_owned(), key(stays));
    assert_eq!(left(&chain), [(there, COMPUTE.to_owned())]);
    enacted(&chain, &granting(COMPUTE, None)).unwrap();
    assert!(left(&chain).is_empty());
}
