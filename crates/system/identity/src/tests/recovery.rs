// Recovery keys: a key publishes itself as one, the devices of the account's group leave it their
// archive key of each epoch, and whoever leaves the account counts as one that opened them.

use super::groups::{CHAT, Pair, account_key, departed, group, last_left, leaves_at, two_devices};
use super::*;
use crate::{RecoveryKey, RecoverySeal};

const PAPER: &[u8] = b"alice-paper-key";
const TABLET: &[u8] = b"alice-tablet-key";

fn publish(sealing_key: &[u8]) -> Op {
    Op::PublishRecoveryKey {
        scheme: "scheme".into(),
        sealing_key: sealing_key.to_vec(),
    }
}

fn seal(epoch: u64, sealed: &[u8]) -> Op {
    Op::SealToRecoveryKey {
        key: PAPER.to_vec(),
        program: CHAT.into(),
        generation: 0,
        epoch,
        sealed: sealed.to_vec(),
    }
}

fn listed(store: &MockHost, asked: Query) -> Vec<RecoveryKey> {
    match query(store, asked) {
        Reply::RecoveryKeys(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn published(store: &MockHost, account: u64) -> Vec<RecoveryKey> {
    let page = PageRequest::first(5);
    listed(store, Query::RecoveryKeys { account, page })
}

fn waiting(store: &MockHost, account: u64) -> usize {
    let asked = Query::RecoveryKeysToSeal {
        program: CHAT.into(),
        account,
        page: PageRequest::first(5),
    };
    listed(store, asked).len()
}

fn seals(store: &MockHost) -> Vec<RecoverySeal> {
    let asked = Query::RecoverySeals {
        key: PAPER.to_vec(),
        page: PageRequest::first(5),
    };
    match query(store, asked) {
        Reply::RecoverySeals(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn with_words() -> Pair {
    let pair = two_devices();
    let joins = consented_by(ALICE, pair.alice, PAPER, 0);
    run(
        &pair.store,
        &signed_at(&pair.store, PAPER, 150).unwrap(),
        joins,
    )
    .unwrap();
    run(&pair.store, &signed(&pair.store, PAPER), publish(b"public")).unwrap();
    pair
}

#[test]
fn a_recovery_key_is_left_the_archive_key_of_each_epoch_by_a_device_of_the_group() {
    let Pair {
        store,
        alice,
        mut laptop,
        ..
    } = with_words();
    let as_laptop = signed(&store, ALICE);
    let row = published(&store, alice).pop().unwrap();
    assert_eq!(
        (row.key, row.sealing_key),
        (PAPER.to_vec(), b"public".to_vec())
    );
    assert_eq!(waiting(&store, alice), 1);
    assert_eq!(waiting(&store, alice + 1), 0);

    run(&store, &as_laptop, seal(1, b"first")).unwrap();
    assert_eq!(waiting(&store, alice), 0);
    let stale = refused(&store, &as_laptop, seal(0, b"stale"));
    assert_eq!(stale.code, code::WRONG_STATE);
    let bare = refused(&store, &as_laptop, seal(1, b""));
    assert_eq!(bare.code, code::INVALID_INPUT);
    let outside = refused(&store, &signed(&store, PAPER), seal(1, b"mine"));
    assert_eq!(outside.code, code::UNAUTHORIZED, "it holds no leaf");
    let bob = create(&store, BOB, "Bob");
    assert_eq!(published(&store, bob), []);

    let next = Op::CommitDeviceGroup {
        program: CHAT.into(),
        commit: laptop.update(),
        welcome: None,
        chain: b"second link".to_vec(),
    };
    run(&store, &as_laptop, next).unwrap();
    assert_eq!(waiting(&store, alice), 1, "a new epoch waits to be sealed");
    run(&store, &signed(&store, SECOND), seal(2, b"second")).unwrap();
    let kept = RecoverySeal {
        program: CHAT.into(),
        generation: 0,
        epoch: 2,
        sealed: b"second".to_vec(),
    };
    assert_eq!(seals(&store), [kept], "the newest of a generation stands");
}

#[test]
fn a_sealing_key_published_again_changes_nothing_and_another_drops_what_was_sealed() {
    let Pair { store, alice, .. } = with_words();
    let as_laptop = signed(&store, ALICE);
    run(&store, &as_laptop, account_key(1, 7)).unwrap();
    run(&store, &as_laptop, seal(1, b"first")).unwrap();
    let as_paper = signed(&store, PAPER);
    run(&store, &as_paper, publish(b"public")).unwrap();
    assert_eq!(seals(&store).len(), 1);
    assert!(!group(&store, alice).unwrap().behind);
    run(&store, &as_paper, publish(b"another")).unwrap();
    assert_eq!(seals(&store), []);
    assert_eq!(waiting(&store, alice), 1);
    let kept = group(&store, alice).unwrap();
    assert!(
        kept.behind && kept.account_key.unwrap().retired,
        "what was sealed to the one before was opened, though no row says so any more"
    );
    let empty = refused(&store, &as_paper, publish(b""));
    assert_eq!(empty.code, code::INVALID_INPUT);
}

#[test]
fn a_recovery_key_that_leaves_takes_its_seals_and_is_sealed_to_no_more() {
    let Pair {
        store,
        alice,
        mut laptop,
        ..
    } = with_words();
    let as_laptop = signed(&store, ALICE);
    run(&store, &as_laptop, account_key(1, 7)).unwrap();
    run(&store, &as_laptop, seal(1, b"first")).unwrap();
    let removal = Op::RemoveKey {
        account: alice,
        key: PAPER.to_vec(),
    };
    run(&store, &as_laptop, removal).unwrap();
    assert_eq!((published(&store, alice), seals(&store)), (vec![], vec![]));
    assert_eq!(departed(&store, alice), 1);
    let kept = group(&store, alice).unwrap();
    assert!(
        kept.behind,
        "whoever holds the words knows this epoch's key"
    );
    assert!(
        kept.account_key.unwrap().retired,
        "and opened the account's"
    );

    let next = Op::CommitDeviceGroup {
        program: CHAT.into(),
        commit: laptop.update(),
        welcome: None,
        chain: b"second link".to_vec(),
    };
    run(&store, &as_laptop, next).unwrap();
    let gone = refused(&store, &as_laptop, seal(2, b"second"));
    assert_eq!(gone.code, code::NOT_FOUND);
    assert_eq!(seals(&store), []);
}

#[test]
fn a_device_the_words_let_in_counts_as_one_that_opened_what_was_sealed_to_them() {
    let Pair { store, alice, .. } = with_words();
    let as_laptop = signed(&store, ALICE);
    run(&store, &as_laptop, account_key(1, 7)).unwrap();
    run(&store, &as_laptop, seal(1, b"first")).unwrap();
    let joins = consented_by(PAPER, alice, TABLET, 0);
    run(&store, &signed_at(&store, TABLET, 150).unwrap(), joins).unwrap();
    let removal = Op::RemoveKey {
        account: alice,
        key: TABLET.to_vec(),
    };
    run(&store, &as_laptop, removal).unwrap();
    let kept = group(&store, alice).unwrap();
    assert!(
        kept.behind && kept.account_key.unwrap().retired,
        "it holds no leaf, and the words handed it this epoch's key"
    );
    assert_eq!(seals(&store).len(), 1, "the words stand");
}

#[test]
fn words_that_leave_and_a_device_they_let_in_are_noted_and_a_device_that_opened_nothing_is_not() {
    let Pair { store, alice, .. } = with_words();
    let as_laptop = signed(&store, ALICE);
    run(&store, &as_laptop, account_key(1, 7)).unwrap();
    run(&store, &as_laptop, seal(1, b"first")).unwrap();

    let joins = consented_by(ALICE, alice, SPARE, 0);
    run(&store, &signed_at(&store, SPARE, 150).unwrap(), joins).unwrap();
    leaves_at(&store, ALICE, 9, alice, SPARE);
    assert!(group(&store, alice).unwrap().account_key.unwrap().retired);
    assert_eq!(last_left(&store, alice), [None; 3]);

    let joins = consented_by(PAPER, alice, TABLET, 0);
    run(&store, &signed_at(&store, TABLET, 150).unwrap(), joins).unwrap();
    leaves_at(&store, ALICE, 11, alice, TABLET);
    assert_eq!(last_left(&store, alice), [Some(11), None, None]);

    leaves_at(&store, ALICE, 13, alice, PAPER);
    assert_eq!(last_left(&store, alice), [Some(13), None, None]);
}

#[test]
fn a_recovery_key_nothing_was_sealed_to_leaves_the_group_as_it_is() {
    let Pair { store, alice, .. } = with_words();
    let as_laptop = signed(&store, ALICE);
    run(&store, &as_laptop, account_key(1, 7)).unwrap();
    let removal = Op::RemoveKey {
        account: alice,
        key: PAPER.to_vec(),
    };
    run(&store, &as_laptop, removal).unwrap();
    let kept = group(&store, alice).unwrap();
    assert!(!kept.behind);
    assert!(!kept.account_key.unwrap().retired);
}
