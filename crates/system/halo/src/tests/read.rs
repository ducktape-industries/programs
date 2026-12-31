//! What the halo role is asked of whole things at once, and the one op by which the vote adds all that an app
//! asks of computers.
use super::slots::{
    DEPLOYER, OPERATOR, OPERATOR_KEY, describe, gives, hosted, nobody_new, place, placed, places,
    rule, serve, terms,
};
use super::*;
use crate::{Call, Computer, Given, Open, Permitted, Share, Terms, Which, Working};

fn slots(chain: &MockChain, asked: &Query) -> (Vec<Working>, Option<Vec<u8>>) {
    match chain.query(PROGRAM, asked).unwrap() {
        Reply::Slots { slots, next } => {
            let read = slots.iter().map(|slot| slot.read().unwrap());
            (read.collect(), next)
        }
        other => panic!("Slots answers Slots, not {other:?}"),
    }
}

fn of_compute(node: Option<u8>, taking: Option<Call>) -> Query {
    Query::Slots {
        program: "compute".into(),
        node: node.map(key),
        taking,
        after: None,
        limit: None,
    }
}

#[test]
fn a_programs_slots_are_those_that_run_each_with_whose_calls_it_takes() {
    let chain = placed();
    for node in [20, 21, 22] {
        hosted(&chain, node);
        serve(&chain, OPERATOR_KEY, node, "compute");
    }
    let reserved = Terms {
        labels: vec!["gpu".into()],
        reserved: true,
        callers: None,
    };
    rule(&chain, DEPLOYER, 1, Some(reserved.clone())).unwrap();
    describe(&chain, 22, vec![Capability::Process]).unwrap();
    let on = |asked: &Query| {
        let (slots, next) = slots(&chain, asked);
        let nodes = slots.into_iter().map(|slot| slot.placement.node[0]);
        (nodes.collect::<Vec<_>>(), next)
    };
    let (running, _) = slots(&chain, &of_compute(None, None));
    for slot in &running {
        let ruled = terms(&chain, slot.placement.id).unwrap_or_default();
        assert_eq!(slot.terms, ruled);
    }
    assert_eq!(running[1].terms, reserved);
    assert_eq!(on(&of_compute(None, None)), (vec![20, 21], None));
    assert_eq!(on(&of_compute(Some(21), None)), (vec![21], None));
    assert_eq!(on(&of_compute(Some(22), None)), (vec![], None));
    let wanting = |labels: &[&str]| Call {
        labels: labels.iter().map(|label| (*label).into()).collect(),
        caller: Some(STRANGER),
    };
    assert_eq!(on(&of_compute(None, Some(wanting(&[])))), (vec![20], None));
    assert_eq!(
        on(&of_compute(None, Some(wanting(&["gpu"])))),
        (vec![21], None)
    );
    let page = |after: Option<u8>| Query::Slots {
        program: "compute".into(),
        node: None,
        taking: None,
        after: after.map(key),
        limit: Some(1),
    };
    assert_eq!(on(&page(None)), (vec![20], Some(key(20))));
    assert_eq!(on(&page(Some(20))), (vec![21], Some(key(21))));
    assert_eq!(on(&page(Some(21))), (vec![], None), "the last one is idle");
}

fn permits(chain: &MockChain, programs: &[&str]) -> Vec<Option<Permitted>> {
    permits_on(chain, programs, None)
}

fn permits_on(chain: &MockChain, programs: &[&str], node: Option<u8>) -> Vec<Option<Permitted>> {
    let asked = Query::Permits {
        programs: programs.iter().map(|program| (*program).into()).collect(),
        node: node.map(key),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Permits(permits) => {
            let read = permits
                .iter()
                .map(|one| one.as_ref().map(|one| one.read().unwrap()));
            read.collect()
        }
        other => panic!("Permits answers Permits, not {other:?}"),
    }
}

const NOTES: &str = "acme/notes";

fn permit(program: &str, add: &[Capability], optional: &[Capability]) -> Op {
    Op::Permit {
        program: program.into(),
        add: Grants {
            grants: add.to_vec(),
            targets: Vec::new(),
        },
        optional: optional.to_vec(),
    }
}

