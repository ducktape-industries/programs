//! A device that joins its account's device group after a room was bound to an earlier emulation
//! epoch: what it reads, what it follows and when it may speak.
use super::*;

struct Late {
    laptop: Member,
    phone: Member,
    bo: Member,
    first: Vec<u8>,
    second: Vec<u8>,
    entered: Vec<u8>,
}

fn late() -> Late {
    let mut laptop = member(1);
    let mut phone = member(1);
    let mut bo = member(2);
    laptop.found(DEVICES).unwrap();
    let first = laptop.emulate(DEVICES).unwrap();
    let (key, held) = laptop.account_key().unwrap();
    laptop.hold_account_key(&held).unwrap();
    let (packages, _) = laptop.account_key_packages(&key, &first, 1).unwrap();
    bo.found(ROOM).unwrap();
    let (_, welcome) = bo.propose(ROOM, &packages, &[]).unwrap();
    bo.settle(ROOM, true).unwrap();
    laptop.join(ROOM, &welcome.unwrap()).unwrap();
    let (bind, _) = laptop
        .propose_emulated(ROOM, &first, None, &[], &[])
        .unwrap();
    laptop.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &bind), Ok(Heard::Moved)));
    let entered = laptop.snapshot(ROOM).unwrap();

    let package = phone.key_package(false).unwrap();
    let (_, welcome) = laptop.propose(DEVICES, &[package], &[]).unwrap();
    laptop.settle(DEVICES, true).unwrap();
    phone.join(DEVICES, &welcome.unwrap()).unwrap();
    let second = laptop.emulate(DEVICES).unwrap();
    assert_eq!(phone.emulate(DEVICES).unwrap(), second);
    assert_ne!(first, second);
    phone.hold_account_key(&held).unwrap();
    Late {
        laptop,
        phone,
        bo,
        first,
        second,
        entered,
    }
}

fn says(from: &mut Member, text: &[u8], to: [&mut Member; 2]) {
    let sent = from.say(ROOM, text).unwrap();
    for hearer in to {
        let heard = hearer.hear(ROOM, &sent);
        assert!(
            matches!(&heard, Ok(Heard::Said(said, _)) if said == text),
            "{:?}",
            heard.err()
        );
    }
}

#[test]
fn a_reader_of_a_room_the_account_shares_a_leaf_in_opens_a_peers_post_with_no_emulation_state() {
    let Late { laptop, mut bo, .. } = late();
    let reader = laptop.reader(ROOM).unwrap();
    let from_bo = bo.say(ROOM, b"to the account").unwrap();
    let mut past = Past::open(&reader).unwrap();
    assert_eq!(past.binding(), None);
    let heard = past.hear(&from_bo);
    assert!(
        matches!(&heard, Ok(Heard::Said(said, _)) if said == b"to the account"),
        "{:?}",
        heard.err()
    );
}

#[test]
fn a_late_device_reads_the_adopted_epoch_through_its_share_and_rebinds_before_it_speaks() {
    let Late {
        mut laptop,
        mut phone,
        mut bo,
        first,
        second,
        entered,
    } = late();
    let from_bo = bo.say(ROOM, b"before the phone").unwrap();
    let from_laptop = laptop.say(ROOM, b"from the laptop").unwrap();
    assert!(matches!(laptop.hear(ROOM, &from_bo), Ok(Heard::Said(..))));

    phone.adopt(ROOM, &entered).unwrap();
    assert_eq!(phone.epoch(ROOM), Some(2));
    assert_eq!(phone.binding(ROOM), Some(Binding::Missing(first.clone())));
    assert!(!phone.bound(ROOM));
    let Err(Refused(unread)) = phone.hear(ROOM, &from_bo) else {
        panic!("the phone holds no state of the first emulation epoch");
    };
    assert!(unread.contains("MissingEmulationEpochState"), "{unread}");
    let Err(Refused(unsent)) = phone.say(ROOM, b"under a sibling's epoch") else {
        panic!("the phone must not speak under an epoch it did not register");
    };
    assert!(unsent.contains("MissingEmulationEpochState"), "{unsent}");
    assert!(phone.share(&first).is_err());

    let mut past = Past::open(&entered).unwrap();
    assert_eq!(past.binding(), Some(first.clone()));
    past.hold_share(&first, &laptop.share(&first).unwrap())
        .unwrap();
    assert!(matches!(past.hear(&from_bo), Ok(Heard::Said(said, _)) if said == b"before the phone"));
    let sibling = past.hear(&from_laptop);
    assert!(
        matches!(&sibling, Ok(Heard::Said(said, _)) if said == b"from the laptop"),
        "{:?}",
        sibling.err()
    );

    let (rebind, _) = phone
        .propose_emulated(ROOM, &second, None, &[], &[])
        .unwrap();
    phone.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &rebind), Ok(Heard::Moved)));
    let followed = laptop.hear(ROOM, &rebind);
    assert!(matches!(followed, Ok(Heard::Moved)), "{:?}", followed.err());
    assert_eq!(
        (laptop.epoch(ROOM), phone.epoch(ROOM), bo.epoch(ROOM)),
        (Some(3), Some(3), Some(3))
    );
    assert!(phone.bound(ROOM));
    assert!(laptop.bound(ROOM));
    says(&mut phone, b"from the phone", [&mut bo, &mut laptop]);
    says(&mut laptop, b"back from the laptop", [&mut bo, &mut phone]);
    says(&mut bo, b"from bo", [&mut laptop, &mut phone]);
}

