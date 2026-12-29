//! Who decides about an address: the network's owners till one hands it on, and then nobody but whom
//! it was handed to. And what is left of an address once whoever decides closes it.
use std::collections::BTreeSet;

use ::program::code;
use ownership::Party;

use super::hosted::*;
use crate::*;

const MINA: &str = "mina+orders@example.org";
const JOON: &str = "joon+orders@example.org";

fn read_by(mailbox: MailboxId, readers: &[u64]) -> Op {
    Op::SetReaders {
        mailbox,
        readers: readers.to_vec(),
    }
}

fn handed(address: &str, to: u64) -> ownership::Op {
    ownership::Op::Transfer {
        program: PROGRAM.into(),
        key: address_key(address),
        to: Party::Account(to),
    }
}

fn is_open(world: &World, asked: &str) -> bool {
    let address = asked.into();
    match world.ask(Query::Takes { address }) {
        Reply::Mailbox(found) => found.is_some(),
        other => panic!("{other:?}"),
    }
}

fn refused(world: &World, by: u64, op: Op) -> String {
    world.send(by, op).unwrap_err().code
}

/// What knows the mails of a closed address again: the ids it had, and the mailbox they are filed under.
const KNOWN: [&str; 2] = ["h/", "k/"];

/// The tables that have a row they had none of before the first address, but for the numbers given out.
fn left_of_an_address(world: &World) -> BTreeSet<String> {
    let before = World::founded();
    before.send(EDDY, connected()).unwrap();
    let before = &before.chain.host(PROGRAM).borrow().state;
    let kept = &world.chain.host(PROGRAM).borrow().state;
    let left = kept.keys().filter(|key| !before.contains_key(*key));
    left.map(|key| String::from_utf8_lossy(&key[..2]).into_owned())
        .filter(|table| table != "ne")
        .collect()
}

#[test]
fn every_owner_decides_till_the_address_is_handed_to_one_who_decides_alone() {
    let world = World::opened();
    world.send(ORTHORY, read_by(1, &[EDDY])).unwrap();
    assert_eq!(
        refused(&world, KEVIN, read_by(1, &[KEVIN])),
        code::UNAUTHORIZED
    );
    world
        .asks_ownership(ORTHORY, handed(SUPPORT, EDDY))
        .unwrap();
    for op in [read_by(1, &[ORTHORY, EDDY]), Op::Close { mailbox: 1 }] {
        assert_eq!(refused(&world, ORTHORY, op), code::UNAUTHORIZED);
    }
    assert_eq!(world.mailbox().readers, [EDDY]);
    let back = world.asks_ownership(ORTHORY, handed(SUPPORT, ORTHORY));
    assert_eq!(back.unwrap_err().code, code::UNAUTHORIZED);
    world.send(EDDY, read_by(1, &[EDDY, KEVIN])).unwrap();
    assert_eq!(world.mailbox().readers, [EDDY, KEVIN]);
}

#[test]
fn whoever_an_address_is_handed_to_need_not_own_the_network() {
    let world = World::opened();
    world.asks_ownership(EDDY, handed(SUPPORT, KEVIN)).unwrap();
    world.send(KEVIN, read_by(1, &[KEVIN])).unwrap();
    assert_eq!(world.mailbox().readers, [KEVIN]);
    let another = open("hello@example.org", &[KEVIN]);
    assert_eq!(refused(&world, KEVIN, another), code::UNAUTHORIZED);
}

#[test]
fn an_upgrade_tells_ownership_of_every_address_opened_before_and_until_then_nobody_decides() {
    moves::listed(PROGRAM, crate::upgrade::MOVES);
    let mut world = World::opened();
    let others: Vec<String> = (0..40).map(|n| format!("n{n}@example.org")).collect();
    for address in &others {
        world.send(EDDY, open(address, &[EDDY])).unwrap();
        world.has_no_record_of(address);
    }
    world.asks_ownership(EDDY, handed(SUPPORT, KEVIN)).unwrap();
    for op in [read_by(2, &[KEVIN]), Op::Close { mailbox: 2 }] {
        assert_eq!(refused(&world, KEVIN, op.clone()), code::WRONG_STATE);
        assert_eq!(refused(&world, ORTHORY, op), code::WRONG_STATE);
    }
    world.upgraded();
    (0..4).for_each(|_| world.blocks(1));
    for (address, mailbox) in others.iter().zip(2..) {
        assert_eq!(
            refused(&world, KEVIN, read_by(mailbox, &[KEVIN])),
            code::UNAUTHORIZED
        );
        world
            .asks_ownership(ORTHORY, handed(address, EDDY))
            .unwrap();
    }
    world.upgraded();
    (0..4).for_each(|_| world.blocks(1));
    world.send(KEVIN, read_by(1, &[KEVIN])).unwrap();
    world.send(EDDY, read_by(41, &[EDDY])).unwrap();
    assert_eq!(
        refused(&world, ORTHORY, read_by(41, &[ORTHORY])),
        code::UNAUTHORIZED,
        "what was handed on stays so, however often an upgrade tells of it"
    );
}

