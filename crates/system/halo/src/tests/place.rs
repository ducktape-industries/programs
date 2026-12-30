//! What a computer's owner says there, each by one act: a program with what it does and whom it answers, and
//! whether everyone in the network may use the whole computer.

use ::program::{Error, MockChain, code};

use super::may::{beside, owned, row, said};
use super::older::{does, takes};
use super::slots::{
    DEPLOYER, OPERATOR, OPERATOR_KEY, OUTSIDER, granting, nobody_new, open_slot, owners_terms,
    placement, places, terms,
};
use super::{PLACER, STRANGER, UNROSTERED, as_key, enacted, key, owned_by};
use crate::{Callers, Capability, Does, Op, PROGRAM, Placed, Query, Reply};

const NODE: u8 = 20;
const COMPUTE: &str = "compute";
const EGRESS: &str = "egress";
const BUILDS: [Capability; 2] = [Capability::Process, Capability::Workdir];

fn puts(chain: &MockChain, program: &str, does: &[Capability], callers: Callers) {
    places(chain, OPERATOR_KEY, NODE, program, does, callers).unwrap();
}

fn only(who: &[u64]) -> Callers {
    Callers::Named(who.to_vec())
}

fn opens(chain: &MockChain, by: u8, open: bool) -> Result<(), Error> {
    let op = Op::OpenMachine {
        node: key(NODE),
        open,
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

fn is_open(chain: &MockChain) -> bool {
    let asked = Query::Lent { node: key(NODE) };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Lent(lent) => lent.unwrap().read().unwrap().anyone.0,
        other => panic!("Lent answers what is lent, not {other:?}"),
    }
}

/// Whom the program answers there now, and whom by its owner's own list.
fn answers(chain: &MockChain, program: &str) -> (Option<Vec<u64>>, Option<Vec<u64>>) {
    let does = does(chain, program);
    (does.stands.expect("it stands").callers, does.listed.0)
}

fn change(chain: &MockChain, by: u8, reserved: Option<bool>, remove: &[u64]) -> Result<(), Error> {
    let op = Op::ChangeTerms {
        id: 0,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved,
        add_callers: Vec::new(),
        remove_callers: remove.to_vec(),
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

#[test]
fn one_act_puts_a_program_there_for_its_owner_and_whom_they_name() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS, only(&[STRANGER]));
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), BUILDS.to_vec())]);
    let named = Some(vec![STRANGER, OPERATOR]);
    let ruled = crate::Terms {
        callers: named.clone(),
        ..owners_terms(NODE, OPERATOR)
    };
    assert_eq!(terms(&chain, 0), Some(ruled));
    assert_eq!(answers(&chain, COMPUTE), (named.clone(), named));
    assert!(takes(&chain, 0, STRANGER));
    assert!(!takes(&chain, 0, PLACER));
}

#[test]
fn placing_again_only_adds_and_the_slot_stands() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS, only(&[STRANGER]));
    let stood = placement(&chain, 0).unwrap();
    chain.at(9, 0);
    puts(&chain, COMPUTE, &[Capability::Shell], only(&[PLACER]));
    let more = [&BUILDS[..], &[Capability::Shell]].concat();
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), more)]);
    let named = Some(vec![PLACER, STRANGER, OPERATOR]);
    assert_eq!(answers(&chain, COMPUTE).0, named);
    assert_eq!(placement(&chain, 0).unwrap(), stood);
    for then in [Callers::Everyone, nobody_new(), only(&[PLACER])] {
        puts(&chain, COMPUTE, &[], then);
        assert_eq!(answers(&chain, COMPUTE).0, None);
    }
}

