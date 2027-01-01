//! What an earlier halo kept beside a slot's own terms, which an upgrade writes out or lets go.

use ::program::schema::{SECTION, walking};
use ::program::{BlobId, MockChain, MockHost, code, section};
use abi::section::schema::interface;
use identity_role::mock::Profiles as _;
use identity_role::{Category, Kind, Profile, Standing};

use super::may::{owned, row, said};
use super::slots::{
    OPERATOR, OPERATOR_KEY, OUTSIDER, granting, hosting, nobody_new, owners_terms, places, took,
};
use super::{STRANGER, as_key, enacted, key};
use crate::older::{CHAIN_PLACES, FOR_OWNERS, LENT, NODES_SEEDED, OWNERS_SLOTS, SET_ASIDE};
use crate::tables::{MAY, OWNER_GRANTS};
use crate::upgrade::{LISTS_WRITTEN_OUT, MOVES, ROWS_LET_GO};
use crate::{
    Capability, Does, Op, PROGRAM, PlacementId, Query, Reply, TERMS, Terms, counts, node_label,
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

fn sent(chain: &MockChain, by: u8, op: &Op) {
    chain.submit(as_key(by), PROGRAM, op).unwrap();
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

/// The code of a halo that walked as this one does, but for the walks it named otherwise.
fn the_halo_before(chain: &MockChain) -> BlobId {
    let its_own = [
        "whom each slot of its computer's owner answers",
        "what owners and the vote said beside placements",
    ];
    let as_this_one = MOVES.iter().map(|each| each.name);
    let walks: Vec<&str> = as_this_one
        .filter(|name| ![LISTS_WRITTEN_OUT, ROWS_LET_GO].contains(name))
        .chain(its_own)
        .collect();
    let schema = walking(interface::<(), (), ()>(PROGRAM, &[], &[]), PROGRAM, &walks);
    let name = SECTION.as_bytes();
    let body = [&[name.len() as u8], name, &abi::encode(&schema)].concat();
    let mut size = Vec::new();
    let mut left = body.len();
    while left > 0x7f {
        size.push(left as u8 | 0x80);
        left >>= 7;
    }
    size.push(left as u8);
    let module = [section::MODULE, &[section::CUSTOM], &size, &body].concat();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    ctx.blob_put(abi::HashKind::Sha256, "program", module)
        .unwrap()
}

/// That halo went on making such slots once its own walk had ended, and nobody has touched them since.
#[test]
fn what_the_halo_before_kept_answers_as_it_did_until_an_upgrade_has_written_its_list_out() {
    let chain = with_agents();
    kept_as_its_owners(&chain);
    agent(&chain, LATER, SCOUT);
    let theirs = [&everyone_of_theirs()[..], &[LATER]].concat();
    let answers_theirs_alone = || {
        for caller in &theirs {
            assert!(takes(&chain, 0, *caller), "{caller}");
        }
        assert!(!takes(&chain, 0, STRANGER));
    };
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    CHAIN_PLACES.put(&ctx, &key(NODE), &true);
    moves::upgraded(&ctx, MOVES, the_halo_before(&chain)).unwrap();
    answers_theirs_alone();
    let before = does(&chain, WORKSPACE).stands.unwrap();
    assert!(before.for_its_owner);
    assert_eq!(before.callers, Some(theirs.clone()));

    for _ in 0..3 {
        sent(&chain, OUTSIDER, &Op::CarryOn);
        answers_theirs_alone();
    }
    let stands = does(&chain, WORKSPACE).stands.unwrap();
    assert!(!stands.for_its_owner);
    assert_eq!(stands.callers, Some(theirs.clone()));
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert!(OWNERS_SLOTS.all(&ctx).unwrap().is_empty());
    assert!(LENT.all(&ctx).unwrap().is_empty());
    assert!(CHAIN_PLACES.all(&ctx).unwrap().is_empty());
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
    sent(&chain, OPERATOR_KEY, &not_scout);
    assert!(!takes(&chain, 0, SCOUT));
    for caller in [OPERATOR, PUP, CHIEF, HELPER] {
        assert!(takes(&chain, 0, caller), "{caller}");
    }
}

#[test]
fn what_an_earlier_halo_took_beside_a_placement_is_refused_with_what_is_sent_in_its_place() {
    let chain = owned();
    let web = vec![Capability::Http];
    places(&chain, OPERATOR_KEY, NODE, EGRESS, &web, nobody_new()).unwrap();
    let node = || key(NODE);
    let before = (hosting(&chain, NODE), does(&chain, EGRESS));
    for op in [
        Op::Allow {
            node: node(),
            grants: web.clone(),
        },
        Op::ChangeAllowed {
            node: node(),
            add: web.clone(),
            remove: Vec::new(),
        },
        Op::AllowProgram {
            node: node(),
            program: COMPUTE.into(),
            add: web,
            remove: Vec::new(),
        },
        Op::PlaceOn {
            node: node(),
            program: COMPUTE.into(),
            folder: None,
        },
        Op::PlaceFor {
            node: node(),
            program: EGRESS.into(),
            callers: None,
        },
        Op::LendTo {
            add: vec![STRANGER],
            remove: Vec::new(),
        },
        Op::Attach {
            node: node(),
            attached: true,
        },
    ] {
        let refused = took(&chain, OPERATOR_KEY, &op).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{op:?}");
        for told in ["PlaceWithin", "TakeBack", "SendWork"] {
            assert!(refused.message.contains(told), "{refused}");
        }
        assert!(!counts(&op), "{op:?}");
    }
    let for_owners = Op::ForOwners {
        program: EGRESS.into(),
        starts: Some(true),
    };
    enacted(&chain, &for_owners).expect("a vote of a release before may hold it");
    assert_eq!((hosting(&chain, NODE), does(&chain, EGRESS)), before);
}

#[test]
fn an_upgrade_ends_each_yes_no_slot_stands_on_and_lets_go_of_what_was_said_beside_placements() {
    let chain = with_agents();
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let web = vec![Capability::Http];
    MAY.put(&ctx, &(EGRESS.to_owned(), key(NODE)), &web);
    let with_the_web = [hosting(&chain, NODE).unwrap().allowed, web].concat();
    OWNER_GRANTS.put(&ctx, &key(NODE), &with_the_web);
    assert_eq!(said(&chain).len(), 2);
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
