//! What an address's mail is encrypted under: its key at the role `encryption` from the first its readers'
//! devices make, and until then the last key it had of its own.
use ::program::code;
use encryption_role::{KEY_BEHIND, NO_KEY, Op as Told};
use other_encryption::SCHEME;

use super::hosted::*;
use crate::*;

fn readers(readers: &[u64]) -> Op {
    Op::SetReaders {
        mailbox: 1,
        readers: readers.to_vec(),
    }
}

#[test]
fn an_address_takes_mail_from_its_first_key_on_and_under_the_newest_alone() {
    let world = World::opened();
    assert_eq!(world.mailbox().taking, Taking::NotYet);
    let refused = world.comes(1, Place::default()).unwrap_err();
    assert_eq!(refused.code, NO_KEY, "{refused:?}");
    world.makes_a_key(1);
    let mailbox = world.mailbox();
    let under = Under {
        bound_to: PROGRAM.into(),
        version: 1,
        scheme: SCHEME.into(),
        public: PUBLIC.to_vec(),
    };
    let takes = (Taking::Mail, Some(under));
    assert_eq!((mailbox.taking, mailbox.under.0), takes);
    world.comes(1, Place::default()).unwrap();
    world.makes_a_key(1);
    let refused = world.comes(2, Place::default()).unwrap_err();
    assert_eq!(refused.code, KEY_BEHIND, "{refused:?}");
}

#[test]
fn a_content_key_of_any_scheme_is_kept_up_to_a_bound() {
    let world = World::keyed();
    let comes = |id: u8, content: usize| {
        let sealed = Sealed {
            content: vec![id; content],
            ..world.sealed(id, 1)
        };
        let place = Place::default();
        world.says(Said::Came {
            mailbox: 1,
            sealed,
            place,
        })
    };
    comes(1, CONTENT).unwrap();
    let refused = comes(2, CONTENT + 1).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{refused:?}");
}

#[test]
fn encryption_is_told_who_opens_an_address_in_each_op_that_changes_it() {
    let world = World::opened();
    let (kind, id) = (MAILBOX.to_owned(), "1".to_owned());
    let opened = Told::Create {
        kind: kind.clone(),
        id: id.clone(),
        openers: vec![ORTHORY, EDDY],
    };
    assert_eq!(world.told_of_keys(), [opened]);
    let change = |joined: &[u64], left: &[u64]| Told::Openers {
        kind: kind.clone(),
        id: id.clone(),
        joined: joined.to_vec(),
        left: left.to_vec(),
    };
    world.send(EDDY, readers(&[ORTHORY, EDDY, KEVIN])).unwrap();
    assert_eq!(world.told_of_keys(), [change(&[KEVIN], &[])]);
    world.send(EDDY, readers(&[ORTHORY, EDDY, KEVIN])).unwrap();
    assert_eq!(world.told_of_keys(), []);
    world.send(EDDY, readers(&[EDDY])).unwrap();
    assert_eq!(world.told_of_keys(), [change(&[], &[ORTHORY, KEVIN])]);
    world.send(EDDY, Op::Close { mailbox: 1 }).unwrap();
    assert_eq!(world.told_of_keys(), [change(&[], &[EDDY])]);
}

#[test]
fn an_address_whose_readers_change_before_an_upgrade_reached_it_is_told_of_whole() {
    let world = World::opened();
    world.knows_no_mailbox();
    world.told_of_keys();
    world.send(EDDY, readers(&[EDDY, KEVIN])).unwrap();
    let opened = Told::Create {
        kind: MAILBOX.to_owned(),
        id: "1".to_owned(),
        openers: vec![EDDY, KEVIN],
    };
    assert_eq!(world.told_of_keys(), [opened]);
    world.knows_no_mailbox();
    world.send(EDDY, Op::Close { mailbox: 1 }).unwrap();
    assert_eq!(world.told_of_keys(), []);
}

#[test]
fn a_reader_taken_off_ends_the_key_and_one_let_in_does_not() {
    let world = World::keyed();
    world.send(EDDY, readers(&[ORTHORY, EDDY, KEVIN])).unwrap();
    assert_eq!(world.mailbox().taking, Taking::Mail);
    world.send(EDDY, readers(&[EDDY, KEVIN])).unwrap();
    let mailbox = world.mailbox();
    let shut = (Taking::NewKeyOwed, None);
    assert_eq!((mailbox.taking, mailbox.under.0), shut);
    let refused = world.comes(1, Place::default()).unwrap_err();
    assert_eq!(refused.code, KEY_BEHIND, "{refused:?}");
    world.makes_a_key(1);
    assert_eq!(world.mailbox().taking, Taking::Mail);
}

#[test]
fn a_key_an_address_had_of_its_own_takes_mail_until_its_first_one_there() {
    let world = World::opened();
    world.had_its_own(3, &[ORTHORY, EDDY]);
    let mailbox = world.mailbox();
    assert_eq!((mailbox.taking, mailbox.under.0), (Taking::Mail, None));
    world.comes_to_its_own(1, 3).unwrap();
    let refused = world.comes_to_its_own(2, 2).unwrap_err();
    assert_eq!(refused.code, code::STALE, "{refused:?}");
    world.makes_a_key(1);
    let refused = world.comes_to_its_own(2, 3).unwrap_err();
    assert_eq!(refused.code, KEY_BEHIND, "{refused:?}");
    world.comes_to_its_own(1, 3).expect("it was kept before");
    world.comes(3, Place::default()).unwrap();
    assert_eq!(world.mailbox().key.unwrap().n, 3, "it opens the older mail");
}

#[test]
fn a_key_of_its_own_ends_with_whoever_or_whichever_device_held_it() {
    let world = World::opened();
    world.a_device_goes(ORTHORY);
    world.had_its_own(1, &[ORTHORY, EDDY]);
    assert_eq!(world.mailbox().taking, Taking::Mail, "it went before");
    world.a_device_goes(ORTHORY);
    assert_eq!(world.mailbox().taking, Taking::NewKeyOwed);
    let refused = world.comes_to_its_own(1, 1).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{refused:?}");
    world.had_its_own(2, &[ORTHORY, EDDY]);
    world.send(EDDY, readers(&[EDDY])).unwrap();
    assert_eq!(world.mailbox().taking, Taking::NewKeyOwed);
}

#[test]
fn an_app_that_would_set_a_key_of_its_own_is_told_to_update() {
    let world = World::opened();
    let key = Op::SetKey {
        mailbox: 1,
        public: vec![1; 1216],
        post: 1,
    };
    let refused = world.send(EDDY, key).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("update the app"), "{refused:?}");
}
