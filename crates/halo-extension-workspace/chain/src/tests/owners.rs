//! A computer that works for its owner: every agent of theirs runs commands on it with nobody naming
//! them, so do those of whoever the owner lends their computers to, and nobody else's.
use ::program::{MockChain, Origin, code};

use super::route::{
    World, agent_of, by_the_vote, click, codes, pending, read, through_harness, to_node,
};
use super::{AccountNumber, Answers, HARNESS, OTHER_KEY, OWNER_KEY};
use crate::*;

const LAPTOP: [u8; 32] = [9; 32];

fn as_owner(chain: &MockChain, op: &halo::Op) {
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner, halo::PROGRAM, op).unwrap();
}

fn account_of(chain: &MockChain, key: &[u8]) -> AccountNumber {
    super::reach::account_of(chain, key)
}

fn joined(chain: &MockChain) {
    let owner = account_of(chain, OWNER_KEY);
    let asks = Origin::Signed(LAPTOP.to_vec());
    let register = halo::Op::Register { owner };
    chain.submit(asks, halo::PROGRAM, &register).unwrap();
    let claim = halo::Op::Claim {
        node: LAPTOP.to_vec(),
    };
    as_owner(chain, &claim);
}

fn working_for_owners() -> World {
    let world = super::route::world();
    let vote = halo::Op::ForOwners {
        program: PROGRAM.into(),
        starts: Some(false),
    };
    by_the_vote(&world.chain, &vote);
    joined(&world.chain);
    let lets = halo::Op::AllowProgram {
        node: LAPTOP.to_vec(),
        program: PROGRAM.into(),
        add: vec![halo::Capability::Shell],
        remove: Vec::new(),
    };
    as_owner(&world.chain, &lets);
    let works = halo::Op::PlaceFor {
        node: LAPTOP.to_vec(),
        program: PROGRAM.into(),
        callers: None,
    };
    as_owner(&world.chain, &works);
    world
}

fn runs_there(chain: &MockChain) -> usize {
    pending(chain, &LAPTOP).len()
}

#[test]
fn an_owners_computer_runs_the_commands_of_their_agents_also_of_one_made_later() {
    let World { chain, .. } = working_for_owners();
    let made_later = agent_of(&chain, OWNER_KEY, "scout");
    through_harness(&chain, made_later, to_node(Some(LAPTOP), read(), 1));
    assert_eq!(runs_there(&chain), 1);
    let somebody_elses = agent_of(&chain, OTHER_KEY, "rover");
    through_harness(&chain, somebody_elses, to_node(Some(LAPTOP), read(), 2));
    assert_eq!(codes(&chain), [code::WRONG_STATE]);
    assert_eq!(runs_there(&chain), 1);
}

#[test]
fn whoever_an_owner_lends_their_computers_to_runs_commands_there_until_it_is_taken_back() {
    let World { chain, .. } = working_for_owners();
    let friend = account_of(&chain, OTHER_KEY);
    let theirs = agent_of(&chain, OTHER_KEY, "rover");
    let lend = halo::Op::LendTo {
        add: vec![friend],
        remove: Vec::new(),
    };
    as_owner(&chain, &lend);
    through_harness(&chain, theirs, to_node(Some(LAPTOP), read(), 1));
    assert_eq!(runs_there(&chain), 1);
    let take_back = halo::Op::LendTo {
        add: Vec::new(),
        remove: vec![friend],
    };
    as_owner(&chain, &take_back);
    through_harness(&chain, theirs, to_node(Some(LAPTOP), read(), 2));
    assert_eq!(codes(&chain), [code::WRONG_STATE]);
    assert_eq!(runs_there(&chain), 1);
}

fn last_refusal(chain: &MockChain) -> String {
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    answers.last().unwrap().clone().unwrap_err().message
}

#[test]
fn a_call_that_names_no_computer_is_told_which_of_its_owners_take_it_by_name() {
    let World { chain, placed } = working_for_owners();
    for slot in placed {
        super::route::terms(&chain, slot, &[], Some(vec![account_of(&chain, OTHER_KEY)]));
    }
    let scout = agent_of(&chain, OWNER_KEY, "scout");
    through_harness(&chain, scout, to_node(None, read(), 1));
    let said = last_refusal(&chain);
    assert!(said.contains(&abi::hex(&LAPTOP)), "{said}");
}

#[test]
fn an_owner_is_asked_to_let_workspace_do_what_the_tool_needs_and_to_place_it() {
    let world = super::route::world();
    let chain = &world.chain;
    joined(chain);
    let scout = agent_of(chain, OWNER_KEY, "scout");
    through_harness(chain, scout, to_node(Some(LAPTOP), read(), 1));
    let to_run = last_refusal(chain);
    assert!(to_run.contains(r#""place_for""#), "{to_run}");
    assert!(to_run.contains(r#""add":["workdir", "shell"]"#), "{to_run}");
    through_harness(chain, scout, to_node(Some(LAPTOP), click(), 2));
    let to_click = last_refusal(chain);
    let beside = r#""add":["workdir", "shell", "input"]"#;
    assert!(to_click.contains(beside), "{to_click}");
}

#[test]
fn closing_a_path_of_an_agent_let_in_as_its_owners_says_what_takes_it_off() {
    let World { chain, .. } = working_for_owners();
    let scout = agent_of(&chain, OWNER_KEY, "scout");
    let close = Op::Reach {
        node: LAPTOP.to_vec(),
        agent: scout,
        reach: None,
    };
    let other = Origin::Signed(OTHER_KEY.to_vec());
    let said = chain.submit(other, PROGRAM, &close).unwrap_err().message;
    assert!(said.contains("halo's PlaceFor"), "{said}");
}
