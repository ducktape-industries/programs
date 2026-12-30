//! Code on computers follows where it runs, whose the computers are and where nodes meet, so an answer names
//! the rows it was read from and a change writes one of them.
use conformance::heard_to_change;

use super::slots::{OPERATOR_KEY, hosted, place, placed};
use super::*;
use crate::Which;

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
