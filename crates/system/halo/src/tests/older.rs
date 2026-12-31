//! What halo took and kept before placing was its owner's one act: the ops a view or a request of the
//! release before still sends, and the rows it kept, which an upgrade writes out or lets go.

use ::program::{Error, MockChain, MockHost, code};
use identity_role::mock::Profiles as _;
use identity_role::{Category, Kind, Profile, Standing};

use super::may::{beside, owned, row, said};
use super::slots::{
    DEPLOYER, OPERATOR, OPERATOR_KEY, OUTSIDER, all_of, granting, hosting, nobody_new,
    owners_terms, placement, places, terms, took,
};
use super::{PLACER, STRANGER, as_key, enacted, key};
use crate::older::{FOR_OWNERS, LENT, NODES_SEEDED, OWNERS_SLOTS, SET_ASIDE};
use crate::{
    Callers, Capability, Does, Op, PROGRAM, PlacementId, Query, Reply, TERMS, Terms, node_label,
};

const NODE: u8 = 20;
const COMPUTE: &str = "compute";
const EGRESS: &str = "egress";
const WORKSPACE: &str = "workspace";
const COMMANDS: [Capability; 2] = [Capability::Workdir, Capability::Shell];
const BUILDS: [Capability; 2] = [Capability::Process, Capability::Workdir];
const SCOUT: u64 = 80;
const PUP: u64 = 81;
const CHIEF: u64 = 82;
const HELPER: u64 = 83;
const LATER: u64 = 84;

pub(super) fn agent(chain: &MockChain, number: u64, manager: u64) {
    agent_that(chain, number, manager, Standing::Active);
}

fn agent_that(chain: &MockChain, number: u64, manager: u64, standing: Standing) {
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
}

pub(super) fn does(chain: &MockChain, program: &str) -> Does {
    let asked = Query::Does {
        node: key(NODE),
        after: None,
        limit: None,
    };
    let programs = match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Does { programs, .. } => programs,
        other => panic!("Does answers what a computer does, not {other:?}"),
    };
    let mut programs = programs.iter().map(|does| does.read().unwrap());
    let found = programs.find(|does| does.program == program);
    found.unwrap_or_else(|| panic!("{program} has a grants row"))
}

pub(super) fn takes(chain: &MockChain, id: PlacementId, caller: u64) -> bool {
    let asked = Query::Takes {
        id,
        labels: vec![node_label(&key(NODE))],
        caller: Some(caller),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Takes(takes) => takes,
        other => panic!("Takes answers yes or no, not {other:?}"),
    }
}

fn sent(chain: &MockChain, by: u8, op: &Op) -> Result<(), Error> {
    chain.submit(as_key(by), PROGRAM, op).map(drop)
}

fn lets(program: &str, add: &[Capability], remove: &[Capability]) -> Op {
    Op::AllowProgram {
        node: key(NODE),
        program: program.into(),
        add: add.to_vec(),
        remove: remove.to_vec(),
    }
}

fn place_on(program: &str, folder: Option<&str>) -> Op {
    Op::PlaceOn {
        node: key(NODE),
        program: program.into(),
        folder: folder.map(str::to_owned),
    }
}

fn attach(attached: bool) -> Op {
    Op::Attach {
        node: key(NODE),
        attached,
    }
}

fn place_for(program: &str, callers: Option<Vec<u64>>) -> Op {
    Op::PlaceFor {
        node: key(NODE),
        program: program.into(),
        callers,
    }
}

/// An owner with an agent of an agent, who lent their computers to one that manages itself, and that one's
/// helper; and a computer of theirs where nothing runs yet.
fn with_agents() -> MockChain {
    let chain = owned();
    enacted(&chain, &granting(WORKSPACE, Some(row(&COMMANDS)))).unwrap();
    agent(&chain, SCOUT, OPERATOR);
    agent(&chain, PUP, SCOUT);
    agent(&chain, CHIEF, CHIEF);
    agent(&chain, HELPER, CHIEF);
    agent_that(&chain, LATER, OPERATOR, Standing::Suspended);
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    LENT.insert(&ctx, &(OPERATOR, CHIEF));
    chain
}

fn everyone_of_theirs() -> Vec<u64> {
    vec![OPERATOR, SCOUT, PUP, CHIEF, HELPER]
}

