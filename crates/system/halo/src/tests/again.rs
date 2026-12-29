//! A computer starts again when its owner asks, an agent of theirs, or whoever they lend their
//! computers to, and for nobody else.

use ::program::{Error, MockChain, MockHost, code};
use abi::carrier::halo;
use abi::open::{Later, Open};
use halo_contract::tables::STARTS_AGAIN;
use identity_contract::Standing;

use super::owners::{agent as made, agent_that, lend};
use super::slots::{OPERATOR, OPERATOR_KEY, OUTSIDER, as_node, hosted, placed};
use super::{as_key, enacted, key};
use crate::{Op, PROGRAM, Runs};

const NODE: u8 = 20;
const SCOUT: (u8, u64) = (50, 60);
const PUP: (u8, u64) = (51, 61);
const CHIEF: (u8, u64) = (52, 62);
const TECH: (u8, u64) = (53, 63);

fn runs(starts_again: bool) -> Runs {
    Runs {
        commit: None,
        core: None,
        protocol: 3,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(starts_again),
        caught_up: Later(None),
    }
}

fn told(chain: &MockChain, runs: &Runs) {
    as_node(chain, NODE, halo::Act::Runs(Open::of(runs))).unwrap();
}

fn hearing() -> MockChain {
    let chain = placed();
    hosted(&chain, NODE);
    told(&chain, &runs(true));
    chain
}

fn agent(chain: &MockChain, (at, number): (u8, u64), manager: u64) {
    made(chain, number, manager);
    chain.hold(key(at), number);
}

fn a_team_that_manages_itself(chain: &MockChain) {
    agent(chain, CHIEF, CHIEF.1);
    agent(chain, TECH, CHIEF.1);
}

fn sent(chain: &MockChain, by: u8, op: &Op) -> Result<(), Error> {
    chain.submit(as_key(by), PROGRAM, op).map(drop)
}

fn ask(chain: &MockChain, by: u8) -> Result<(), Error> {
    sent(chain, by, &Op::StartAgain { node: key(NODE) })
}

fn refused(chain: &MockChain, askers: &[u8]) {
    let before = asked_at(chain);
    for by in askers {
        let refused = ask(chain, *by).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{by}: {refused:?}");
    }
    assert_eq!(asked_at(chain), before);
}

fn asked_at(chain: &MockChain) -> Option<u64> {
    let store = chain.host(PROGRAM);
    let ctx = store.query(MockHost::env(PROGRAM));
    STARTS_AGAIN.get(&ctx, &key(NODE)).unwrap()
}

#[test]
fn its_owner_their_agents_and_whom_they_lend_it_to_have_a_computer_start_again() {
    let chain = hearing();
    agent(&chain, SCOUT, OPERATOR);
    agent(&chain, PUP, SCOUT.1);
    a_team_that_manages_itself(&chain);
    refused(&chain, &[CHIEF.0, TECH.0]);
    sent(&chain, OPERATOR_KEY, &lend(&[CHIEF.1], &[])).unwrap();
    let askers = [OPERATOR_KEY, SCOUT.0, PUP.0, CHIEF.0, TECH.0];
    for (height, by) in (100..).zip(askers) {
        chain.at(height, height);
        ask(&chain, by).unwrap();
        assert_eq!(asked_at(&chain), Some(height), "{by}");
    }
}

#[test]
fn whoever_a_computer_is_lent_to_no_longer_is_refused_from_then_on() {
    let chain = hearing();
    a_team_that_manages_itself(&chain);
    sent(&chain, OPERATOR_KEY, &lend(&[CHIEF.1], &[])).unwrap();
    ask(&chain, TECH.0).unwrap();
    chain.at(100, 100);
    sent(&chain, OPERATOR_KEY, &lend(&[], &[CHIEF.1])).unwrap();
    refused(&chain, &[CHIEF.0, TECH.0]);
}

#[test]
fn an_agent_under_one_that_was_paused_or_revoked_has_no_computer_start_again() {
    let chain = hearing();
    a_team_that_manages_itself(&chain);
    agent(&chain, SCOUT, OPERATOR);
    agent(&chain, PUP, SCOUT.1);
    sent(&chain, OPERATOR_KEY, &lend(&[CHIEF.1], &[])).unwrap();
    for standing in [Standing::Suspended, Standing::Revoked] {
        agent_that(&chain, SCOUT.1, OPERATOR, standing);
        agent_that(&chain, CHIEF.1, CHIEF.1, standing);
        refused(&chain, &[PUP.0, TECH.0]);
    }
    agent_that(&chain, SCOUT.1, OPERATOR, Standing::Active);
    ask(&chain, PUP.0).unwrap();
}

#[test]
fn a_computer_whose_owner_let_nothing_run_there_starts_again_all_the_same() {
    let chain = hearing();
    a_team_that_manages_itself(&chain);
    let nothing = Op::Allow {
        node: key(NODE),
        grants: Vec::new(),
    };
    sent(&chain, OPERATOR_KEY, &nothing).unwrap();
    sent(&chain, OPERATOR_KEY, &lend(&[CHIEF.1], &[])).unwrap();
    ask(&chain, TECH.0).unwrap();
    assert!(asked_at(&chain).is_some());
}

#[test]
fn nobody_else_has_it_start_again() {
    let chain = hearing();
    a_team_that_manages_itself(&chain);
    let somebody_elses = lend(&[CHIEF.1], &[]);
    sent(&chain, OUTSIDER, &somebody_elses).unwrap();
    refused(&chain, &[OUTSIDER, CHIEF.0, TECH.0, NODE]);
    let voted = enacted(&chain, &Op::StartAgain { node: key(NODE) });
    assert!(voted.is_err());
    assert_eq!(asked_at(&chain), None);
}

#[test]
fn a_computer_whose_release_hears_no_ask_is_said_to_be_its_persons_to_start() {
    let chain = placed();
    hosted(&chain, NODE);
    let refused = |chain: &MockChain| {
        let refused = ask(chain, OPERATOR_KEY).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        assert!(refused.message.contains("the person at that computer"));
        assert_eq!(asked_at(chain), None);
    };
    refused(&chain);
    told(&chain, &runs(false));
    refused(&chain);
    let sent = Open::of(&runs(false)).into_bytes();
    let before_the_field = Open::carried(sent[..sent.len() - 1].to_vec());
    as_node(&chain, NODE, halo::Act::Runs(before_the_field)).unwrap();
    refused(&chain);
    told(&chain, &runs(true));
    ask(&chain, OPERATOR_KEY).unwrap();
}

#[test]
fn the_ask_leaves_the_list_with_its_computer() {
    let chain = hearing();
    ask(&chain, OPERATOR_KEY).unwrap();
    assert!(asked_at(&chain).is_some());
    let unlist = Op::Unlist { node: key(NODE) };
    sent(&chain, OPERATOR_KEY, &unlist).unwrap();
    assert_eq!(asked_at(&chain), None);
    assert_eq!(ask(&chain, OPERATOR_KEY).unwrap_err().code, code::NOT_FOUND);
}
