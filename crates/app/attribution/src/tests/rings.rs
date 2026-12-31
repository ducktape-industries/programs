//! How often one program rings one account: as often as people call each other, past which it is told and
//! rings nothing, whoever else rings and whomever else it rings.
use std::ops::Range;

use ::program::within::Sealed;
use notifications_trait::{Op as Asked, Query as Question, Reply as Answer};

use super::*;
use crate::rings::{RINGS, WITHIN};

const MANY: u64 = 500;
const BEN: AccountNumber = 2;
const NOON: u64 = 12 * 60 * 60 * 1000;

/// `program` rings `account` and stops, once for each of `calls`.
fn ring_and_stop(chain: &MockChain, program: &str, account: AccountNumber, calls: Range<usize>) {
    for call in calls {
        let id = format!("{account}-{call}");
        let ringing = vec![noted(account, Some(Strength::Ring))];
        for (revision, relations) in [(1, ringing), (2, Vec::new())] {
            let told = Op::Report(telling(&id, revision, Actor::System, relations));
            let from = Origin::Program(program.into());
            chain.submit(from, PROGRAM, &told).unwrap();
        }
    }
}

fn told(chain: &MockChain, account: AccountNumber) -> Vec<(String, Kind, Strength)> {
    told_at(&notices_page(chain, account, 0, PageRequest::first(MANY)).items)
}

/// Of the notices `account` was told after the first `past`, how many began to ring and how many began
/// without a sound.
fn begun(chain: &MockChain, account: AccountNumber, past: usize) -> (usize, usize) {
    let told = told(chain, account).split_off(past);
    let of = |wanted: Strength| {
        let begun = |(_, kind, strength): &&(String, Kind, Strength)| {
            *kind == Kind::Added && *strength == wanted
        };
        told.iter().filter(begun).count()
    };
    (of(Strength::Ring), of(Strength::Quiet))
}

fn carried(chain: &MockChain) -> usize {
    let asked = Question::ToCarry {
        after: 0,
        limit: MANY,
    };
    let asked = Sealed::of::<Asked>(&asked);
    let push = Origin::Program(PUSH.into());
    let Answer::ToCarry(told) = chain.query_as(push, PROGRAM, &asked).unwrap() else {
        panic!("ToCarry answers what is to be carried")
    };
    let woken = told.items.iter().map(|woken| woken.read().unwrap());
    woken.filter(|woken| woken.ends.is_none()).count()
}

#[test]
fn a_program_that_rings_on_and_on_wakes_a_phone_no_more_often_than_people_call() {
    let chain = chain();
    chain.at(2, NOON);
    ring_and_stop(&chain, REPORTER, 1, 0..RINGS + 5);
    assert_eq!(begun(&chain, 1, 0), (RINGS, 5));
    assert_eq!(
        carried(&chain),
        RINGS,
        "a phone is woken for the rings alone"
    );
    assert!(live_notices(&chain, 1).is_empty(), "each ended as it began");

    let past = told(&chain, 1).len();
    ring_and_stop(&chain, OTHER, 1, 0..1);
    assert_eq!(
        begun(&chain, 1, past),
        (1, 0),
        "another program still rings"
    );
    ring_and_stop(&chain, REPORTER, BEN, 0..1);
    assert_eq!(begun(&chain, BEN, 0), (1, 0), "and somebody else is rung");
}

#[test]
fn an_account_is_rung_again_as_its_rings_grow_old() {
    let chain = chain();
    chain.at(2, NOON);
    ring_and_stop(&chain, REPORTER, 1, 1..RINGS);
    chain.at(3, NOON + WITHIN / 2);
    ring_and_stop(&chain, REPORTER, 1, RINGS..RINGS + 2);
    assert_eq!(begun(&chain, 1, 0), (RINGS, 1));

    let past = told(&chain, 1).len();
    chain.at(4, NOON + WITHIN);
    ring_and_stop(&chain, REPORTER, 1, RINGS + 2..2 * RINGS + 2);
    assert_eq!(
        begun(&chain, 1, past),
        (RINGS - 1, 1),
        "the one of half an hour ago counts still, those before it no longer"
    );
}

#[test]
fn a_ring_nobody_is_told_of_counts_for_none() {
    let chain = chain();
    let own = |revision, relations| telling("own", revision, Actor::Account(1), relations);
    for time in 0..RINGS as u64 {
        let ringing = vec![noted(1, Some(Strength::Ring))];
        tell(&chain, own(2 * time + 1, ringing));
        tell(&chain, own(2 * time + 2, Vec::new()));
    }
    assert!(told(&chain, 1).is_empty());
    ring_and_stop(&chain, REPORTER, 1, 0..1);
    assert_eq!(begun(&chain, 1, 0), (1, 0));
}