#[test]
fn a_power_the_network_lets_the_program_have_nowhere_is_said_to_wait_for_its_vote() {
    let chain = owned();
    let does = [&BUILDS[..], &[Capability::Loopback]].concat();
    let place = Op::Place {
        node: key(NODE),
        program: COMPUTE.into(),
        does: does.clone(),
        callers: nobody_new(),
    };
    let placed = || -> Placed {
        let answer = chain.submit(as_key(OPERATOR_KEY), PROGRAM, &place).unwrap();
        abi::decode(&answer).unwrap()
    };
    let waits = |waits_for_vote: &[Capability]| Placed {
        slot: 0,
        waits_for_vote: waits_for_vote.to_vec(),
    };
    assert_eq!(placed(), waits(&[Capability::Loopback]));
    let has_it = || {
        let slot = placement(&chain, 0).unwrap();
        slot.grants.contains(&Capability::Loopback)
    };
    assert!(!has_it());
    enacted(&chain, &beside(COMPUTE, &[Capability::Loopback])).unwrap();
    assert!(has_it(), "its owner said yes already");
    assert_eq!(placed(), waits(&[]));
}

#[test]
fn an_account_nobody_holds_is_let_in_nowhere() {
    let chain = owned();
    let nobodys = only(&[STRANGER, 999]);
    places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobodys).unwrap_err();
    assert_eq!(does(&chain, COMPUTE).stands, None);
    assert_eq!(said(&chain), []);
}

#[test]
fn an_open_computer_answers_everyone_and_each_list_holds_again_once_it_is_closed() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS, only(&[STRANGER]));
    puts(&chain, "model", &[], Callers::Everyone);
    opens(&chain, OPERATOR_KEY, true).unwrap();
    assert!(is_open(&chain));
    let waits = Some(vec![STRANGER, OPERATOR]);
    assert_eq!(answers(&chain, COMPUTE), (None, waits));
    assert!(takes(&chain, 0, PLACER));

    puts(&chain, EGRESS, &[Capability::Http], nobody_new());
    assert_eq!(answers(&chain, EGRESS), (None, Some(vec![OPERATOR])));
    puts(&chain, COMPUTE, &[], only(&[PLACER]));
    change(&chain, OPERATOR_KEY, None, &[STRANGER]).unwrap();
    opens(&chain, OPERATOR_KEY, true).unwrap();
    let ruled_meanwhile = Some(vec![PLACER, OPERATOR]);
    assert_eq!(answers(&chain, COMPUTE), (None, ruled_meanwhile.clone()));

    opens(&chain, OPERATOR_KEY, false).unwrap();
    assert!(!is_open(&chain));
    let again = (ruled_meanwhile.clone(), ruled_meanwhile);
    assert_eq!(answers(&chain, COMPUTE), again);
    assert!(!takes(&chain, 0, STRANGER));
    let alone = Some(vec![OPERATOR]);
    assert_eq!(answers(&chain, EGRESS), (alone.clone(), alone));
    assert_eq!(answers(&chain, "model"), (None, None));
}

#[test]
fn an_open_computer_gets_the_work_that_names_none_only_once_the_network_sends_it() {
    let chain = owned();
    puts(&chain, COMPUTE, &BUILDS, nobody_new());
    opens(&chain, OPERATOR_KEY, true).unwrap();
    assert_eq!(open_slot(&chain, COMPUTE), None);
    let by_its_owner = change(&chain, OPERATOR_KEY, Some(false), &[]).unwrap_err();
    assert_eq!(by_its_owner.code, code::UNAUTHORIZED);
    change(&chain, DEPLOYER, Some(false), &[]).unwrap();
    assert_eq!(open_slot(&chain, COMPUTE), Some(0));
    opens(&chain, OPERATOR_KEY, false).unwrap();
    assert_eq!(open_slot(&chain, COMPUTE), None);
    assert_eq!(answers(&chain, COMPUTE).0, Some(vec![OPERATOR]));
}

#[test]
fn its_owner_alone_opens_a_computer_and_whoever_has_it_next_finds_it_closed() {
    let chain = owned();
    for by in [DEPLOYER, OUTSIDER] {
        let refused = opens(&chain, by, true).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{by}");
    }
    let voted = Op::OpenMachine {
        node: key(NODE),
        open: true,
    };
    enacted(&chain, &voted).unwrap_err();
    opens(&chain, OPERATOR_KEY, true).unwrap();
    owned_by(&chain, NODE, STRANGER);
    assert!(!is_open(&chain));
    owned_by(&chain, NODE, OPERATOR);
    opens(&chain, OPERATOR_KEY, true).unwrap();
    chain.submit(as_key(NODE), PROGRAM, &Op::Leave).unwrap();
    owned_by(&chain, NODE, OPERATOR);
    assert!(!is_open(&chain));
}

