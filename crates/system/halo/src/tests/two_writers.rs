//! Two who each change one thing of a list halo keeps, from what both saw before either landed:
//! both changes stand, a second press changes nothing, and what is gone already stays gone.
use ::program::{Error, MockChain, code};
use abi::carrier::halo;

use super::slots::{
    DEPLOYER, OPERATOR, OPERATOR_KEY, OUTSIDER, as_node, hosted, place, placed, placement, rule,
    terms,
};
use super::{as_key, enacted, key};
use crate::{
    Capability, Coordinator, Coordinators, Grants, Op, PROGRAM, PlacementId, Query, Removed, Reply,
    Terms,
};

fn allowed(chain: &MockChain, node: u8) -> Vec<Capability> {
    let asked = Query::Hosting { key: key(node) };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Hosting(Some(hosting)) => hosting.allowed,
        other => panic!("Hosting answers a listed node's: {other:?}"),
    }
}

#[test]
fn two_grants_switched_on_one_node_at_once_are_both_as_switched() {
    let chain = placed();
    hosted(&chain, 20);
    let change = |by: u8, add: &[Capability], remove: &[Capability]| -> Result<Removed, Error> {
        let op = Op::ChangeAllowed {
            node: key(20),
            add: add.to_vec(),
            remove: remove.to_vec(),
        };
        let answer = chain.submit(as_key(by), PROGRAM, &op)?;
        Ok(abi::decode(&answer).unwrap())
    };
    let was = allowed(&chain, 20);
    assert!(!was.contains(&Capability::Shell) & was.contains(&Capability::Http));
    change(OPERATOR_KEY, &[Capability::Shell], &[]).unwrap();
    change(OPERATOR_KEY, &[], &[Capability::Http]).unwrap();
    let after = allowed(&chain, 20);
    assert!(after.contains(&Capability::Shell) & !after.contains(&Capability::Http));
    assert_eq!(after.len(), was.len(), "every other grant is as it was");

    change(OPERATOR_KEY, &[Capability::Shell], &[Capability::Http]).unwrap();
    assert_eq!(allowed(&chain, 20), after);
    let stranger = change(OUTSIDER, &[Capability::Http], &[]).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
}

#[derive(Default)]
struct Ruled<'a> {
    add_labels: &'a [&'a str],
    remove_labels: &'a [&'a str],
    reserved: Option<bool>,
    add_callers: &'a [u64],
    remove_callers: &'a [u64],
}

