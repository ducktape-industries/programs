//! A place whose group's id its program gives, and a reusable KeyPackage every device of its
//! account joins by, one room after another, those approved after it was made too.
use std::slice;

use super::*;

#[test]
fn a_place_takes_the_group_id_its_program_gives_and_keeps_it_across_a_reload() {
    let (mut ada, mut bo) = (member(1), member(2));
    let given = b"made on another network";
    assert!(!ada.is_named(ROOM, given));
    ada.name_group(ROOM, given);
    bo.name_group(ROOM, given);
    ada.found(ROOM).unwrap();
    let package = bo.key_package(false).unwrap();
    let (_, welcome) = ada.propose(ROOM, &[package], &[]).unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.expect("an add carries a Welcome"))
        .unwrap();

    let mut bo = Member::load(b"net", 2, group_of, &bo.kept()).unwrap();
    assert!(bo.is_named(ROOM, given));
    assert_eq!(bo.group_of(ROOM), given);
    let hello = ada.say(ROOM, b"hello").unwrap();
    let mut reader = Past::open(&bo.reader(ROOM).unwrap()).unwrap();
    assert!(matches!(reader.hear(&hello), Ok(Heard::Said(said, _)) if said == b"hello"));
    assert!(matches!(bo.hear(ROOM, &hello), Ok(Heard::Said(said, _)) if said == b"hello"));

    bo.name_group(ROOM, b"the next one");
    assert!(bo.is_named(ROOM, b"the next one") && !bo.is_named(ROOM, given));
    assert_eq!(bo.epoch(ROOM), None, "the next group is not joined yet");
}

#[test]
fn a_reusable_package_lets_every_device_of_its_account_into_one_room_after_another() {
    let (mut laptop, mut phone, mut bo) = (member(1), member(1), member(2));
    laptop.found(DEVICES).unwrap();
    let package = phone.key_package(false).unwrap();
    let (_, welcome) = laptop.propose(DEVICES, &[package], &[]).unwrap();
    laptop.settle(DEVICES, true).unwrap();
    phone
        .join(DEVICES, &welcome.expect("an add carries a Welcome"))
        .unwrap();
    let emulation = laptop.emulate(DEVICES).unwrap();
    assert_eq!(phone.emulate(DEVICES).unwrap(), emulation);
    let (key, held) = laptop.account_key().unwrap();
    laptop.hold_account_key(&held).unwrap();
    phone.hold_account_key(&held).unwrap();

    let made = laptop.account_packages(&key, &emulation, 2).unwrap();
    let mut packages = made.one_time;
    packages.push(made.last_resort.clone());
    let reusable: Vec<bool> = (packages.iter())
        .map(|package| laptop.last_resort(package).unwrap())
        .collect();
    assert_eq!(reusable, [false, false, true]);
    laptop.retain(DEVICES, &made.upload).unwrap();
    phone.retain(DEVICES, &made.upload).unwrap();

    for room in ["first", "second", "third"] {
        bo.found(room).unwrap();
        let (commit, welcome) = bo
            .propose(room, slice::from_ref(&made.last_resort), &[])
            .unwrap();
        bo.settle(room, true).unwrap();
        let welcome = welcome.expect("an add carries a Welcome");
        for device in [&mut laptop, &mut phone] {
            device.join_added(room, &welcome, &commit).unwrap();
            assert_eq!((device.leaf(room), device.epoch(room)), (Some(1), Some(1)));
        }
    }
}

#[test]
fn a_device_approved_after_a_reusable_package_was_made_joins_by_the_keys_left_for_it() {
    let (mut laptop, mut phone, mut bo) = (member(1), member(1), member(2));
    laptop.found(DEVICES).unwrap();
    let emulation = laptop.emulate(DEVICES).unwrap();
    let (key, held) = laptop.account_key().unwrap();
    laptop.hold_account_key(&held).unwrap();
    let made = laptop.account_packages(&key, &emulation, 1).unwrap();
    phone.hold_account_key(&held).unwrap();

    let mut invited = |room: &str| {
        bo.found(room).unwrap();
        let (commit, welcome) = bo
            .propose(room, slice::from_ref(&made.last_resort), &[])
            .unwrap();
        bo.settle(room, true).unwrap();
        let hello = bo.say(room, b"hello").unwrap();
        (commit, welcome.expect("an add carries a Welcome"), hello)
    };
    let (commit, welcome, _) = invited("before");
    let joined = phone.join_added("before", &welcome, &commit);
    assert!(joined.is_err(), "it never held the epoch the package is of");

    phone
        .hold_package(&form::write(&made.last_resort_keys))
        .unwrap();
    phone.join_added("before", &welcome, &commit).unwrap();
    for room in ["after", "later"] {
        let (commit, welcome, hello) = invited(room);
        phone.join_added(room, &welcome, &commit).unwrap();
        let heard = phone.hear(room, &hello);
        assert!(matches!(heard, Ok(Heard::Said(said, _)) if said == b"hello"));
    }
}
