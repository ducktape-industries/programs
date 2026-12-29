//! What a computer does for its owner: a program the vote has work for owners, once it is switched on
//! there, answers the owner, every agent of theirs, also one made later, and whoever they lend their
//! computers to. That it starts nowhere by itself, on one a line brought either, is `accounts`'.

use ::program::{Error, MockChain, code};
use identity_contract::mock::Profiles as _;
use identity_contract::{Category, Kind, Profile, Standing};

use super::slots::{OPERATOR, OPERATOR_KEY, OUTSIDER, granting, lets, placed, rule, terms};
use super::{PLACER, STRANGER, as_key, enacted, key, owned_by};
use crate::{Capability, Does, Grants, Op, PROGRAM, PlacementId, Query, Reply, Terms, node_label};

const NODE: u8 = 20;
const SCOUT: u64 = 80;
const PUP: u64 = 81;
const CHIEF: u64 = 82;
const HELPER: u64 = 83;
const COMMANDS: [Capability; 2] = [Capability::Workdir, Capability::Shell];

pub(super) fn agent(chain: &MockChain, number: u64, manager: u64) {
    agent_that(chain, number, manager, Standing::Active);
}

pub(super) fn agent_that(chain: &MockChain, number: u64, manager: u64, standing: Standing) {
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

fn founded() -> MockChain {
    let chain = placed();
    let row = Grants {
        grants: vec![Capability::Shell, Capability::Workdir],
        targets: Vec::new(),
    };
    enacted(&chain, &granting("workspace", Some(row))).unwrap();
    works_for_owners(&chain, "workspace", Some(true));
    chain
}

fn works_for_owners(chain: &MockChain, program: &str, starts: Option<bool>) {
    let vote = Op::ForOwners {
        program: program.into(),
        starts,
    };
    enacted(chain, &vote).unwrap();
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

fn slot(chain: &MockChain, program: &str) -> PlacementId {
    does(chain, program).stands.expect("it stands").id
}

fn takes(chain: &MockChain, id: PlacementId, caller: u64) -> bool {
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

fn place_for(program: &str, callers: Option<Vec<u64>>) -> Op {
    Op::PlaceFor {
        node: key(NODE),
        program: program.into(),
        callers,
    }
}

fn works_for_its_owner(chain: &MockChain) {
    owned_by(chain, NODE, OPERATOR);
    lets(chain, OPERATOR_KEY, NODE, "workspace", &COMMANDS).unwrap();
    sent(chain, OPERATOR_KEY, &place_for("workspace", None)).unwrap();
}

pub(super) fn lend(add: &[u64], remove: &[u64]) -> Op {
    Op::LendTo {
        add: add.to_vec(),
        remove: remove.to_vec(),
    }
}

#[test]
fn a_computer_works_for_its_owners_agents_whenever_they_were_made() {
    let chain = founded();
    agent(&chain, SCOUT, OPERATOR);
    works_for_its_owner(&chain);
    let works = does(&chain, "workspace");
    let beside = vec![Capability::Screen];
    assert_eq!((works.kept_back, works.asks.0), (Vec::new(), beside));
    assert_eq!(works.may.0, COMMANDS);
    let stands = works.stands.expect("its owner switched it on");
    assert!(stands.for_its_owner);
    assert_eq!(stands.callers, Some(Vec::new()));
    assert_eq!(does(&chain, "compute").stands, None);
    for caller in [OPERATOR, SCOUT] {
        assert!(takes(&chain, stands.id, caller), "{caller}");
    }
    agent(&chain, PUP, SCOUT);
    assert!(
        takes(&chain, stands.id, PUP),
        "made after the computer came"
    );
    assert!(!takes(&chain, stands.id, STRANGER));
    agent(&chain, SCOUT, STRANGER);
    assert!(!takes(&chain, stands.id, SCOUT), "handed to somebody else");
    let nobody_by_terms = Terms {
        labels: vec![node_label(&key(NODE))],
        reserved: true,
        callers: Some(Vec::new()),
    };
    assert_eq!(terms(&chain, stands.id), Some(nobody_by_terms));
}

#[test]
fn a_program_the_vote_lets_work_for_owners_starts_when_the_owner_says_so() {
    let chain = founded();
    owned_by(&chain, NODE, OPERATOR);
    let waits = does(&chain, "workspace");
    assert_eq!((waits.for_owners, waits.stands), (true, None));
    assert_eq!(
        (waits.kept_back, waits.may.0),
        (COMMANDS.to_vec(), Vec::new())
    );
    let on = place_for("workspace", None);
    let strange = sent(&chain, OUTSIDER, &on).unwrap_err();
    assert_eq!(strange.code, code::UNAUTHORIZED);
    let nobody_said = sent(&chain, OPERATOR_KEY, &on).unwrap_err();
    assert_eq!(nobody_said.code, code::WRONG_STATE);
    lets(&chain, OPERATOR_KEY, NODE, "workspace", &COMMANDS).unwrap();
    sent(&chain, OPERATOR_KEY, &on).unwrap();
    assert!(takes(&chain, slot(&chain, "workspace"), OPERATOR));
    works_for_owners(&chain, "workspace", None);
    assert!(!does(&chain, "workspace").for_owners);
    let refused = sent(&chain, OPERATOR_KEY, &place_for("compute", None)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("ForOwners"), "{refused:?}");
}

#[test]
fn an_owner_lends_every_computer_of_theirs_now_and_later_to_an_account_and_its_agents() {
    let chain = founded();
    agent(&chain, CHIEF, CHIEF);
    agent(&chain, HELPER, CHIEF);
    works_for_its_owner(&chain);
    let id = slot(&chain, "workspace");
    assert!(!takes(&chain, id, CHIEF), "chief is nobody's agent");
    sent(&chain, OPERATOR_KEY, &lend(&[CHIEF], &[])).unwrap();
    for caller in [CHIEF, HELPER] {
        assert!(takes(&chain, id, caller), "{caller}");
    }
    let lent = Query::LentTo {
        owner: OPERATOR,
        after: None,
        limit: None,
    };
    let lent = match chain.query(PROGRAM, &lent).unwrap() {
        Reply::LentTo { accounts, .. } => accounts,
        other => panic!("LentTo answers accounts, not {other:?}"),
    };
    assert_eq!(lent, [CHIEF]);
    sent(&chain, OPERATOR_KEY, &lend(&[], &[CHIEF])).unwrap();
    assert!(!takes(&chain, id, HELPER));
}

#[test]
fn an_owner_names_exactly_whom_their_computer_answers_and_takes_that_back_in_the_same_slot() {
    let chain = founded();
    agent(&chain, SCOUT, OPERATOR);
    agent(&chain, PUP, OPERATOR);
    works_for_its_owner(&chain);
    let id = slot(&chain, "workspace");
    let names = |add_callers, remove_callers| Op::ChangeTerms {
        id,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers,
        remove_callers,
    };
    let not_scout = names(Vec::new(), vec![SCOUT]);
    let refused = sent(&chain, OPERATOR_KEY, &not_scout).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("PlaceFor"), "{refused:?}");
    let scout_too = names(vec![SCOUT], Vec::new());
    sent(&chain, OPERATOR_KEY, &scout_too).unwrap();
    let refused = sent(&chain, OPERATOR_KEY, &not_scout).unwrap_err();
    assert!(
        refused.message.contains("PlaceFor"),
        "scout would call on as the owner's: {refused:?}"
    );
    let pup_alone = place_for("workspace", Some(vec![PUP]));
    sent(&chain, OPERATOR_KEY, &pup_alone).unwrap();
    assert_eq!(slot(&chain, "workspace"), id);
    assert!(takes(&chain, id, PUP));
    assert!(!takes(&chain, id, SCOUT));
    assert!(!takes(&chain, id, OPERATOR));
    let nobody = sent(&chain, OPERATOR_KEY, &place_for("workspace", Some(vec![])));
    assert_eq!(nobody.unwrap_err().code, code::INVALID_INPUT);
    sent(&chain, OPERATOR_KEY, &place_for("workspace", None)).unwrap();
    assert!(takes(&chain, id, SCOUT));
}

#[test]
fn a_slot_answers_whoever_owns_its_computer_now_and_the_chain_letting_go_leaves_it_so() {
    let chain = founded();
    works_for_its_owner(&chain);
    let id = slot(&chain, "workspace");
    for attached in [true, false] {
        let attach = Op::Attach {
            node: key(NODE),
            attached,
        };
        sent(&chain, OPERATOR_KEY, &attach).unwrap();
        assert!(takes(&chain, id, OPERATOR), "attached: {attached}");
    }
    let ruled = Terms {
        labels: vec![node_label(&key(NODE))],
        reserved: true,
        callers: Some(vec![PLACER]),
    };
    rule(&chain, OPERATOR_KEY, id, Some(ruled)).unwrap();
    assert!(takes(&chain, id, PLACER));
    assert!(!takes(&chain, id, OPERATOR), "exact terms name everyone");
    let gone = Op::Unlist { node: key(NODE) };
    sent(&chain, OPERATOR_KEY, &gone).unwrap();
    assert!(!takes(&chain, id, PLACER));
}

#[test]
fn a_computer_that_only_asked_runs_nothing_as_it_is_claimed_and_none_owned_before_is_switched_on() {
    let chain = founded();
    owned_by(&chain, NODE, OPERATOR);
    let waits = does(&chain, "workspace");
    assert_eq!(
        (waits.for_owners, waits.stands),
        (true, None),
        "no line told anybody what would run there"
    );
    let and_beside = [&COMMANDS[..], &[Capability::Screen]].concat();
    assert_eq!(waits.asks.0, and_beside);
    works_for_owners(&chain, "compute", Some(true));
    assert_eq!(does(&chain, "compute").stands, None);
    let egress = does(&chain, "egress");
    assert_eq!(egress.stands, None);
    assert!(!egress.for_owners);
}