#[test]
fn one_vote_adds_all_an_app_asks_of_computers_and_takes_nothing_from_it() {
    let chain = placed();
    let first = permit(NOTES, &[Capability::Submit], &[Capability::Screen]);
    let by_no_vote = chain.submit(as_key(DEPLOYER), PROGRAM, &first).unwrap_err();
    assert_eq!(by_no_vote.code, code::UNAUTHORIZED);
    assert_eq!(permits(&chain, &[NOTES]), [None]);
    enacted(&chain, &first).unwrap();
    let mut now = Permitted {
        grants: Grants {
            grants: vec![Capability::Submit],
            targets: Vec::new(),
        },
        optional: vec![Capability::Screen],
        does: Vec::new(),
        placed: false,
        given: abi::open::Later(None),
    };
    let twice_beside_none = permits(&chain, &[NOTES, "acme/none", NOTES]);
    assert_eq!(
        twice_beside_none,
        [Some(now.clone()), None, Some(now.clone())]
    );
    enacted(&chain, &permit(NOTES, &[], &[])).unwrap();
    assert_eq!(permits(&chain, &[NOTES]), [Some(now.clone())]);
    enacted(
        &chain,
        &permit(NOTES, &[Capability::Lane], &[Capability::Input]),
    )
    .unwrap();
    now.grants.grants.push(Capability::Lane);
    now.grants.grants.sort();
    now.optional.push(Capability::Input);
    now.optional.sort();
    assert_eq!(permits(&chain, &[NOTES]), [Some(now)]);
    enacted(&chain, &permit("acme/plain", &[], &[])).unwrap();
    assert_eq!(
        permits(&chain, &["acme/plain"]),
        [Some(Permitted::default())]
    );
    let too_many = Query::Permits {
        programs: vec![NOTES.into(); crate::MAX_PAGE as usize + 1],
        node: None,
    };
    let refused = chain.query::<_, Reply>(PROGRAM, &too_many).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

#[test]
fn a_power_more_waits_for_the_owner_of_each_computer_the_program_runs_on_and_is_added_whole() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
    let before = permits(&chain, &["compute"]);
    let more = permit("compute", &[Capability::Lane], &[Capability::Screen]);
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
    let sees = |program: &str| {
        let does = [Capability::Screen];
        places(&chain, OPERATOR_KEY, 20, program, &does, nobody_new()).unwrap();
    };
    sees("model");
    let refused = enacted(&chain, &more).unwrap_err();
    assert!(refused.message.contains(r#"{"place_within":"#), "{refused}");
    assert_eq!(permits(&chain, &["compute"]), before);
    sees("compute");
    enacted(&chain, &more).expect_err("no name of a power it was placed by says lane");
    let connects = Given {
        powers: vec![Capability::Lane, Capability::Abroad],
        ..Given::default()
    };
    gives(&chain, OPERATOR_KEY, 20, "compute", &connects).unwrap();
    enacted(&chain, &more).unwrap();
    let now = permits(&chain, &["compute"]).remove(0).unwrap();
    assert_eq!(now.optional, [Capability::Screen]);
    assert!(now.grants.grants.contains(&Capability::Lane));
}

#[test]
fn what_a_place_names_is_what_putting_a_program_there_takes_and_then_all_it_does() {
    let chain = placed();
    hosted(&chain, 20);
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
    let beside = [Capability::Secrets, Capability::Screen];
    enacted(&chain, &permit("compute", &[], &beside)).unwrap();
    let stands = |node: Option<u8>| {
        let one = permits_on(&chain, &["compute"], node).remove(0).unwrap();
        let mut by_name = one.gives().map_or_else(Vec::new, |gives| gives.powers);
        by_name.retain(|power| crate::named_by_place(*power));
        assert_eq!(by_name, one.does);
        (one.does, one.placed)
    };
    let builds_and = |power: Capability| {
        let mut does = [founded_grants(), vec![power]].concat();
        does.retain(|grant| crate::named_by_place(*grant));
        does.sort();
        does
    };
    assert_eq!(
        stands(Some(20)),
        (builds_and(Capability::Secrets), false),
        "the screen is asked for by itself"
    );
    let does = builds_and(Capability::Screen);
    places(&chain, OPERATOR_KEY, 20, "compute", &does, nobody_new()).unwrap();
    assert_eq!(stands(Some(20)), (does, true));
    describe(&chain, 20, Vec::new()).unwrap();
    assert!(stands(Some(20)).1, "it is there while nothing runs there");
    assert!(slots(&chain, &of_compute(Some(20), None)).0.is_empty());
    for no_such in [None, Some(99)] {
        assert_eq!(stands(no_such), (Vec::new(), false));
    }
}

fn computers(chain: &MockChain, which: Which, after: Option<u8>, limit: u32) -> Vec<Computer> {
    let asked = Query::Computers {
        which,
        after: after.map(key),
        limit: Some(limit),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Computers { computers, next } => {
            let read = computers.iter().map(|computer| computer.read().unwrap());
            let read: Vec<Computer> = read.collect();
            if next.is_some() {
                assert_eq!(next, read.last().map(|last| last.key.clone()));
            }
            read
        }
        other => panic!("Computers answers Computers, not {other:?}"),
    }
}

#[test]
fn a_computer_is_answered_whole_by_its_key_by_its_owner_and_among_all() {
    let chain = placed();
    chain.at(5, 0);
    hosted(&chain, 20);
    owned_by(&chain, 21, STRANGER);
    asking(&chain, 22, OPERATOR);
    for (by, other) in [(2, 20), (20, 2)] {
        let beside = Op::Beside { key: key(other) };
        chain.submit(as_key(by), PROGRAM, &beside).unwrap();
    }
    let most = Share {
        cpu: Some(2400),
        memory: None,
        disk: None,
    };
    let lends = Op::Lends {
        most: Open::of(&most),
    };
    chain.submit(as_key(20), PROGRAM, &lends).unwrap();
    let opens = Op::OpenMachine {
        node: key(20),
        open: true,
    };
    chain.submit(as_key(OPERATOR_KEY), PROGRAM, &opens).unwrap();
    let keys = |of: Vec<Computer>| Vec::from_iter(of.iter().map(|computer| computer.key[0]));
    let every = computers(&chain, Which::All, None, 10);
    let [first, second, third] = every.as_slice() else {
        panic!("three computers are listed: {every:?}");
    };
    assert_eq!((first.owner, first.since), (Some(OPERATOR), 5));
    assert_eq!(
        (first.beside.clone(), first.runs.clone()),
        (Some(key(2)), None)
    );
    let lent = first.lent.read().unwrap();
    assert_eq!(lent.share.read(), Some(Share::default()));
    assert_eq!(lent.most.and_then(|most| most.read()), Some(most));
    let anyone = [first, second, third].map(|computer| computer.lent.read().unwrap().anyone.0);
    assert_eq!(anyone, [true, false, false]);
    assert_eq!(
        (second.owner, second.beside.clone()),
        (Some(STRANGER), None)
    );
    assert_eq!(third.owner, None);
    let named = vec![key(22), key(20), key(99), key(2), key(20)];
    let by_key = computers(&chain, Which::Keys(named.clone()), None, 10);
    assert_eq!(
        by_key,
        [first.clone(), third.clone()],
        "a node's own key is not listed"
    );
    assert_eq!(
        computers(&chain, Which::Of(OPERATOR), None, 10),
        std::slice::from_ref(first)
    );
    assert_eq!(keys(computers(&chain, Which::All, None, 2)), [20, 21]);
    assert_eq!(keys(computers(&chain, Which::All, Some(21), 2)), [22]);
    assert_eq!(
        keys(computers(&chain, Which::Keys(named), Some(20), 10)),
        [22]
    );
    let too_many = Query::Computers {
        which: Which::Keys(vec![key(20); crate::MAX_PAGE as usize + 1]),
        after: None,
        limit: None,
    };
    let refused = chain.query::<_, Reply>(PROGRAM, &too_many).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}
