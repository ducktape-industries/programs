use super::*;

const ROOM: &str = "dm-1-2";

fn group_of(chain: &[u8], place: &str) -> Vec<u8> {
    [chain, place.as_bytes()].concat()
}

fn member(account: u64) -> Member {
    Member::new(b"net", account, group_of).unwrap()
}

#[test]
fn a_founder_adds_a_device_by_its_key_package_and_both_hear_each_other_after_a_reload() {
    set_time(1_800_000_000_000);
    let mut ada = member(1);
    let mut bo = member(2);
    ada.found(ROOM).unwrap();
    let package = bo.key_package(false).unwrap();
    let (commit, welcome) = ada.propose(ROOM, &[package], &[]).unwrap();
    assert!(!commit.is_empty());
    let next = ada.export_pending(ROOM, "key", 32).unwrap();
    assert_ne!(next, ada.export(ROOM, "key", 32).unwrap());
    ada.settle(ROOM, true).unwrap();
    assert_eq!(
        ada.export(ROOM, "key", 32).unwrap(),
        next,
        "the pending epoch's secret is the next one"
    );
    bo.join(ROOM, &welcome.expect("an add carries a Welcome"))
        .unwrap();
    assert_eq!((ada.epoch(ROOM), bo.epoch(ROOM)), (Some(1), Some(1)));
    assert_eq!(bo.leaf(ROOM), Some(1));
    assert_eq!(
        ada.export(ROOM, "key", 32).unwrap(),
        bo.export(ROOM, "key", 32).unwrap(),
        "one exported secret"
    );

    let hello = ada.say(ROOM, b"hello").unwrap();
    let mut bo = Member::load(b"net", 2, group_of, &bo.kept()).unwrap();
    let ada_is = mls_groups::credential(b"net", 1);
    assert!(
        matches!(bo.hear(ROOM, &hello), Ok(Heard::Said(said, by)) if said == b"hello" && by == ada_is)
    );
    assert!(bo.hear(ROOM, &hello).is_err(), "a message key opens once");

    let removed = ada.propose(ROOM, &[], &[1]).unwrap().0;
    ada.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &removed), Ok(Heard::Removed)));
    assert_eq!(bo.epoch(ROOM), None);
}

#[test]
fn a_commit_the_program_refused_is_cleared_and_the_one_it_took_is_heard() {
    set_time(1_800_000_000_000);
    let mut ada = member(1);
    let mut bo = member(2);
    let mut cy = member(3);
    ada.found(ROOM).unwrap();
    let (_, welcome) = ada
        .propose(ROOM, &[bo.key_package(false).unwrap()], &[])
        .unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.unwrap()).unwrap();

    let last = cy.key_package(true).unwrap();
    assert_eq!(ada.last_resort(&last), Some(true));
    let taken = bo
        .propose(ROOM, &[cy.key_package(false).unwrap()], &[])
        .unwrap();
    assert_eq!(bo.pending(ROOM), Some(taken.0.clone()));
    ada.propose(ROOM, &[last], &[]).unwrap();
    bo.settle(ROOM, true).unwrap();
    ada.settle(ROOM, false).unwrap();
    assert!(matches!(ada.hear(ROOM, &taken.0), Ok(Heard::Moved)));
    cy.join(ROOM, &taken.1.unwrap()).unwrap();
    assert_eq!(
        (ada.epoch(ROOM), bo.epoch(ROOM), cy.epoch(ROOM)),
        (Some(2), Some(2), Some(2))
    );
}

#[test]
fn kept_bytes_open_only_under_their_key_and_label() {
    let key = [7u8; 32];
    let sealed = kept::seal(&key, [1u8; 24], "mls/state", b"groups").unwrap();
    assert_eq!(
        kept::open(&key, "mls/state", &sealed).as_deref(),
        Some(&b"groups"[..])
    );
    assert_eq!(kept::open(&key, "mls/post/x/1", &sealed), None);
    assert_eq!(kept::open(&[8u8; 32], "mls/state", &sealed), None);
}

#[test]
fn changes_remove_gone_and_rejoining_leaves_and_add_leafless_devices() {
    let leaf = |device: u8, rejoining: bool| {
        Some(mls_groups::Leaf {
            device: vec![device],
            account: u64::from(device),
            mls_signature_key: [device; 32],
            added: 0,
            rejoining,
        })
    };
    let group = mls_groups::Group {
        group_id: vec![0],
        epoch: 3,
        leaves: vec![leaf(1, false), None, leaf(2, false), leaf(3, true)],
        behind: true,
        seated: Vec::new(),
    };
    let target = |device: u8| Target {
        device: vec![device],
        mls_signature_key: [device; 32],
    };
    let renewed = Target {
        device: vec![1],
        mls_signature_key: [9; 32],
    };
    let wanted = [renewed, target(3), target(4)];
    assert_eq!(
        changes(&group, &wanted),
        (vec![0, 2, 3], vec![vec![1], vec![3], vec![4]])
    );
}

#[test]
fn a_snapshot_taken_on_entering_an_epoch_opens_its_messages_after_the_device_used_their_keys() {
    set_time(1_800_000_000_000);
    let mut ada = member(1);
    let mut bo = member(2);
    ada.found(ROOM).unwrap();
    ada.found("dm-1-3").unwrap();
    let package = bo.key_package(false).unwrap();
    let (_, welcome) = ada.propose(ROOM, &[package], &[]).unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.expect("an add carries a Welcome"))
        .unwrap();
    let entered = bo.snapshot(ROOM).unwrap();

    let hello = ada.say(ROOM, b"hello").unwrap();
    let mine = bo.say(ROOM, b"mine").unwrap();
    assert!(matches!(bo.hear(ROOM, &hello), Ok(Heard::Said(..))));
    assert!(bo.hear(ROOM, &hello).is_err(), "a message key opens once");

    let mut past = Past::open(&entered).unwrap();
    assert_eq!(past.epoch(), 1);
    let ada_is = mls_groups::credential(b"net", 1);
    assert!(
        matches!(past.hear(&hello), Ok(Heard::Said(said, by)) if said == b"hello" && by == ada_is)
    );
    let bo_is = mls_groups::credential(b"net", 2);
    assert!(
        matches!(past.hear(&mine), Ok(Heard::Said(said, by)) if said == b"mine" && by == bo_is),
        "the snapshot holder's own post opens too"
    );
    let other = ada.say("dm-1-3", b"elsewhere").unwrap();
    assert!(past.hear(&other).is_err(), "a snapshot holds one group");

    let removed = ada.propose(ROOM, &[], &[1]).unwrap().0;
    ada.settle(ROOM, true).unwrap();
    let mut past = Past::open(&entered).unwrap();
    assert!(matches!(past.hear(&removed), Ok(Heard::Removed)));
}

#[test]
fn a_state_kept_by_the_build_before_virtual_clients_loads_hears_and_speaks() {
    set_time(1_800_000_000_000);
    let mut ada = Member::load(b"net", 1, group_of, include_bytes!("kept/ada")).unwrap();
    let mut bo = Member::load(b"net", 2, group_of, include_bytes!("kept/bo")).unwrap();
    assert!(matches!(
        ada.hear(ROOM, include_bytes!("kept/after")),
        Ok(Heard::Said(said, _)) if said == b"after"
    ));
    let again = ada.say(ROOM, b"again").unwrap();
    assert!(matches!(
        bo.hear(ROOM, &again),
        Ok(Heard::Said(said, _)) if said == b"again"
    ));
}