#[test]
fn a_closed_address_is_gone_at_once_with_all_but_what_knows_its_mails_again() {
    let mut world = World::keyed();
    for id in 1..=60 {
        world.comes(id, Place::default()).unwrap();
    }
    let body = world.mail(60).unwrap().sealed.body[0];
    world.chain.end_custody_as_its_putter_does(&body);
    world.send(EDDY, Op::Close { mailbox: 1 }).unwrap();
    assert!(!is_open(&world, SUPPORT));
    assert_eq!(
        world.ask(Query::Mailbox { mailbox: 1 }),
        Reply::Mailbox(None)
    );
    assert_eq!(world.threads(EDDY, false), []);
    assert_eq!(world.mail(60), None);
    let members = Query::Members {
        kind: MAILBOX.into(),
        id: "1".into(),
        accounts: vec![ORTHORY, EDDY],
    };
    assert_eq!(world.ask(members), Reply::Members(vec![]));
    let late = world.comes(61, Place::default()).unwrap_err();
    assert_eq!(late.code, code::NOT_FOUND);
    (0..12).for_each(|_| world.blocks(1));
    assert!(!world.chain.keeps_blob(&body));
    for reader in [ORTHORY, EDDY] {
        assert_eq!(world.noticed(reader), [""; 0]);
        let follows = world.follows();
        let last = follows.iter().rfind(|(_, account, _)| *account == reader);
        assert_eq!(last, Some(&("1".to_owned(), reader, false)));
    }
    assert_eq!(left_of_an_address(&world), KNOWN.map(str::to_owned).into());
}

/// Has the statement of mail 1 to `address` sent once more, and says whether email kept it once more.
fn comes_back(world: &World, address: &str) -> bool {
    world.comes_to(address, 1).unwrap();
    world.mail(2).is_some()
}

#[test]
fn a_mail_does_not_come_back_to_an_address_that_was_closed_and_opened_again() {
    let mut world = World::keyed();
    world.comes_to(SUPPORT, 1).unwrap();
    world.send(EDDY, Op::Close { mailbox: 1 }).unwrap();
    (0..4).for_each(|_| world.blocks(1));
    world.send(EDDY, open(SUPPORT, &[ORTHORY, EDDY])).unwrap();
    world.keys_of(2, EDDY, 1).unwrap();
    assert!(!comes_back(&world, SUPPORT));
    world.comes_to(SUPPORT, 2).unwrap();
    assert_eq!(world.mail(2).unwrap().mailbox, 2);
    world.send(EDDY, Op::Close { mailbox: 2 }).unwrap();
    world.send(EDDY, open(SUPPORT, &[EDDY])).unwrap();
    world.keys_of(3, EDDY, 1).unwrap();
    for id in [1, 2] {
        world.comes_to(SUPPORT, id).unwrap();
    }
    assert_eq!(world.mail(3), None);
}

#[test]
fn a_mail_does_not_come_back_to_an_address_that_an_ending_takes_since() {
    for its_own in [false, true] {
        let mut world = World::ending();
        if its_own {
            world.send(EDDY, open(MINA, &[ORTHORY, EDDY])).unwrap();
            world.keys_of(2, EDDY, 1).unwrap();
        }
        world.comes_to(MINA, 1).unwrap();
        world.send(EDDY, Op::Close { mailbox: 2 }).unwrap();
        assert!(!comes_back(&world, MINA), "while it is cleared");
        (0..4).for_each(|_| world.blocks(1));
        assert!(!comes_back(&world, MINA));
        let address = MINA.into();
        let appeared = world.ask(Query::AtAddress { address });
        assert_eq!(appeared, Reply::Mailbox(None));
        world.comes_to(MINA, 2).unwrap();
        assert!(world.mail(2).is_some(), "a new one makes it appear");
    }
}

