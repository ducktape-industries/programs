//! A person's own computer: it runs the commands of whoever its owner names there, an agent of theirs
//! made later among them only once they let it in, and a call it turns away holds the one op that would
//! let its agent in.
use ::program::{MockChain, Origin, code};

use super::route::{
    World, agent_of, click, codes, pending, read, terms, through_harness, to_node, world,
};
use super::{AccountNumber, Answers, HARNESS, OTHER_KEY, OWNER_KEY};
use crate::*;

const LAPTOP: [u8; 32] = [9; 32];

fn account_of(chain: &MockChain, key: &[u8]) -> AccountNumber {
    super::reach::account_of(chain, key)
}

fn with_a_laptop() -> World {
    let world = world();
    let owner = account_of(&world.chain, OWNER_KEY);
    halo::mock::joins(&world.chain, &LAPTOP, owner, OWNER_KEY);
    world
}

fn lets_in(chain: &MockChain, agent: AccountNumber) {
    let callers = halo::Callers::Named(vec![agent]);
    let does = [halo::Capability::Shell];
    halo::mock::places(chain, OWNER_KEY, &LAPTOP, PROGRAM, &does, callers);
}

fn runs_there(chain: &MockChain) -> usize {
    pending(chain, &LAPTOP).len()
}

fn last_refusal(chain: &MockChain) -> String {
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    answers.last().unwrap().clone().unwrap_err().message
}

#[test]
fn a_computer_runs_the_commands_of_whom_its_owner_named_until_they_take_them_off() {
    let World { chain, .. } = with_a_laptop();
    let friends = agent_of(&chain, OTHER_KEY, "rover");
    lets_in(&chain, friends);
    through_harness(&chain, friends, to_node(Some(LAPTOP), read(), 1));
    assert_eq!(runs_there(&chain), 1);
    let slot = halo::mock::slot_on(&chain, &LAPTOP, PROGRAM).unwrap();
    halo::mock::changes_whom(&chain, OWNER_KEY, slot, &[], &[friends]);
    through_harness(&chain, friends, to_node(Some(LAPTOP), read(), 2));
    assert_eq!(codes(&chain), [code::WRONG_STATE]);
    assert_eq!(runs_there(&chain), 1);
}

#[test]
fn an_agent_its_owner_made_later_runs_commands_there_once_they_let_it_in() {
    let World { chain, .. } = with_a_laptop();
    let first = agent_of(&chain, OWNER_KEY, "scout");
    lets_in(&chain, first);
    let made_later = agent_of(&chain, OWNER_KEY, "ranger");
    through_harness(&chain, made_later, to_node(Some(LAPTOP), read(), 1));
    assert_eq!(codes(&chain), [code::WRONG_STATE]);
    lets_in(&chain, made_later);
    through_harness(&chain, made_later, to_node(Some(LAPTOP), read(), 2));
    through_harness(&chain, first, to_node(Some(LAPTOP), read(), 3));
    assert_eq!(runs_there(&chain), 2);
}

#[test]
fn a_call_that_names_no_computer_is_told_which_take_it_by_name() {
    let World { chain, placed } = with_a_laptop();
    for slot in placed {
        terms(&chain, slot, &[], Some(vec![account_of(&chain, OTHER_KEY)]));
    }
    let scout = agent_of(&chain, OWNER_KEY, "scout");
    lets_in(&chain, scout);
    through_harness(&chain, scout, to_node(None, read(), 1));
    let said = last_refusal(&chain);
    assert!(said.contains(&abi::hex(&LAPTOP)), "{said}");
}

#[test]
fn an_owner_is_asked_for_one_placement_that_names_the_agent_and_all_that_is_done_there() {
    let World { chain, .. } = with_a_laptop();
    let scout = agent_of(&chain, OWNER_KEY, "scout");
    through_harness(&chain, scout, to_node(Some(LAPTOP), read(), 1));
    let to_run = last_refusal(&chain);
    let op = |does: &[halo::Capability]| {
        let node = abi::hex(&LAPTOP);
        let callers = halo_queue::Callers::Named(vec![scout]);
        halo_queue::placing(&node, PROGRAM, does, &callers)
    };
    let shell = halo::Capability::Shell;
    assert!(to_run.contains(&op(&[shell])), "{to_run}");
    through_harness(&chain, scout, to_node(Some(LAPTOP), click(), 2));
    let to_click = last_refusal(&chain);
    let beside = op(&[shell, halo::Capability::Input]);
    assert!(to_click.contains(&beside), "{to_click}");
}

#[test]
fn closing_a_path_of_an_agent_let_in_there_says_what_takes_it_off() {
    let World { chain, .. } = with_a_laptop();
    let scout = agent_of(&chain, OWNER_KEY, "scout");
    lets_in(&chain, scout);
    let close = Op::Reach {
        node: LAPTOP.to_vec(),
        agent: scout,
        reach: None,
    };
    let other = Origin::Signed(OTHER_KEY.to_vec());
    let said = chain.submit(other, PROGRAM, &close).unwrap_err().message;
    let slot = halo::mock::slot_on(&chain, &LAPTOP, PROGRAM).unwrap();
    assert!(said.contains(&crate::taken_off(slot, scout)), "{said}");
}