#[test]
fn what_placing_takes_leaves_out_what_is_asked_for_by_itself_unless_it_comes_along_anyway() {
    let chain = owned();
    let offered = [
        Capability::Secrets,
        Capability::Loopback,
        Capability::Screen,
    ];
    enacted(&chain, &beside(EGRESS, &offered)).unwrap();
    let egress = does(&chain, EGRESS);
    assert_eq!(egress.placing.0, [Capability::Http, Capability::Secrets]);
    let mut all = [&[Capability::Http][..], &offered].concat();
    all.sort();
    assert_eq!(egress.asks.0, all);
    let with_loopback = [&BUILDS[..], &[Capability::Loopback]].concat();
    puts(&chain, COMPUTE, &with_loopback, nobody_new());
    let placing = does(&chain, EGRESS).placing.0;
    assert!(placing.contains(&Capability::Loopback), "{placing:?}");
    puts(&chain, EGRESS, &placing, nobody_new());
    assert_eq!(does(&chain, EGRESS).asks.0, [Capability::Screen]);
}

#[test]
fn one_program_is_answered_as_it_is_among_all_that_a_computer_does() {
    let chain = owned();
    enacted(&chain, &granting(UNROSTERED, Some(row(&BUILDS)))).unwrap();
    puts(&chain, COMPUTE, &BUILDS, nobody_new());
    let there = |node: u8, program: &str| -> Option<Does> {
        let asked = Query::DoesThere {
            node: key(node),
            program: program.into(),
        };
        match chain.query(PROGRAM, &asked).unwrap() {
            Reply::DoesThere(there) => there.map(|there| there.read().unwrap()),
            other => panic!("DoesThere answers one program, not {other:?}"),
        }
    };
    for program in [COMPUTE, EGRESS] {
        assert_eq!(there(NODE, program), Some(does(&chain, program)));
    }
    for (node, program) in [(29, COMPUTE), (NODE, "files"), (NODE, UNROSTERED)] {
        assert_eq!(there(node, program), None, "{program} on {node}");
    }
}

#[test]
fn the_network_sends_the_work_that_names_no_computer_by_the_computer_and_the_program() {
    let chain = owned();
    let sends = |by: Option<u8>, sends: bool| {
        let op = Op::SendWork {
            node: key(NODE),
            program: COMPUTE.into(),
            sends,
        };
        match by {
            Some(by) => chain.submit(as_key(by), PROGRAM, &op).map(drop),
            None => enacted(&chain, &op),
        }
    };
    assert_eq!(sends(None, true).unwrap_err().code, code::WRONG_STATE);
    puts(&chain, COMPUTE, &BUILDS, Callers::Everyone);
    let by_its_owner = sends(Some(OPERATOR_KEY), true).unwrap_err();
    assert_eq!(by_its_owner.code, code::UNAUTHORIZED);
    assert_eq!(open_slot(&chain, COMPUTE), None);
    sends(Some(DEPLOYER), true).unwrap();
    assert_eq!(open_slot(&chain, COMPUTE), Some(0));

    let unlabelled = Op::ChangeTerms {
        id: 0,
        add_labels: Vec::new(),
        remove_labels: vec![crate::node_label(&key(NODE))],
        reserved: None,
        add_callers: Vec::new(),
        remove_callers: Vec::new(),
    };
    enacted(&chain, &unlabelled).unwrap();
    assert_eq!(terms(&chain, 0), None);
    sends(None, false).unwrap();
    assert_eq!(open_slot(&chain, COMPUTE), None);
    let wanted_by_name = crate::Terms {
        callers: None,
        ..owners_terms(NODE, OPERATOR)
    };
    assert_eq!(terms(&chain, 0), Some(wanted_by_name));
}
