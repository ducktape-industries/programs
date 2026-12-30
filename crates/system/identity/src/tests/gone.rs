//! How many keys an account had and has no more: each that leaves it counts in the op that takes it, a
//! sealing key its recovery words replace counts too, and a device that only publishes another entry
//! counts for nothing. Each is announced at the account.
use subscriptions_trait::Announced;

use super::announced::{announced, heard};
use super::groups::{Pair, departed, two_devices};
use super::*;
use crate::{KEY_GONE_KIND, KeyGone};

const PAPER: &[u8] = b"alice-paper-key";

fn gone(store: &MockHost, accounts: &[u64]) -> Vec<u64> {
    let asked = Query::KeysGone {
        accounts: accounts.to_vec(),
    };
    match query(store, asked) {
        Reply::KeysGone(counts) => counts,
        other => panic!("{other:?}"),
    }
}

fn told(heard: &[Announced]) -> Vec<(Vec<String>, u64)> {
    let gone = heard.iter().filter(|told| told.kind == KEY_GONE_KIND);
    gone.map(|told| {
        let event: KeyGone = abi::decode(&told.event).unwrap();
        (told.addresses.clone(), event.account)
    })
    .collect()
}

fn removal(account: u64, key: &[u8]) -> Op {
    Op::RemoveKey {
        account,
        key: key.to_vec(),
    }
}

fn joins(store: &MockHost, account: u64, key: &[u8], generation: u64) {
    let joining = consented_by(ALICE, account, key, generation);
    run(store, &signed_at(store, key, 150).unwrap(), joining).unwrap();
}

#[test]
fn a_key_that_leaves_counts_in_the_op_that_takes_it_and_again_after_it_came_back() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    joins(&store, alice, SPARE, 0);
    assert_eq!(gone(&store, &[alice, bob, 4_000]), [0, 0, 0]);

    let at = vec![format!("identity/{alice}")];
    let first = heard(&store, signed(&store, ALICE), removal(alice, SPARE));
    assert_eq!(told(&first), [(at.clone(), alice)]);
    assert_eq!(gone(&store, &[bob, alice]), [0, 1]);

    let generation = match query(&store, Query::Generation { key: SPARE.into() }) {
        Reply::Generation(generation) => generation,
        other => panic!("{other:?}"),
    };
    joins(&store, alice, SPARE, generation);
    assert_eq!(gone(&store, &[alice]), [1], "a key that joins is none gone");
    let again = heard(&store, signed(&store, ALICE), removal(alice, SPARE));
    assert_eq!(told(&again), [(at, alice)]);
    assert_eq!(gone(&store, &[alice]), [2]);
}

#[test]
fn each_key_of_an_account_revoked_counts() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    for key in [BOT, SPARE] {
        add_agent_key(&store, ALICE, agent, key).unwrap();
    }
    let revoke = Op::Revoke { account: agent };
    let heard = heard(&store, signed(&store, ALICE), revoke);
    assert_eq!(told(&heard).len(), 2);
    assert_eq!(gone(&store, &[agent]), [2]);
}

#[test]
fn an_app_installed_anew_departs_and_is_no_key_gone() {
    let Pair { store, alice, .. } = two_devices();
    let departures = departed(&store, alice);
    let retired = Op::RetireDeviceEntry {
        program: super::groups::CHAT.into(),
    };
    let heard = heard(&store, signed(&store, SECOND), retired);
    assert_eq!(departed(&store, alice), departures + 1);
    assert_eq!((gone(&store, &[alice]), told(&heard)), (vec![0], vec![]));
}

#[test]
fn a_sealing_key_that_recovery_words_replace_counts_and_the_same_one_again_does_not() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    joins(&store, alice, PAPER, 0);
    let publish = |sealing_key: &[u8]| {
        let publish = Op::PublishRecoveryKey {
            scheme: "scheme".into(),
            sealing_key: sealing_key.to_vec(),
        };
        Identity::execute(
            &store.exec(super::announced::with_a_listener(signed(&store, PAPER))),
            publish,
        )
        .unwrap();
        (told(&announced(&store)).len(), gone(&store, &[alice]))
    };
    assert_eq!(publish(b"first"), (0, vec![0]));
    assert_eq!(publish(b"first"), (0, vec![0]));
    assert_eq!(publish(b"second"), (1, vec![1]));

    heard(&store, signed(&store, ALICE), removal(alice, PAPER));
    assert_eq!(gone(&store, &[alice]), [2]);
}

#[test]
fn departures_from_before_the_count_are_in_it_once_and_an_app_installed_anew_still_is_not() {
    let Pair { store, alice, .. } = two_devices();
    let installs_anew = || {
        let retired = Op::RetireDeviceEntry {
            program: super::groups::CHAT.into(),
        };
        run(&store, &signed(&store, SECOND), retired).unwrap();
    };
    installs_anew();
    let before = departed(&store, alice);
    assert_eq!((before > 0, gone(&store, &[alice])), (true, vec![0]));

    let upgrade = || super::brought::upgrading(&store);
    let next = crate::devices::count_the_departed(&upgrade(), None, 500).unwrap();
    assert_eq!((next, gone(&store, &[alice])), (None, vec![before]));
    crate::devices::count_the_departed(&upgrade(), None, 500).unwrap();
    assert_eq!(gone(&store, &[alice]), [before]);

    run(&store, &signed(&store, ALICE), removal(alice, SECOND)).unwrap();
    assert_eq!(gone(&store, &[alice]), [before + 1]);
}
