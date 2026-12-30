//! Who connects a domain and opens an address on it, and who reads it.
use ::program::code;
use resource_trait::{Posting, Resources as _, To, What};

use super::hosted::*;
use crate::*;

#[test]
fn an_owner_connects_a_domain_and_opens_an_address_on_it() {
    let world = World::founded();
    let refused = world.send(KEVIN, connected()).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let refused = world.send(EDDY, open(SUPPORT, &[EDDY])).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{refused:?}");
    world.send(EDDY, connected()).unwrap();
    let refused = world.send(KEVIN, open(SUPPORT, &[KEVIN])).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let opened = world.send(EDDY, open("Support@Example.org", &[EDDY, ORTHORY, EDDY]));
    assert_eq!(abi::decode::<u64>(&opened.unwrap()).unwrap(), 1);
    let mailbox = world.mailbox();
    assert_eq!(mailbox.address, SUPPORT);
    assert_eq!(mailbox.readers, [ORTHORY, EDDY]);
    assert_eq!(mailbox.taking, Taking::NotYet);
    let refused = world.send(EDDY, open(SUPPORT, &[EDDY])).unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS);
    let Reply::Mailbox(Some(found)) = world.ask(Query::AtAddress {
        address: "SUPPORT@example.org".into(),
    }) else {
        panic!("the address finds its mailbox")
    };
    assert_eq!(found.read().unwrap(), mailbox);
}

#[test]
fn a_mailbox_is_read_by_people_alone() {
    let world = World::founded();
    world.send(EDDY, connected()).unwrap();
    for readers in [&[][..], &[EDDY, TECH], &[EDDY, 7]] {
        let refused = world.send(EDDY, open(SUPPORT, readers)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{readers:?}");
    }
}

#[test]
fn its_conversation_follows_who_reads_it() {
    let world = World::opened();
    let asked = |kind: &str| Query::Members {
        kind: kind.into(),
        id: "1".into(),
        accounts: vec![ORTHORY, EDDY, KEVIN],
    };
    assert_eq!(
        world.ask(asked(MAILBOX)),
        Reply::Members(vec![ORTHORY, EDDY])
    );
    assert_eq!(world.ask(asked("room")), Reply::Members(vec![]));
    let readers = vec![EDDY, KEVIN];
    let now = Op::SetReaders {
        mailbox: 1,
        readers,
    };
    assert_eq!(
        world.send(KEVIN, now.clone()).unwrap_err().code,
        code::UNAUTHORIZED
    );
    world.send(ORTHORY, now).unwrap();
    let at = |account, following| ("1".to_owned(), account, following);
    assert_eq!(
        world.follows(),
        [
            at(ORTHORY, true),
            at(EDDY, true),
            at(ORTHORY, false),
            at(KEVIN, true)
        ]
    );
    assert_eq!(world.ask(asked(MAILBOX)), Reply::Members(vec![EDDY, KEVIN]));
    for (account, reads) in [(ORTHORY, false), (KEVIN, true)] {
        let may_post = Query::MayPost {
            kind: MAILBOX.into(),
            id: "1".into(),
            sender: Principal::Account(account),
        };
        assert_eq!(world.ask(may_post), Reply::MayPost(reads));
        let listed = Query::Mailboxes {
            reader: Some(account),
            page: PageRequest::first(10),
        };
        let Reply::Mailboxes(listed) = world.ask(listed) else {
            panic!("the mailboxes an account reads")
        };
        assert_eq!(listed.items.len(), usize::from(reads));
    }
}

#[test]
fn a_mailbox_is_named_and_kept_to_its_readers_whoever_asks() {
    let world = World::opened();
    let ctx = world.rows();
    let named = |what: What| Email::describe(&ctx, what).unwrap();
    let object = |kind: &str, id: &str| What::Object {
        kind: kind.into(),
        id: id.into(),
        part: Vec::new(),
    };
    let by_its_key = What::Item {
        key: address_key(SUPPORT),
    };
    for what in [object(MAILBOX, "1"), by_its_key] {
        let support = named(what).unwrap();
        assert_eq!(support.at.resource, resource(PROGRAM, 1));
        let label = support.label.unwrap();
        assert_eq!(
            (label.title.as_str(), label.path),
            (SUPPORT, vec!["1".to_owned()])
        );
    }
    let gone = What::Item {
        key: address_key("gone@example.org"),
    };
    for what in [object(MAILBOX, "2"), object("room", "1"), gone] {
        assert_eq!(named(what), None);
    }
    let access = Email::access(&ctx, MAILBOX, "1").unwrap().unwrap();
    assert_eq!((access.posting, access.threads), (Posting::Asked, false));
    let who = [ORTHORY, KEVIN].map(Principal::Account).to_vec();
    for to in [To::Post, To::TakePart, To::BeNamed, To::Answer] {
        let let_in = Email::admits(&ctx, MAILBOX, "1", to, who.clone()).unwrap();
        assert_eq!(let_in, [Principal::Account(ORTHORY)]);
    }
}

#[test]
fn a_new_reader_has_seen_what_came_before_them() {
    let world = World::keyed();
    world.comes(1, Place::default()).unwrap();
    world
        .send(
            EDDY,
            Op::SetReaders {
                mailbox: 1,
                readers: vec![ORTHORY, EDDY, KEVIN],
            },
        )
        .unwrap();
    assert!(world.threads(EDDY, false)[0].unread());
    assert!(!world.threads(KEVIN, false)[0].unread());
    assert_eq!(world.noticed(KEVIN), [""; 0]);
}