/// The slot answers as halo kept it for a computer's owner before.
fn kept_as_its_owners(chain: &MockChain) {
    places(
        chain,
        OPERATOR_KEY,
        NODE,
        WORKSPACE,
        &COMMANDS,
        nobody_new(),
    )
    .unwrap();
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let nobody_by_terms = Terms {
        callers: Some(Vec::new()),
        ..owners_terms(NODE, OPERATOR)
    };
    TERMS.put(&ctx, &0, &nobody_by_terms);
    OWNERS_SLOTS.insert(&ctx, &0);
}

#[test]
fn a_yes_and_a_placement_sent_apart_stand_as_one() {
    let chain = owned();
    let unsaid = sent(&chain, OPERATOR_KEY, &place_on(COMPUTE, None)).unwrap_err();
    assert_eq!(unsaid.code, code::WRONG_STATE);
    sent(&chain, OPERATOR_KEY, &lets(COMPUTE, &BUILDS, &[])).unwrap();
    let elsewhere = sent(&chain, OPERATOR_KEY, &place_on(COMPUTE, Some("vps1"))).unwrap_err();
    assert_eq!(elsewhere.code, code::INVALID_INPUT);
    for _ in 0..2 {
        sent(&chain, OPERATOR_KEY, &place_on(COMPUTE, None)).unwrap();
        assert_eq!(placement(&chain, 0).unwrap().grants, BUILDS);
        assert_eq!(terms(&chain, 0), Some(owners_terms(NODE, OPERATOR)));
    }
}

/// The ops of the procedure that founded networks before `Place`, one after another.
#[test]
fn a_network_founded_by_the_release_before_stands_as_it_did() {
    let chain = with_agents();
    assert!(!hosting(&chain, NODE).unwrap().chain_places);
    for op in [
        lets(EGRESS, &[Capability::Http], &[]),
        lets(WORKSPACE, &COMMANDS, &[]),
        attach(true),
    ] {
        sent(&chain, OPERATOR_KEY, &op).unwrap();
    }
    assert!(hosting(&chain, NODE).unwrap().chain_places);
    enacted(&chain, &place_on(EGRESS, None)).unwrap();
    sent(&chain, OPERATOR_KEY, &place_for(WORKSPACE, None)).unwrap();
    let to_a_stranger = Op::LendTo {
        add: vec![STRANGER],
        remove: Vec::new(),
    };
    sent(&chain, OPERATOR_KEY, &to_a_stranger).unwrap();
    agent(&chain, LATER, CHIEF);

    let egress = does(&chain, EGRESS).stands.unwrap().id;
    assert_eq!(
        placement(&chain, egress).unwrap().grants,
        [Capability::Http, Capability::Lane]
    );
    assert_eq!(
        terms(&chain, egress),
        None,
        "everyone, and the network's work"
    );
    let workspace = does(&chain, WORKSPACE);
    let stands = workspace.stands.unwrap();
    let by_name = [&[STRANGER][..], &everyone_of_theirs(), &[LATER]].concat();
    for caller in &by_name {
        assert!(takes(&chain, stands.id, *caller), "{caller}");
    }
    assert_eq!(stands.callers.as_ref(), Some(&by_name));
    assert_eq!(workspace.listed.0, Some(by_name));
    assert!(!takes(&chain, stands.id, PLACER));
}

#[test]
fn one_placed_for_its_owner_answers_theirs_until_it_is_placed_for_those_named() {
    let chain = with_agents();
    sent(&chain, OPERATOR_KEY, &lets(WORKSPACE, &COMMANDS, &[])).unwrap();
    sent(&chain, OPERATOR_KEY, &place_for(WORKSPACE, None)).unwrap();
    let stands = does(&chain, WORKSPACE).stands.unwrap();
    assert!(stands.for_its_owner);
    assert_eq!(stands.callers, Some(everyone_of_theirs()));
    let pup_alone = place_for(WORKSPACE, Some(vec![PUP]));
    sent(&chain, OPERATOR_KEY, &pup_alone).unwrap();
    let ruled = does(&chain, WORKSPACE).stands.unwrap();
    assert!(!ruled.for_its_owner);
    assert_eq!((ruled.id, ruled.callers), (stands.id, Some(vec![PUP])));
    assert!(!takes(&chain, stands.id, SCOUT));
    sent(&chain, OPERATOR_KEY, &place_for(WORKSPACE, None)).unwrap();
    sent(&chain, OPERATOR_KEY, &Op::Unplace { id: stands.id }).unwrap();
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    assert!(!OWNERS_SLOTS.has(&ctx, &stands.id));
}