#[test]
fn a_late_device_follows_a_siblings_rebind_from_the_snapshot_it_adopted() {
    let Late {
        mut laptop,
        mut phone,
        mut bo,
        second,
        entered,
        ..
    } = late();
    phone.adopt(ROOM, &entered).unwrap();
    let (rebind, _) = laptop
        .propose_emulated(ROOM, &second, None, &[], &[])
        .unwrap();
    laptop.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &rebind), Ok(Heard::Moved)));
    let followed = phone.hear(ROOM, &rebind);
    assert!(matches!(followed, Ok(Heard::Moved)), "{:?}", followed.err());
    assert_eq!(phone.binding(ROOM), Some(Binding::Held));
    says(&mut phone, b"from the phone", [&mut bo, &mut laptop]);
    says(&mut laptop, b"back from the laptop", [&mut bo, &mut phone]);
}

#[test]
fn a_peers_commit_keeps_the_room_bound_to_the_epoch_the_late_device_lacks() {
    let Late {
        mut laptop,
        mut phone,
        mut bo,
        first,
        second,
        entered,
    } = late();
    phone.adopt(ROOM, &entered).unwrap();
    let (moved, _) = bo.propose(ROOM, &[], &[]).unwrap();
    bo.settle(ROOM, true).unwrap();
    assert!(matches!(laptop.hear(ROOM, &moved), Ok(Heard::Moved)));
    let followed = phone.hear(ROOM, &moved);
    assert!(matches!(followed, Ok(Heard::Moved)), "{:?}", followed.err());
    assert_eq!(phone.epoch(ROOM), Some(3));
    assert_eq!(phone.binding(ROOM), Some(Binding::Missing(first)));

    let (rebind, _) = phone
        .propose_emulated(ROOM, &second, None, &[], &[])
        .unwrap();
    phone.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &rebind), Ok(Heard::Moved)));
    assert!(matches!(laptop.hear(ROOM, &rebind), Ok(Heard::Moved)));
    assert!(phone.bound(ROOM));
    says(&mut phone, b"from the phone", [&mut bo, &mut laptop]);
}

#[test]
fn a_snapshot_a_sibling_took_at_an_epoch_the_late_device_registered_is_live_at_once() {
    let Late {
        mut laptop,
        mut phone,
        mut bo,
        second,
        ..
    } = late();
    let (rebind, _) = laptop
        .propose_emulated(ROOM, &second, None, &[], &[])
        .unwrap();
    laptop.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &rebind), Ok(Heard::Moved)));
    let entered = laptop.snapshot(ROOM).unwrap();
    let opening = laptop.say(ROOM, b"first at the new epoch").unwrap();
    assert!(matches!(bo.hear(ROOM, &opening), Ok(Heard::Said(..))));

    assert!(phone.adopt(DEVICES, &entered).is_err());
    phone.adopt(ROOM, &entered).unwrap();
    assert_eq!(phone.binding(ROOM), Some(Binding::Held));
    let first = laptop.say(ROOM, b"second at the new epoch").unwrap();
    assert!(matches!(bo.hear(ROOM, &first), Ok(Heard::Said(..))));
    assert!(matches!(phone.hear(ROOM, &first), Ok(Heard::Said(..))));
    says(&mut phone, b"from the phone", [&mut bo, &mut laptop]);
}

#[test]
fn a_device_lists_each_emulation_epoch_it_registered() {
    let Late {
        mut laptop,
        phone,
        first,
        second,
        ..
    } = late();
    let mut both = vec![first, second.clone()];
    both.sort();
    assert_eq!(laptop.emulations(), both);
    assert_eq!(phone.emulations(), vec![second]);
    laptop
        .cursors
        .retain(|row, _| !row.starts_with(EMULATIONS) && row != LISTED);
    assert!(
        laptop.emulations().is_empty(),
        "as a device kept before the list"
    );
    let third = laptop.emulate(DEVICES).unwrap();
    let mut all = [both.clone(), vec![third]].concat();
    all.sort();
    all.dedup();
    assert_eq!(
        laptop.emulations(),
        all,
        "listed once from the store, then kept"
    );
    for emulation in &both {
        assert!(laptop.share(emulation).is_ok());
    }
    let names: Vec<[u8; 32]> = both.iter().map(|id| share_name(id).unwrap()).collect();
    assert_ne!(names[0], names[1]);
    assert_eq!(share_name(&both[0]).unwrap(), names[0]);
}