fn change_terms(chain: &MockChain, by: u8, id: PlacementId, ruled: Ruled) -> Result<(), Error> {
    let words = |labels: &[&str]| labels.iter().map(|label| (*label).into()).collect();
    let op = Op::ChangeTerms {
        id,
        add_labels: words(ruled.add_labels),
        remove_labels: words(ruled.remove_labels),
        reserved: ruled.reserved,
        add_callers: ruled.add_callers.to_vec(),
        remove_callers: ruled.remove_callers.to_vec(),
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

#[test]
fn a_label_and_a_caller_added_at_once_are_both_on_the_slot() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let founded = Terms {
        labels: vec!["host=a".into()],
        reserved: false,
        callers: Some(vec![15]),
    };
    rule(&chain, DEPLOYER, 0, Some(founded)).unwrap();
    let label = Ruled {
        add_labels: &["udp"],
        ..Ruled::default()
    };
    change_terms(&chain, DEPLOYER, 0, label).unwrap();
    let caller = || Ruled {
        add_callers: &[66],
        ..Ruled::default()
    };
    change_terms(&chain, DEPLOYER, 0, caller()).unwrap();
    change_terms(&chain, DEPLOYER, 0, caller()).unwrap();
    let both = Terms {
        labels: vec!["host=a".into(), "udp".into()],
        reserved: false,
        callers: Some(vec![15, 66]),
    };
    assert_eq!(terms(&chain, 0), Some(both.clone()));

    let reserve = Ruled {
        remove_labels: &["host=a", "gone"],
        reserved: Some(true),
        ..Ruled::default()
    };
    change_terms(&chain, DEPLOYER, 0, reserve).unwrap();
    let reserved = Terms {
        labels: vec!["udp".into()],
        reserved: true,
        ..both
    };
    assert_eq!(terms(&chain, 0), Some(reserved));
    let stranger = change_terms(&chain, OUTSIDER, 0, caller()).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
}

#[test]
fn an_owner_changes_callers_alone_and_a_slot_anyone_calls_has_none_to_take_off() {
    let chain = placed();
    hosted(&chain, 20);
    chain
        .submit(
            as_key(OPERATOR_KEY),
            PROGRAM,
            &Op::Attach {
                node: key(20),
                attached: false,
            },
        )
        .unwrap();
    place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
    let friend = Ruled {
        add_callers: &[15],
        ..Ruled::default()
    };
    change_terms(&chain, OPERATOR_KEY, 0, friend).unwrap();
    let callers = terms(&chain, 0).unwrap().callers;
    assert_eq!(callers, Some(vec![15, OPERATOR]));
    for beyond in [
        Ruled {
            add_labels: &["trusted"],
            ..Ruled::default()
        },
        Ruled {
            remove_callers: &[15, OPERATOR],
            ..Ruled::default()
        },
    ] {
        let refused = change_terms(&chain, OPERATOR_KEY, 0, beyond).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }

    hosted(&chain, 21);
    place(&chain, DEPLOYER, 21, "compute").unwrap();
    rule(&chain, DEPLOYER, 1, None).unwrap();
    let nobody_listed = Ruled {
        remove_callers: &[15],
        ..Ruled::default()
    };
    let refused = change_terms(&chain, DEPLOYER, 1, nobody_listed).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}

fn row_of(chain: &MockChain, program: &str) -> Option<Grants> {
    let asked = Query::Grants {
        program: program.into(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Grants(row) => row,
        other => panic!("Grants answers a row: {other:?}"),
    }
}

#[test]
fn two_votes_that_each_add_to_a_programs_grants_both_stand() {
    let chain = placed();
    let targets = |targets: &[&str]| Grants {
        grants: Vec::new(),
        targets: targets.iter().map(|target| (*target).into()).collect(),
    };
    let change = |add: Grants, remove: Grants| Op::ChangeGrants {
        program: "model".into(),
        add,
        remove,
    };
    let founded = row_of(&chain, "model").unwrap();
    enacted(&chain, &change(targets(&["blobs"]), Grants::default())).unwrap();
    enacted(&chain, &change(targets(&["files"]), targets(&["gone"]))).unwrap();
    let both = Grants {
        targets: vec!["blobs".into(), "files".into()],
        ..founded
    };
    assert_eq!(row_of(&chain, "model"), Some(both));

    let of_none = Op::ChangeGrants {
        program: "chat".into(),
        add: Grants::default(),
        remove: targets(&["blobs"]),
    };
    enacted(&chain, &of_none).unwrap();
    assert_eq!(row_of(&chain, "chat"), None, "taking off lists nothing");
    let listing = Op::ChangeGrants {
        program: "chat".into(),
        add: Grants::default(),
        remove: Grants::default(),
    };
    enacted(&chain, &listing).unwrap();
    assert_eq!(row_of(&chain, "chat"), Some(Grants::default()));

    let optional = |add: &[Capability], remove: &[Capability]| Op::ChangeOptional {
        program: "model".into(),
        add: add.to_vec(),
        remove: remove.to_vec(),
    };
    enacted(&chain, &optional(&[Capability::Screen], &[])).unwrap();
    enacted(&chain, &optional(&[Capability::Input], &[])).unwrap();
    let asked = Query::Optional {
        program: "model".into(),
    };
    let Reply::Optional(mut kept) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Optional answers grants")
    };
    kept.sort();
    let mut both = vec![Capability::Screen, Capability::Input];
    both.sort();
    assert_eq!(kept, both);

    for op in [
        change(Grants::default(), targets(&["blobs"])),
        optional(&[], &[Capability::Input]),
    ] {
        let by_a_key = chain.submit(as_key(DEPLOYER), PROGRAM, &op).unwrap_err();
        assert_eq!(by_a_key.code, code::UNAUTHORIZED);
    }
}

#[test]
fn two_votes_that_each_list_a_coordinator_both_stand_and_a_second_one_moves_nothing() {
    let chain = placed();
    let at = |node: u8, at: &str| Coordinator {
        key: key(node),
        at: at.into(),
    };
    let held = || match chain.query(PROGRAM, &Query::Coordinators).unwrap() {
        Reply::Coordinators(Coordinators { sequence, list }) => (sequence, list),
        other => panic!("Coordinators answers the list: {other:?}"),
    };
    let list = |add: Vec<Coordinator>, remove: Vec<Vec<u8>>| Op::ChangeCoordinators { add, remove };
    let (sequence, _) = held();
    enacted(&chain, &list(vec![at(7, "a.example:9100")], vec![])).unwrap();
    enacted(&chain, &list(vec![at(8, "b.example:9100")], vec![])).unwrap();
    let both = vec![at(7, "a.example:9100"), at(8, "b.example:9100")];
    assert_eq!(held(), (sequence + 2, both));
    enacted(&chain, &list(vec![at(8, "b.example:9100")], vec![key(9)])).unwrap();
    assert_eq!(held().0, sequence + 2, "nothing changed");
    enacted(&chain, &list(vec![at(8, "c.example:9100")], vec![key(7)])).unwrap();
    assert_eq!(held(), (sequence + 3, vec![at(8, "c.example:9100")]));
    let by_a_key = chain.submit(as_key(DEPLOYER), PROGRAM, &list(vec![], vec![key(8)]));
    assert_eq!(by_a_key.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn a_slot_placed_or_taken_away_twice_is_as_the_first_left_it() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let first = placement(&chain, 0).unwrap();
    chain.at(9, 0);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    assert_eq!(placement(&chain, 0).unwrap(), first);

    let unplace = |id: PlacementId| chain.submit(as_key(DEPLOYER), PROGRAM, &Op::Unplace { id });
    unplace(0).unwrap();
    unplace(0).unwrap();
    as_node(&chain, 20, halo::Act::Unplace { id: 0 }).unwrap();
    assert_eq!(placement(&chain, 0), None);
    assert_eq!(
        unplace(7).unwrap_err().code,
        code::NOT_FOUND,
        "no slot ever had that id"
    );
}
