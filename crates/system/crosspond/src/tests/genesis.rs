use commonware_cryptography::Digestible as _;

use super::*;
use crate::admit::hex;
use crate::state::GENESIS;

const FOUNDED: u64 = 1_793_681_541_919;

fn home_at(time: u64) -> NetworkId {
    Block::genesis(b"net", time).digest().0
}

fn published() -> MockChain {
    let chain = seated(roles());
    chain.init(PROGRAM, &home_at(FOUNDED)).unwrap();
    chain
}

fn kept(chain: &MockChain) -> Option<crate::Genesis> {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    GENESIS.get(&ctx).unwrap()
}

fn genesis(time: u64, epoch_length: u64) -> Op {
    Op::Genesis { time, epoch_length }
}

#[test]
fn a_crosspond_published_after_founding_keeps_its_genesis_once_the_vote_sends_it() {
    let chain = published();
    assert_eq!(kept(&chain), None);
    let sent = genesis(FOUNDED, 64);
    assert_eq!(code_of(submit(&chain, STRANGER, &sent)), code::UNAUTHORIZED);
    assert_eq!(code_of(submit(&chain, USER, &sent)), code::UNAUTHORIZED);
    vote(&chain, &sent).unwrap();
    let expected = crate::Genesis {
        name: "net".into(),
        time: FOUNDED,
        epoch_length: Some(64),
    };
    assert_eq!(kept(&chain), Some(expected));
}

#[test]
fn the_holder_the_vote_names_sends_genesis() {
    let chain = published();
    let to_alice = Op::Hold {
        holder: Holder::Account(ALICE),
    };
    vote(&chain, &to_alice).unwrap();
    submit(&chain, USER, &genesis(FOUNDED, 64)).unwrap();
    assert_eq!(kept(&chain).map(|kept| kept.time), Some(FOUNDED));
}

#[test]
fn a_time_that_is_not_this_networks_genesis_is_refused_naming_both_ids() {
    let chain = published();
    let refused = vote(&chain, &genesis(FOUNDED + 1, 64)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    let names_this_network = refused.message.contains(&hex(&home_at(FOUNDED)));
    let names_the_other = refused.message.contains(&hex(&home_at(FOUNDED + 1)));
    assert!(names_this_network, "{}", refused.message);
    assert!(names_the_other, "{}", refused.message);
    assert_eq!(kept(&chain), None);
}

#[test]
fn an_epoch_of_no_blocks_is_refused_and_a_second_genesis_replaces_the_epoch_length() {
    let chain = published();
    let no_blocks = vote(&chain, &genesis(FOUNDED, 0));
    assert_eq!(code_of(no_blocks), code::INVALID_INPUT);
    vote(&chain, &genesis(FOUNDED, 32)).unwrap();
    vote(&chain, &genesis(FOUNDED, 64)).unwrap();
    let epoch_length = kept(&chain).and_then(|kept| kept.epoch_length);
    assert_eq!(epoch_length, Some(64));
}

#[test]
fn a_genesis_is_refused_on_a_network_whose_id_its_time_does_not_derive() {
    let chain = chain();
    let refused = vote(&chain, &genesis(FOUNDED, 64)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(kept(&chain), None);
}
