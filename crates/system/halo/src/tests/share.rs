//! How much of a computer its owner lets the network use: who says it, what is refused, and when it goes.
use super::*;

use crate::{Lent, Open, Share};

const COMPUTER: u8 = 20;

const LENDS: Share = Share {
    cpu: Some(2400),
    memory: Some(64 << 30),
    disk: None,
};

const HALF: Share = Share {
    cpu: Some(1200),
    memory: Some(32 << 30),
    disk: None,
};

fn tells(chain: &MockChain, most: &Share) -> Result<(), Error> {
    let most = Open::of(most);
    (chain.submit(as_key(COMPUTER), PROGRAM, &Op::Lends { most })).map(drop)
}

fn limits(chain: &MockChain, by: u64, to: &Share) -> Result<(), Error> {
    let op = Op::LimitUse {
        node: key(COMPUTER),
        to: Open::of(to),
    };
    (chain.submit(as_key(owner_key(by)), PROGRAM, &op)).map(drop)
}

fn lent(chain: &MockChain, n: u8) -> Option<(Share, Option<Share>)> {
    let asked = Query::Lent { node: key(n) };
    let Reply::Lent(lent) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Lent answers Lent");
    };
    let Lent { share, most, .. } = lent?.read().unwrap();
    Some((share.read().unwrap(), most.map(|most| most.read().unwrap())))
}

fn owned() -> MockChain {
    let chain = chain();
    owned_by(&chain, COMPUTER, PLACER);
    chain.hold(key(owner_key(STRANGER)), STRANGER);
    chain
}

#[test]
fn an_owner_alone_says_how_much_the_network_uses_and_takes_the_limit_away_again() {
    let chain = owned();
    let none = Share::default();
    assert_eq!(lent(&chain, COMPUTER), Some((none.clone(), None)));
    assert_eq!(lent(&chain, 99), None);
    tells(&chain, &LENDS).unwrap();
    limits(&chain, PLACER, &HALF).unwrap();
    assert_eq!(lent(&chain, COMPUTER), Some((HALF, Some(LENDS))));
    let refused = limits(&chain, STRANGER, &none).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let more = Share {
        cpu: Some(9900),
        ..none.clone()
    };
    limits(&chain, PLACER, &more).unwrap();
    assert_eq!(lent(&chain, COMPUTER), Some((more, Some(LENDS))));
    limits(&chain, PLACER, &none).unwrap();
    assert_eq!(lent(&chain, COMPUTER), Some((none, Some(LENDS))));
}

#[test]
fn a_limit_the_computer_would_not_keep_is_refused_and_taking_one_away_never_is() {
    let chain = owned();
    let untold = limits(&chain, PLACER, &HALF).unwrap_err();
    assert!(untold.message.contains("has not said"), "{untold:?}");
    limits(&chain, PLACER, &Share::default()).unwrap();
    tells(&chain, &LENDS).unwrap();
    let on_disk = Share {
        disk: Some(200 << 30),
        ..HALF
    };
    let unkept = limits(&chain, PLACER, &on_disk).unwrap_err();
    assert!(unkept.message.contains("a limit on disk"), "{unkept:?}");
    let nothing = Share {
        memory: Some(0),
        ..HALF
    };
    let nothing = limits(&chain, PLACER, &nothing).unwrap_err();
    assert_eq!(nothing.code, code::INVALID_INPUT);
    assert_eq!(
        lent(&chain, COMPUTER),
        Some((Share::default(), Some(LENDS)))
    );
}

#[test]
fn what_a_computer_can_do_told_anew_clears_the_most_and_leaves_the_owners_word() {
    let chain = owned();
    tells(&chain, &LENDS).unwrap();
    limits(&chain, PLACER, &HALF).unwrap();
    super::slots::describe(&chain, COMPUTER, vec![Capability::Process]).unwrap();
    assert_eq!(lent(&chain, COMPUTER), Some((HALF, None)));
}

#[test]
fn a_computer_that_changes_hands_or_leaves_keeps_no_limit_of_its_old_owner() {
    let chain = owned();
    tells(&chain, &LENDS).unwrap();
    limits(&chain, PLACER, &HALF).unwrap();
    owned_by(&chain, COMPUTER, STRANGER);
    let whole = Share::default();
    assert_eq!(lent(&chain, COMPUTER), Some((whole, Some(LENDS))));
    limits(&chain, STRANGER, &HALF).unwrap();
    let unlist = Op::Unlist {
        node: key(COMPUTER),
    };
    (chain.submit(as_key(owner_key(STRANGER)), PROGRAM, &unlist)).unwrap();
    assert_eq!(lent(&chain, COMPUTER), None);
    let unlisted = tells(&chain, &LENDS).unwrap_err();
    assert_eq!(unlisted.code, code::NOT_FOUND);
}

#[test]
fn a_limit_reads_in_cpus_and_gigabytes_where_its_owner_is_asked_for_it() {
    let said = |to: Share| {
        let op = Op::LimitUse {
            node: key(COMPUTER),
            to: Open::of(&to),
        };
        let told = crate::describe(&op);
        let limits = told.fields.into_iter().skip(1).map(|field| field.value);
        (told.title, limits.collect::<Vec<_>>())
    };
    let text = |text: &str| describe::Value::text(text);
    let (title, limits) = said(Share {
        cpu: Some(1920),
        memory: Some(3 << 29),
        disk: None,
    });
    assert_eq!(title, "Limit how much of a computer this workspace uses");
    assert_eq!(limits, [text("19.2"), text("1.5 GB"), text("no limit")]);
    let (title, limits) = said(Share::default());
    assert_eq!(title, "Let this workspace use a computer without a limit");
    assert_eq!(limits, []);
}
