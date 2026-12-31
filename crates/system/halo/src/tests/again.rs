//! A computer starts again when its owner asks, or somebody they let in by name to a program that has a
//! shell there, who could start it again by a command, and for nobody else.

use crate::tables::STARTS_AGAIN;
use ::program::{Error, MockChain, MockHost, code};
use abi::carrier::halo;
use abi::open::{Later, Open};

use super::may::row;
use super::older::agent as made;
use super::slots::{OPERATOR, OPERATOR_KEY, OUTSIDER, as_node, granting, hosted, placed, places};
use super::{as_key, enacted, key};
use crate::{Callers, Capability, Op, PROGRAM, Runs};

const NODE: u8 = 20;
const COMMANDS: (&str, &[Capability]) = ("workspace", &[Capability::Shell]);
const BUILDS: (&str, &[Capability]) = ("compute", &[Capability::Process, Capability::Workdir]);
const SCOUT: (u8, u64) = (50, 60);
const PUP: (u8, u64) = (51, 61);
const GRACE: (u8, u64) = (52, 62);
const TECH: (u8, u64) = (53, 63);

pub(super) fn runs(starts_again: bool) -> Runs {
    Runs {
        commit: None,
        core: None,
        protocol: 3,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(starts_again),
        caught_up: Later(None),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(false),
    }
}

fn told(chain: &MockChain, runs: &Runs) {
    as_node(chain, NODE, halo::Act::Runs(Open::of(runs))).unwrap();
}

fn hearing() -> MockChain {
    let chain = placed();
    hosted(&chain, NODE);
    let (program, does) = COMMANDS;
    enacted(&chain, &granting(program, Some(row(does)))).unwrap();
    for (one, manager) in [
        (SCOUT, OPERATOR),
        (PUP, SCOUT.1),
        (GRACE, GRACE.1),
        (TECH, GRACE.1),
    ] {
        agent(&chain, one, manager);
    }
    told(&chain, &runs(true));
    chain
}

fn lets_in(chain: &MockChain, (program, does): (&str, &[Capability]), who: &[u64]) {
    let who = Callers::Named(who.to_vec());
    places(chain, OPERATOR_KEY, NODE, program, does, who).unwrap();
}

fn agent(chain: &MockChain, (at, number): (u8, u64), manager: u64) {
    made(chain, number, manager);
    chain.hold(key(at), number);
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
fn its_owner_and_whom_they_let_in_to_a_shell_there_have_a_computer_start_again() {
    let chain = hearing();
    lets_in(&chain, COMMANDS, &[GRACE.1]);
    lets_in(&chain, BUILDS, &[TECH.1]);
    refused(&chain, &[SCOUT.0, PUP.0, TECH.0, OUTSIDER, NODE]);
    let voted = enacted(&chain, &Op::StartAgain { node: key(NODE) });
    assert!(voted.is_err());
    for (height, by) in (100..).zip([OPERATOR_KEY, GRACE.0]) {
        chain.at(height, height);
        ask(&chain, by).unwrap();
        assert_eq!(asked_at(&chain), Some(height), "{by}");
    }
}

#[test]
fn whoever_was_taken_off_is_refused_from_then_on() {
    let chain = hearing();
    lets_in(&chain, COMMANDS, &[GRACE.1]);
    ask(&chain, GRACE.0).unwrap();
    chain.at(100, 100);
    let off = Op::ChangeTerms {
        id: 0,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers: Vec::new(),
        remove_callers: vec![GRACE.1],
    };
    sent(&chain, OPERATOR_KEY, &off).unwrap();
    refused(&chain, &[GRACE.0]);
}

#[test]
fn who_may_use_a_computer_since_everyone_may_does_not_have_it_start_again() {
    let chain = hearing();
    lets_in(&chain, COMMANDS, &[]);
    let open = Op::OpenMachine {
        node: key(NODE),
        open: true,
    };
    sent(&chain, OPERATOR_KEY, &open).unwrap();
    refused(&chain, &[GRACE.0, OUTSIDER]);
    lets_in(&chain, COMMANDS, &[GRACE.1]);
    ask(&chain, GRACE.0).unwrap();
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
