use super::*;

const ROOM: &str = "dm-1-2";

fn member(account: u64) -> Member {
    Member::new(b"net", account).unwrap()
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
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.expect("an add carries a Welcome")).unwrap();
    assert_eq!((ada.epoch(ROOM), bo.epoch(ROOM)), (Some(1), Some(1)));
    assert_eq!(bo.leaf(ROOM), Some(1));

    let hello = ada.say(ROOM, b"hello").unwrap();
    let mut bo = Member::load(b"net", 2, &bo.kept()).unwrap();
    let ada_is = chat::credential(b"net", 1);
    assert!(matches!(bo.hear(ROOM, &hello), Ok(Heard::Said(said, by)) if said == b"hello" && by == ada_is));
    assert!(bo.hear(ROOM, &hello).is_err(), "a message key opens once");

    let removed = ada.propose(ROOM, &[], &[1]).unwrap().0;
    ada.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &removed), Ok(Heard::Removed)));
    assert_eq!(bo.epoch(ROOM), None);
}

#[test]
fn a_commit_chat_refused_is_cleared_and_the_one_it_took_is_heard() {
    set_time(1_800_000_000_000);
    let mut ada = member(1);
    let mut bo = member(2);
    let mut cy = member(3);
    ada.found(ROOM).unwrap();
    let (_, welcome) = ada.propose(ROOM, &[bo.key_package(false).unwrap()], &[]).unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.unwrap()).unwrap();

    let last = cy.key_package(true).unwrap();
    assert_eq!(ada.last_resort(&last), Some(true));
    let taken = bo.propose(ROOM, &[cy.key_package(false).unwrap()], &[]).unwrap();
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
    assert_eq!(kept::open(&key, "mls/state", &sealed).as_deref(), Some(&b"groups"[..]));
    assert_eq!(kept::open(&key, "mls/post/x/1", &sealed), None);
    assert_eq!(kept::open(&[8u8; 32], "mls/state", &sealed), None);
}