#[test]
fn once_the_network_places_there_no_longer_what_everyone_used_answers_its_owner_alone() {
    let chain = owned();
    for op in [lets(EGRESS, &[Capability::Http], &[]), attach(true)] {
        sent(&chain, OPERATOR_KEY, &op).unwrap();
    }
    sent(&chain, DEPLOYER, &place_on(EGRESS, None)).expect("the vote let it place egress");
    places(
        &chain,
        OPERATOR_KEY,
        NODE,
        COMPUTE,
        &BUILDS,
        Callers::Named(vec![STRANGER]),
    )
    .unwrap();
    let not_its_owners = sent(&chain, DEPLOYER, &attach(false)).unwrap_err();
    assert_eq!(not_its_owners.code, code::UNAUTHORIZED);
    sent(&chain, OPERATOR_KEY, &attach(false)).unwrap();
    let callers = |program| does(&chain, program).stands.unwrap().callers;
    assert_eq!(callers(EGRESS), Some(vec![OPERATOR]));
    assert!(callers(COMPUTE).unwrap().contains(&STRANGER));
    enacted(&chain, &granting(WORKSPACE, Some(row(&COMMANDS)))).unwrap();
    sent(&chain, OPERATOR_KEY, &lets(WORKSPACE, &COMMANDS, &[])).unwrap();
    let refused = enacted(&chain, &place_on(WORKSPACE, None)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_slot_kept_as_its_owners_answers_as_it_did_until_an_upgrade_has_written_its_list_out() {
    let chain = with_agents();
    kept_as_its_owners(&chain);
    assert_eq!(lent_by_its_owner(&chain), [CHIEF], "its slot stands so");
    agent(&chain, LATER, SCOUT);
    let theirs = [&everyone_of_theirs()[..], &[LATER]].concat();
    let answers_theirs_alone = || {
        for caller in &theirs {
            assert!(takes(&chain, 0, *caller), "{caller}");
        }
        assert!(!takes(&chain, 0, STRANGER));
    };
    answers_theirs_alone();
    assert!(does(&chain, WORKSPACE).stands.unwrap().for_its_owner);
    moves::begin_again(
        &chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
        "whom each slot of its computer's owner answers",
    );
    let (walks_that_slot, finds_no_more) = (Op::CarryOn, Op::CarryOn);
    for run in [walks_that_slot, finds_no_more] {
        sent(&chain, OUTSIDER, &run).unwrap();
    }
    answers_theirs_alone();
    let stands = does(&chain, WORKSPACE).stands.unwrap();
    assert!(!stands.for_its_owner);
    assert_eq!(stands.callers, Some(theirs.clone()));
}

fn lent_by_its_owner(chain: &MockChain) -> Vec<u64> {
    let asked = Query::LentTo {
        owner: OPERATOR,
        after: None,
        limit: None,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::LentTo { accounts, .. } => accounts,
        other => panic!("LentTo answers accounts, not {other:?}"),
    }
}

#[test]
fn whoever_is_taken_off_such_a_slot_before_that_is_answered_no_more_and_the_rest_are() {
    let chain = with_agents();
    kept_as_its_owners(&chain);
    let not_scout = Op::ChangeTerms {
        id: 0,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers: Vec::new(),
        remove_callers: vec![SCOUT],
    };
    sent(&chain, OPERATOR_KEY, &not_scout).unwrap();
    assert!(!takes(&chain, 0, SCOUT));
    for caller in [OPERATOR, PUP, CHIEF, HELPER] {
        assert!(takes(&chain, 0, caller), "{caller}");
    }
}

#[test]
fn whoever_places_without_its_owners_word_is_told_the_op_that_asks_them_to_place_for_everyone() {
    let chain = owned();
    let by_the_vote = || enacted(&chain, &place_on(EGRESS, None)).map(drop);
    let mut without = vec![by_the_vote()];
    let web = [Capability::Http];
    sent(&chain, OPERATOR_KEY, &lets(EGRESS, &web, &[])).unwrap();
    without.push(by_the_vote());
    sent(&chain, OPERATOR_KEY, &lets(EGRESS, &[], &web)).unwrap();
    sent(&chain, OPERATOR_KEY, &attach(true)).unwrap();
    without.push(by_the_vote());
    sent(&chain, OPERATOR_KEY, &lets(EGRESS, &web, &[])).unwrap();
    without.push(sent(&chain, DEPLOYER, &place_for(EGRESS, None)));
    without.push(sent(&chain, OUTSIDER, &place_on(EGRESS, None)));
    let node = abi::hex(&key(NODE));
    let place = format!(
        r#"{{"place_within":{{"node":"{node}","program":"egress","gives":{{"powers":["http", "lane", "abroad"],"targets":[],"folders":[],"servers":{{"these":[]}}}},"callers":"everyone"}}}}"#
    );
    for refused in without {
        let refused = refused.unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        for told in [&format!("Ask account {OPERATOR}"), &place] {
            assert!(refused.message.contains(told), "{refused}");
        }
    }
}

#[test]
fn what_no_longer_stands_beside_a_placement_says_what_is_sent_in_its_place() {
    let chain = owned();
    let allow = Op::Allow {
        node: key(NODE),
        grants: Capability::ALL.to_vec(),
    };
    let more = Op::ChangeAllowed {
        node: key(NODE),
        add: vec![Capability::Shell],
        remove: Vec::new(),
    };
    let lend_no_longer = Op::LendTo {
        add: Vec::new(),
        remove: vec![STRANGER],
    };
    let before = hosting(&chain, NODE);
    for (op, told) in [
        (allow, "Place"),
        (more, "Place"),
        (lend_no_longer, "ChangeTerms"),
    ] {
        let refused = sent(&chain, OPERATOR_KEY, &op).unwrap_err();
        assert!(refused.message.contains(told), "{refused}");
    }
    assert_eq!(hosting(&chain, NODE), before);
    let for_owners = Op::ForOwners {
        program: EGRESS.into(),
        starts: Some(true),
    };
    let was = does(&chain, EGRESS);
    enacted(&chain, &for_owners).expect("a vote of a release before may hold it");
    assert_eq!(does(&chain, EGRESS), was);
}

#[test]
fn a_power_taken_back_ends_the_slot_that_needs_it_and_another_programs_keeps_none_running() {
    let chain = owned();
    let web = [Capability::Http];
    enacted(&chain, &granting(COMPUTE, Some(row(&web)))).unwrap();
    enacted(&chain, &granting(EGRESS, Some(row(&[Capability::Submit])))).unwrap();
    enacted(&chain, &beside(EGRESS, &web)).unwrap();
    for program in [EGRESS, COMPUTE] {
        places(&chain, OPERATOR_KEY, NODE, program, &web, nobody_new()).unwrap();
    }
    let back = took(&chain, OPERATOR_KEY, &lets(EGRESS, &[], &web)).unwrap();
    assert_eq!(back, all_of(&[0]), "it would be handed it still");
    assert_eq!(placement(&chain, 1).unwrap().grants, web);
    let back = took(&chain, OPERATOR_KEY, &lets(COMPUTE, &[], &web)).unwrap();
    assert_eq!(back, all_of(&[1]), "it needs it");
    assert_eq!(said(&chain), []);
}

#[test]
fn an_upgrade_ends_each_yes_no_slot_stands_on_and_lets_go_of_what_was_said_beside_placements() {
    let chain = with_agents();
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    sent(
        &chain,
        OPERATOR_KEY,
        &lets(EGRESS, &[Capability::Http], &[]),
    )
    .unwrap();
    assert_eq!(said(&chain).len(), 2);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    FOR_OWNERS.put(&ctx, &WORKSPACE.to_owned(), &true);
    NODES_SEEDED.put(&ctx, &key(NODE));
    SET_ASIDE.put(&ctx, &0, &None);
    let mut after = None;
    loop {
        after = crate::may::kept_with_slots(&ctx, after, 1).unwrap();
        if after.is_none() {
            break;
        }
    }
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), BUILDS.to_vec())]);
    let takes = hosting(&chain, NODE).unwrap().allowed;
    assert!(!takes.contains(&Capability::Http), "{takes:?}");
    assert!(BUILDS.iter().all(|builds| takes.contains(builds)));
    while crate::older::rows_let_go(&ctx, None, 1).is_some() {}
    assert!(FOR_OWNERS.all(&ctx).unwrap().is_empty());
    assert!(SET_ASIDE.all(&ctx).unwrap().is_empty());
    assert_eq!(NODES_SEEDED.get(&ctx).unwrap(), None);
}
