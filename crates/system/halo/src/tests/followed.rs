//! Code on computers follows where it runs, whose the computers are and where nodes meet, so an answer names
//! the rows it was read from and a change writes one of them.
use conformance::heard_to_change;

use super::slots::{OPERATOR_KEY, hosted, place, placed, placed_on, places};
use super::*;
use crate::{Callers, Which};

#[test]
fn whoever_follows_the_computers_hears_them_change() {
    let chain = placed();
    let hears = |query: Query, change: &dyn Fn()| {
        heard_to_change::<Halo>(chain.host(PROGRAM), &chain.env(PROGRAM), &query, change);
    };
    let computer = Query::Computers {
        which: Which::Keys(vec![key(20)]),
        after: None,
        limit: None,
    };
    hears(computer, &|| hosted(&chain, 20));
    let slots = |node: Option<u8>| Query::Slots {
        program: "compute".into(),
        node: node.map(key),
        taking: None,
        after: None,
        limit: None,
    };
    hears(slots(None), &|| {
        place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
    });
    hosted(&chain, 21);
    hears(slots(Some(21)), &|| {
        place(&chain, OPERATOR_KEY, 21, "compute").unwrap();
    });
    let meets = Coordinator {
        key: key(7),
        at: "a.example:9100".into(),
    };
    let named = Op::Coordinators { list: vec![meets] };
    hears(Query::Coordinators, &|| enacted(&chain, &named).unwrap());
}

#[test]
fn whoever_follows_a_slot_hears_whom_it_takes_change_by_its_owner_and_by_the_vote() {
    let chain = placed();
    hosted(&chain, 21);
    place(&chain, OPERATOR_KEY, 21, "compute").unwrap();
    let id = placed_on(&chain, "compute", 21).unwrap();
    let its_slot = Query::Slots {
        program: "compute".into(),
        node: Some(key(21)),
        taking: None,
        after: None,
        limit: None,
    };
    let hears = |change: &dyn Fn()| {
        heard_to_change::<Halo>(chain.host(PROGRAM), &chain.env(PROGRAM), &its_slot, change);
    };
    let its_owner = |op: Op| {
        let sent = chain.submit(as_key(OPERATOR_KEY), PROGRAM, &op);
        sent.map(drop).unwrap();
    };
    let opens = |open| Op::OpenMachine {
        node: key(21),
        open,
    };
    let sends = |sends| Op::SendWork {
        node: key(21),
        program: "compute".into(),
        sends,
    };
    hears(&|| {
        let names_one = Callers::Named(vec![STRANGER]);
        places(&chain, OPERATOR_KEY, 21, "compute", &[], names_one).unwrap();
    });
    hears(&|| its_owner(opens(true)));
    hears(&|| enacted(&chain, &sends(true)).unwrap());
    hears(&|| its_owner(opens(false)));
    hears(&|| enacted(&chain, &sends(false)).unwrap());
    hears(&|| {
        places(&chain, OPERATOR_KEY, 21, "compute", &[], Callers::Everyone).unwrap();
    });
    hears(&|| enacted(&chain, &Op::Terms { id, terms: None }).unwrap());
    hears(&|| its_owner(Op::Unplace { id }));
}