#[test]
fn a_mail_does_not_come_back_to_an_ending_opened_again_before_its_addresses_are_cleared() {
    let mut world = World::ending();
    let names: Vec<String> = (0..60)
        .map(|n| format!("n{n}+orders@example.org"))
        .collect();
    let mut came: Vec<(&str, u8)> = names.iter().map(String::as_str).zip(1..).collect();
    for (name, id) in &came {
        world.comes_to(name, *id).unwrap();
    }
    world.send(EDDY, Op::Close { mailbox: 1 }).unwrap();
    world.send(EDDY, open(ENDING, &[ORTHORY, EDDY])).unwrap();
    world.keys_of(62, EDDY, 1).unwrap();
    let newest = |world: &World, came: &[(&str, u8)]| {
        for (name, id) in came {
            world.comes_to(name, *id).unwrap();
        }
        (61..).take_while(|mail| world.mail(*mail).is_some()).last()
    };
    assert_eq!(
        newest(&world, &came),
        None,
        "none of it is cleared but a page"
    );
    came.push((&names[0], 61));
    assert_eq!(newest(&world, &came), Some(61), "a new one is kept");
    (0..130).for_each(|_| world.blocks(1));
    assert_eq!(newest(&world, &came), Some(61));
}

#[test]
fn an_address_closed_and_opened_again_is_a_new_one_that_any_owner_decides_about() {
    let world = World::opened();
    world
        .asks_ownership(ORTHORY, handed(SUPPORT, EDDY))
        .unwrap();
    world.send(EDDY, Op::Close { mailbox: 1 }).unwrap();
    world.send(ORTHORY, open(SUPPORT, &[ORTHORY])).unwrap();
    let address = SUPPORT.into();
    let Reply::Mailbox(Some(opened)) = world.ask(Query::AtAddress { address }) else {
        panic!("the address is open again")
    };
    let opened = opened.read().unwrap();
    assert_eq!((opened.id, opened.key), (2, None));
    world.send(EDDY, read_by(2, &[EDDY])).unwrap();
}

#[test]
fn whoever_decides_about_an_ending_closes_an_address_under_it() {
    let mut world = World::ending();
    world.comes_to(MINA, 1).unwrap();
    world.comes_to(JOON, 2).unwrap();
    world.asks_ownership(ORTHORY, handed(ENDING, EDDY)).unwrap();
    let close = Op::Close { mailbox: 2 };
    assert_eq!(refused(&world, ORTHORY, close.clone()), code::UNAUTHORIZED);
    assert_eq!(world.noticed(ORTHORY).len(), 2);
    world.send(EDDY, close).unwrap();
    assert_eq!(world.mail(1), None);
    assert_eq!(world.noticed(ORTHORY).len(), 1);
    (0..4).for_each(|_| world.blocks(1));
    world.comes_to(MINA, 3).unwrap();
    let address = MINA.into();
    let Reply::Mailbox(Some(anew)) = world.ask(Query::AtAddress { address }) else {
        panic!("it appears again with its next mail")
    };
    assert_eq!(anew.read().unwrap().id, 4);
}

#[test]
fn a_closed_ending_takes_every_address_under_it_along() {
    let mut world = World::ending();
    let names: Vec<String> = (0..60)
        .map(|n| format!("n{n}+orders@example.org"))
        .collect();
    for (name, id) in names.iter().zip(1..) {
        world.comes_to(name, id).unwrap();
    }
    world.send(EDDY, Op::Close { mailbox: 1 }).unwrap();
    for name in &names {
        assert!(!is_open(&world, name), "{name}");
        let address = name.clone();
        assert_eq!(
            world.ask(Query::AtAddress { address }),
            Reply::Mailbox(None)
        );
    }
    assert_eq!(world.mail(1), None);
    (0..130).for_each(|_| world.blocks(1));
    assert_eq!(world.noticed(ORTHORY), [""; 0]);
    assert_eq!(left_of_an_address(&world), KNOWN.map(str::to_owned).into());
}
