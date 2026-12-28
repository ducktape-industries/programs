//! A computer starts again when its owner asks, or an agent of the owner's, and for nobody else.

use ::program::{Error, MockChain, MockHost, code};
use abi::carrier::halo;
use abi::open::{Later, Open};
use halo_contract::tables::STARTS_AGAIN;
use identity_contract::mock::Profiles as _;
use identity_contract::{Category, Kind, Profile, Standing};

use super::slots::{OPERATOR, OPERATOR_KEY, OUTSIDER, as_node, hosted, placed};
use super::{as_key, enacted, key};
use crate::{Op, PROGRAM, Runs};

const NODE: u8 = 20;
const CHIEF: (u8, u64) = (50, 60);
const TECH: (u8, u64) = (51, 61);
const ROUND: (u8, u64) = (52, 62);

fn runs(starts_again: bool) -> Runs {
    Runs {
        commit: None,
        core: None,
        protocol: 3,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(starts_again),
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

fn agent(chain: &MockChain, (at, number): (u8, u64), manager: u64, standing: Standing) {
    chain.profile(Profile {
        number,
        name: format!("agent {number}"),
        kind: Kind::Program {
            manager,
            category: Category::Agent,
            standing,
            script: None,
        },
    });
    chain.hold(key(at), number);
}

fn ask(chain: &MockChain, by: u8) -> Result<(), Error> {
    let op = Op::StartAgain { node: key(NODE) };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

fn asked_at(chain: &MockChain) -> Option<u64> {
    let store = chain.host(PROGRAM);
    let ctx = store.query(MockHost::env(PROGRAM));
    STARTS_AGAIN.get(&ctx, &key(NODE)).unwrap()
}

#[test]
fn its_owner_and_the_agents_under_the_owner_have_a_computer_start_again() {
    let chain = hearing();
    agent(&chain, CHIEF, OPERATOR, Standing::Active);
    agent(&chain, TECH, CHIEF.1, Standing::Active);
    assert_eq!(asked_at(&chain), None);
    for (height, by) in [(100, OPERATOR_KEY), (101, CHIEF.0), (102, TECH.0)] {
        chain.at(height, height);
        ask(&chain, by).unwrap();
        assert_eq!(asked_at(&chain), Some(height));
    }
}

#[test]
fn nobody_else_has_it_start_again() {
    let chain = hearing();
    agent(&chain, CHIEF, OPERATOR, Standing::Suspended);
    agent(&chain, TECH, CHIEF.1, Standing::Active);
    agent(&chain, ROUND, ROUND.1, Standing::Active);
    for by in [OUTSIDER, TECH.0, ROUND.0, NODE] {
        let refused = ask(&chain, by).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{by}: {refused:?}");
    }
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
    chain
        .submit(as_key(OPERATOR_KEY), PROGRAM, &unlist)
        .unwrap();
    assert_eq!(asked_at(&chain), None);
    assert_eq!(ask(&chain, OPERATOR_KEY).unwrap_err().code, code::NOT_FOUND);
}
