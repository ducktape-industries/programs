//! A key lists its computer with no account behind it, so what the unclaimed ones leave is bounded:
//! they wait at places used in turn, tell nothing of themselves until an account claims them, and
//! until then no program takes an op of theirs.

use ::program::{Error, ExecCtx, MockChain, OF_NO_ACCOUNT, Program, QueryCtx, code};
use abi::BlobId;
use abi::carrier::halo;
use abi::open::Open;
use halo_contract::WAITING_PLACES;

use super::slots::as_node;
use super::{PLACER, STRANGER, as_key, asking, chain, claimed, key, listed, owner_key, registered};
use crate::placements::BESIDE;
use crate::waiting::{NEXT_WAITING, WAITING, WAITS_AT};
use crate::{Capability, Op, PROGRAM, Runs};

pub(super) fn after_a_round_of_every_place(chain: &MockChain) {
    let store = chain.host(PROGRAM);
    store
        .attempt(|| {
            let ctx = store.exec(chain.env(PROGRAM));
            NEXT_WAITING.put(&ctx, &WAITING_PLACES);
            Ok::<(), Error>(())
        })
        .unwrap();
}

fn waiting(chain: &MockChain) -> (Option<Vec<u8>>, Option<u64>) {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    (
        WAITING.get(&ctx, &0).unwrap(),
        WAITS_AT.get(&ctx, &key(20)).unwrap(),
    )
}

#[test]
fn past_the_last_place_a_node_takes_that_of_the_one_that_waited_longest_which_may_ask_again() {
    let chain = chain();
    asking(&chain, 20, PLACER);
    asking(&chain, 21, PLACER);
    after_a_round_of_every_place(&chain);
    asking(&chain, 22, STRANGER);
    assert_eq!(listed(&chain, 20), None);
    assert_eq!(listed(&chain, 21).unwrap().asks, Some(PLACER));
    assert_eq!(listed(&chain, 22).unwrap().asks, Some(STRANGER));
    assert_eq!(waiting(&chain), (Some(key(22)), None));
    let gone = claimed(&chain, 20, PLACER).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    asking(&chain, 20, PLACER);
    claimed(&chain, 20, PLACER).unwrap();
    assert_eq!(listed(&chain, 20).unwrap().owner, Some(PLACER));
}

#[test]
fn a_node_whose_place_is_taken_leaves_nothing_of_the_other_key_it_named() {
    let chain = chain();
    asking(&chain, 20, PLACER);
    let beside = Op::Beside { key: key(21) };
    chain.submit(as_key(20), PROGRAM, &beside).unwrap();
    let named = || {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        BESIDE.get(&ctx, &key(20)).unwrap()
    };
    assert_eq!(named(), Some(key(21)));
    after_a_round_of_every_place(&chain);
    asking(&chain, 22, STRANGER);
    assert_eq!(named(), None);
}

#[test]
fn a_computer_no_account_claimed_takes_itself_out() {
    let chain = chain();
    asking(&chain, 20, PLACER);
    let out = Op::TakeOut { node: key(20) };
    chain.submit(as_key(20), PROGRAM, &out).unwrap();
    assert_eq!(listed(&chain, 20), None);
    assert_eq!(waiting(&chain), (None, None));
}

#[test]
fn a_node_that_asks_another_account_keeps_its_place() {
    let chain = chain();
    asking(&chain, 20, PLACER);
    asking(&chain, 20, STRANGER);
    asking(&chain, 21, PLACER);
    assert_eq!(waiting(&chain), (Some(key(20)), Some(0)));
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert_eq!(WAITING.get(&ctx, &1).unwrap(), Some(key(21)));
    assert_eq!(WAITING.get(&ctx, &2).unwrap(), None);
}

#[test]
fn a_claimed_node_and_one_that_left_hold_no_place_so_nobody_takes_them_off() {
    let chain = chain();
    registered(&chain, 20);
    assert_eq!(waiting(&chain), (None, None));
    after_a_round_of_every_place(&chain);
    asking(&chain, 21, STRANGER);
    assert_eq!(listed(&chain, 20).unwrap().owner, Some(PLACER));
    chain.submit(as_key(21), PROGRAM, &Op::Leave).unwrap();
    assert_eq!(waiting(&chain), (None, None));
}

/// The fields `Runs` began with, as a computer tells them whose build knows none it gained since.
fn told_by_an_older_build() -> Open<Runs> {
    let (commit, core): (Option<BlobId>, Option<BlobId>) = (None, None);
    let protocol: u64 = 3;
    Open::carried(abi::encode(&(commit, core, protocol)))
}

#[test]
fn a_node_no_account_claimed_tells_nothing_of_itself() {
    let chain = chain();
    asking(&chain, 20, PLACER);
    let lacks = Op::Lacks {
        grants: vec![(Capability::Screen, "no screen".into())],
    };
    let describe = halo::Act::Describe {
        accepts: vec![Capability::Http],
    };
    let runs = halo::Act::Runs(told_by_an_older_build());
    let told = || {
        [
            chain.submit(as_key(20), PROGRAM, &lacks).map(drop),
            as_node(&chain, 20, describe.clone()),
            as_node(&chain, 20, runs.clone()),
        ]
    };
    for refused in told() {
        assert_eq!(refused.unwrap_err().code, code::WRONG_STATE);
    }
    claimed(&chain, 20, PLACER).unwrap();
    for taken in told() {
        taken.unwrap();
    }
}

const TAKER: &str = "taker";

struct Taker;

impl Program for Taker {
    const NAME: &'static str = TAKER;
    type Op = ();
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, (): ()) -> Result<(), Error> {
        halo_contract::signed_by_an_account_or_node(ctx)
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

#[test]
fn a_program_with_node_code_takes_a_node_once_it_is_claimed_though_its_key_holds_no_account() {
    let mut chain = chain();
    chain.seat::<Taker>(TAKER);
    let sends = |n: u8| chain.submit(as_key(n), TAKER, &()).map(drop);
    assert_eq!(sends(20).unwrap_err().message, OF_NO_ACCOUNT);
    asking(&chain, 20, PLACER);
    assert_eq!(sends(20).unwrap_err().message, OF_NO_ACCOUNT);
    claimed(&chain, 20, PLACER).unwrap();
    sends(20).unwrap();
    sends(owner_key(PLACER)).unwrap();
}
