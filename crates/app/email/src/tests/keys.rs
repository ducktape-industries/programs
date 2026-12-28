//! When a mailbox takes mail: from the first key a reader's device posts to its conversation, until
//! somebody or some device that held it leaves.
use ::program::code;

use super::hosted::*;
use crate::*;

#[test]
fn the_first_key_opens_the_mailbox() {
    let world = World::opened();
    let refused = world.send(EDDY, set_key(1, 1)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "no group yet: {refused:?}");
    world.seals(&[ORTHORY, EDDY], 1);
    let refused = world.send(EDDY, set_key(1, 1)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "no message: {refused:?}");
    let refused = world.keys(KEVIN, 1).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let somebody_elses = world.posts(ORTHORY);
    let refused = world.send(EDDY, set_key(1, somebody_elses)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{refused:?}");
    world.keys(EDDY, 1).unwrap();
    let mailbox = world.mailbox();
    assert_eq!(mailbox.taking, Taking::Mail);
    let key = mailbox.key.unwrap();
    assert_eq!((key.n, key.epoch, key.by), (1, 1, EDDY));
}

#[test]
fn a_key_is_taken_only_from_the_groups_newest_epoch() {
    let world = World::opened();
    world.seals(&[ORTHORY, EDDY], 1);
    let post = world.posts(EDDY);
    world.seals(&[ORTHORY, EDDY], 2);
    let refused = world.send(EDDY, set_key(1, post)).unwrap_err();
    assert_eq!(refused.code, code::STALE, "{refused:?}");
    world.owes_a_commit();
    let refused = world.keys(EDDY, 1).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{refused:?}");
}

#[test]
fn of_two_devices_that_make_a_key_at_once_one_does() {
    let world = World::keyed();
    let refused = world.keys(ORTHORY, 2).unwrap_err();
    assert_eq!(refused.code, code::STALE, "{refused:?}");
    assert_eq!(world.mailbox().key.unwrap().public, vec![1; 1216]);
}

#[test]
fn a_device_that_joins_is_handed_the_key_that_stands_and_mail_goes_on() {
    let world = World::keyed();
    world.seals(&[ORTHORY, EDDY, EDDY], 2);
    assert_eq!(world.mailbox().taking, Taking::Mail);
    world.comes(1, Place::default()).unwrap();
    world.keys(ORTHORY, 1).unwrap();
    let key = world.mailbox().key.unwrap();
    assert_eq!((key.n, key.epoch, key.by), (1, 2, ORTHORY));
}

#[test]
fn a_device_that_goes_ends_the_key_it_held() {
    let world = World::keyed();
    world.a_device_goes(ORTHORY);
    assert_eq!(world.mailbox().taking, Taking::NewKeyOwed);
    let refused = world.comes(1, Place::default()).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{refused:?}");
    let refused = world.keys(EDDY, 1).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{refused:?}");
    world.keys(EDDY, 2).unwrap();
    assert_eq!(world.mailbox().taking, Taking::Mail);
    let refused = world.comes(1, Place::default()).unwrap_err();
    assert_eq!(refused.code, code::STALE, "sealed to key 1: {refused:?}");
}

#[test]
fn a_reader_taken_off_ends_the_key_they_held() {
    let world = World::keyed();
    let alone = Op::SetReaders {
        mailbox: 1,
        readers: vec![EDDY],
    };
    world.send(EDDY, alone).unwrap();
    assert_eq!(world.mailbox().taking, Taking::NewKeyOwed);
    let joined = Op::SetReaders {
        mailbox: 1,
        readers: vec![EDDY, KEVIN],
    };
    world.seals(&[EDDY], 2);
    world.keys(EDDY, 2).unwrap();
    world.send(EDDY, joined).unwrap();
    assert_eq!(world.mailbox().taking, Taking::Mail, "nobody left");
}

#[test]
fn a_device_that_went_before_the_key_was_made_does_not_end_it() {
    let world = World::opened();
    world.a_device_goes(ORTHORY);
    world.seals(&[ORTHORY, EDDY], 1);
    world.keys(EDDY, 1).unwrap();
    assert_eq!(world.mailbox().taking, Taking::Mail);
}
