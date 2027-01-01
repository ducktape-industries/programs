use super::*;

const THIRD: &[u8] = b"alice-third-key";
const FOURTH: &[u8] = b"alice-fourth-key";
const PAPER: &[u8] = b"alice-paper-key";
const PASSKEY: &[u8] = b"alice-passkey";

fn remove(key: &[u8]) -> Op {
    Op::RemoveKey {
        account: 1,
        key: key.to_vec(),
    }
}

fn at(store: &MockHost, key: &[u8], time: u64) -> Env {
    signed_at(store, key, time).unwrap()
}

fn alice_with_newer_keys(store: &MockHost, newer: &[&[u8]]) {
    create(store, ALICE, "Alice");
    for (added, key) in (150..).zip(newer) {
        run(
            store,
            &at(store, key, added),
            consented_by(ALICE, 1, key, 0),
        )
        .unwrap();
    }
}

fn agreements(store: &MockHost) -> Vec<crate::RemovalAgreement> {
    let Reply::RemovalAgreements(agreements) =
        query(store, Query::RemovalAgreements { account: 1 })
    else {
        panic!("removal agreements reply")
    };
    agreements
}

fn agreements_read_by(store: &MockHost, key: &[u8]) -> Vec<crate::RemovalAgreement> {
    let asked = Query::RemovalAgreements { account: 1 };
    match Identity::query(&store.query(signed(store, key)), asked).unwrap() {
        Reply::RemovalAgreements(agreements) => agreements,
        other => panic!("{other:?}"),
    }
}

pub(super) fn a_press_does(store: &MockHost, signer: &[u8], removed: &[u8]) -> crate::Removal {
    let account = get(store, 1);
    let keys = account.keys();
    let removed = keys.iter().find(|held| held.key == removed).unwrap();
    let guards = super::guards::of(store, 1);
    let agreements = agreements_read_by(store, signer);
    crate::removal(keys, &guards, &agreements, signer, removed)
}

fn lets_in(store: &MockHost, consenting: &[u8], key: &[u8], generation: u64, time: u64) {
    let joins = consented_by(consenting, 1, key, generation);
    run(store, &at(store, key, time), joins).unwrap();
}

pub(super) fn puts_its_words_on(store: &MockHost, generation: u64, time: u64) {
    lets_in(store, ALICE, PAPER, generation, time);
    publishes_its_words(store, PAPER, time);
}

pub(super) fn publishes_its_words(store: &MockHost, words: &[u8], time: u64) {
    let publish = Op::PublishRecoveryKey {
        scheme: "scheme".into(),
        sealing_key: b"public".to_vec(),
    };
    run(store, &at(store, words, time), publish).unwrap();
}

fn puts_a_passkey_on(store: &MockHost, time: u64) {
    puts_a_p256_key_on(store, "Passkey", time);
}

fn puts_a_p256_key_on(store: &MockHost, label: &str, time: u64) {
    let scheme = Scheme::Secp256r1;
    let admission = Admission {
        network: b"net".to_vec(),
        scheme,
        key: PASSKEY.to_vec(),
        generation: 0,
        account: 1,
        expires_at: 200,
    };
    let joins = Op::AddKey {
        scheme,
        label: Some(label.into()),
        consent: Consent {
            key: ALICE.to_vec(),
            account: 1,
            expires_at: 200,
            proof: proof(CONSENT_NAMESPACE, &admission.preimage()),
        },
    };
    run(store, &at(store, PASSKEY, time), joins).unwrap();
}

fn alice_with_words() -> MockHost {
    let store = memory();
    create(&store, ALICE, "Alice");
    puts_its_words_on(&store, 0, 150);
    store
}

#[test]
fn a_device_the_recovery_words_let_in_takes_the_lost_one_off_with_one_press() {
    use crate::Removal;
    let store = alice_with_words();
    lets_in(&store, PAPER, SECOND, 0, 160);
    assert_eq!(a_press_does(&store, SECOND, ALICE), Removal::Now);
    assert!(agreements(&store).is_empty(), "nobody pressed yet");
    run(&store, &at(&store, SECOND, 170), remove(ALICE)).unwrap();
    assert_eq!(keys_of(&get(&store, 1)), [PAPER.to_vec(), SECOND.to_vec()]);
    assert!(agreements(&store).is_empty(), "both went with the key");
}

#[test]
fn words_published_only_after_they_let_a_device_in_agree_with_it_from_then_on() {
    use crate::Removal;
    let store = memory();
    create(&store, ALICE, "Alice");
    let (words_of_the_first_key, lost, new) = (ALICE, SECOND, THIRD);
    lets_in(&store, words_of_the_first_key, lost, 0, 150);
    lets_in(&store, words_of_the_first_key, new, 0, 160);
    let ctx = store.query(signed(&store, new));
    let admission = (1, new.to_vec());
    assert!(
        !crate::let_in::LET_IN.has(&ctx, &admission),
        "no agreement for older readers"
    );
    assert_eq!(
        a_press_does(&store, new, lost),
        Removal::Agrees {
            agreed: 1,
            needed: 2
        },
        "a key nobody published as words is a device's"
    );
    publishes_its_words(&store, words_of_the_first_key, 162);
    assert_eq!(a_press_does(&store, new, lost), Removal::Now);
    run(&store, &at(&store, new, 170), remove(lost)).unwrap();
    assert_eq!(keys_of(&get(&store, 1)), [ALICE.to_vec(), THIRD.to_vec()]);
    let ctx = store.query(signed(&store, new));
    assert!(!crate::let_in::CONSENTED_BY.has(&ctx, &(1, lost.to_vec())));
    assert!(agreements(&store).is_empty(), "both went with the key");
}

#[test]
fn a_consent_left_behind_by_an_older_writer_agrees_for_neither_keys_next_stay() {
    use crate::Removal;
    use crate::let_in::CONSENTED_BY;
    for gone in [PAPER, SECOND] {
        let store = memory();
        alice_with_newer_keys(&store, &[PAPER, THIRD]);
        lets_in(&store, PAPER, SECOND, 0, 160);
        let at = (1, SECOND.to_vec());
        let ctx = store.exec(signed(&store, ALICE));
        let consent = CONSENTED_BY.get(&ctx, &at).unwrap().unwrap();
        run(&store, &signed(&store, gone), remove(gone)).unwrap();
        assert!(!CONSENTED_BY.has(&ctx, &at));
        lets_in(&store, THIRD, gone, 1, 170);
        CONSENTED_BY.put(&ctx, &at, &consent);
        publishes_its_words(&store, PAPER, 171);
        assert_eq!(
            a_press_does(&store, SECOND, ALICE),
            Removal::Agrees {
                agreed: 1,
                needed: 2
            }
        );
    }
}

#[test]
fn a_device_a_passkey_let_in_takes_the_lost_one_off_with_one_press() {
    use crate::Removal;
    let store = memory();
    create(&store, ALICE, "Alice");
    puts_a_passkey_on(&store, 150);
    lets_in(&store, PASSKEY, SECOND, 0, 160);
    assert_eq!(a_press_does(&store, SECOND, ALICE), Removal::Now);
    run(&store, &at(&store, SECOND, 170), remove(ALICE)).unwrap();
    assert_eq!(
        keys_of(&get(&store, 1)),
        [PASSKEY.to_vec(), SECOND.to_vec()]
    );
}

#[test]
fn the_key_of_an_older_phones_chip_agrees_to_nothing_by_itself() {
    use crate::Removal;
    let store = memory();
    create(&store, ALICE, "Alice");
    puts_a_p256_key_on(&store, "Alice's iPhone (Face ID)", 150);
    lets_in(&store, PASSKEY, SECOND, 0, 160);
    let first_of_two = Removal::Agrees {
        agreed: 1,
        needed: 2,
    };
    assert_eq!(a_press_does(&store, SECOND, ALICE), first_of_two);
}

#[test]
fn the_words_agree_with_no_device_that_another_key_let_in() {
    use crate::Removal;
    let store = alice_with_words();
    lets_in(&store, PAPER, SECOND, 0, 160);
    lets_in(&store, SECOND, THIRD, 0, 161);
    let first_of_two = Removal::Agrees {
        agreed: 1,
        needed: 2,
    };
    assert_eq!(a_press_does(&store, THIRD, ALICE), first_of_two);
    run(&store, &at(&store, THIRD, 170), remove(ALICE)).unwrap();
    assert!(get(&store, 1).holds(ALICE));
}

#[test]
fn a_device_takes_off_the_words_that_let_it_in_as_it_does_any_older_key() {
    let store = alice_with_words();
    lets_in(&store, PAPER, SECOND, 0, 160);
    run(&store, &at(&store, SECOND, 170), remove(PAPER)).unwrap();
    assert_eq!(keys_of(&get(&store, 1)), [ALICE.to_vec(), SECOND.to_vec()]);
}

#[test]
fn words_that_left_the_account_agree_no_more_also_once_they_are_back() {
    use crate::Removal;
    let store = alice_with_words();
    lets_in(&store, PAPER, SECOND, 0, 160);
    lets_in(&store, ALICE, THIRD, 0, 161);
    run(&store, &at(&store, ALICE, 162), remove(PAPER)).unwrap();
    let first_of_two = Removal::Agrees {
        agreed: 1,
        needed: 2,
    };
    assert_eq!(a_press_does(&store, SECOND, ALICE), first_of_two);
    puts_its_words_on(&store, 1, 163);
    assert_eq!(a_press_does(&store, SECOND, ALICE), first_of_two);
    run(&store, &at(&store, SECOND, 170), remove(ALICE)).unwrap();
    assert!(get(&store, 1).holds(ALICE));
    assert_eq!(
        a_press_does(&store, SECOND, ALICE),
        Removal::Agreed {
            agreed: 1,
            needed: 2
        }
    );
    run(&store, &at(&store, THIRD, 171), remove(ALICE)).unwrap();
    assert!(!get(&store, 1).holds(ALICE));
}

#[test]
fn a_device_let_in_anew_by_another_key_has_the_words_with_it_no_more() {
    let store = alice_with_words();
    lets_in(&store, PAPER, SECOND, 0, 160);
    run(&store, &at(&store, SECOND, 161), remove(SECOND)).unwrap();
    lets_in(&store, ALICE, SECOND, 1, 162);
    run(&store, &at(&store, SECOND, 170), remove(ALICE)).unwrap();
    assert!(get(&store, 1).holds(ALICE));
}

#[test]
fn with_two_keys_the_newer_one_alone_removes_the_senior_key() {
    let store = memory();
    alice_with_newer_keys(&store, &[SECOND]);
    run(&store, &at(&store, SECOND, 170), remove(ALICE)).unwrap();
    assert_eq!(keys_of(&get(&store, 1)), [SECOND.to_vec()]);
    assert!(agreements(&store).is_empty());
    let last = refused(&store, &at(&store, SECOND, 171), remove(SECOND));
    assert_eq!(last.code, code::WRONG_STATE);
}

#[test]
fn with_three_keys_two_newer_ones_agreeing_remove_a_senior_key() {
    let store = memory();
    alice_with_newer_keys(&store, &[SECOND, THIRD]);
    run(&store, &at(&store, SECOND, 170), remove(ALICE)).unwrap();
    run(&store, &at(&store, SECOND, 171), remove(ALICE)).unwrap();
    assert!(get(&store, 1).holds(ALICE));
    assert_eq!(
        agreements(&store),
        [crate::RemovalAgreement {
            removed: ALICE.to_vec(),
            agreeing: SECOND.to_vec(),
        }]
    );
    run(&store, &at(&store, THIRD, 172), remove(ALICE)).unwrap();
    assert_eq!(keys_of(&get(&store, 1)), [SECOND.to_vec(), THIRD.to_vec()]);
    assert!(agreements(&store).is_empty());
    assert_eq!(
        query(
            &store,
            Query::OfKey {
                key: ALICE.to_vec()
            }
        ),
        Reply::Number(None)
    );
}

#[test]
fn an_agreement_goes_with_the_key_that_gave_it() {
    let store = memory();
    alice_with_newer_keys(&store, &[SECOND, THIRD, FOURTH]);
    run(&store, &at(&store, SECOND, 170), remove(ALICE)).unwrap();
    run(&store, &at(&store, ALICE, 171), remove(SECOND)).unwrap();
    assert!(agreements(&store).is_empty());
    run(&store, &at(&store, THIRD, 172), remove(ALICE)).unwrap();
    assert!(get(&store, 1).holds(ALICE));
    run(&store, &at(&store, FOURTH, 173), remove(ALICE)).unwrap();
    assert_eq!(keys_of(&get(&store, 1)), [FOURTH.to_vec(), THIRD.to_vec()]);
}

#[test]
fn a_view_reads_what_each_keys_remove_does() {
    use crate::{Removal, removal};
    let key = |key: &[u8], added_at: u64| crate::Key {
        scheme: Scheme::Ed25519,
        key: key.to_vec(),
        label: None,
        added_at,
    };
    let (old, second, third) = (key(ALICE, 1), key(SECOND, 2), key(THIRD, 3));
    let agreed = |agreeing: &[u8]| crate::RemovalAgreement {
        removed: ALICE.to_vec(),
        agreeing: agreeing.to_vec(),
    };
    let three = [old.clone(), second.clone(), third.clone()];
    assert_eq!(
        removal(std::slice::from_ref(&old), &[], &[], ALICE, &old),
        Removal::Kept
    );
    assert_eq!(removal(&three, &[], &[], ALICE, &third), Removal::Now);
    assert_eq!(removal(&three, &[], &[], THIRD, &third), Removal::Now);
    assert_eq!(
        removal(&[old.clone(), third.clone()], &[], &[], THIRD, &old),
        Removal::Now
    );
    assert_eq!(
        removal(&three, &[], &[], THIRD, &old),
        Removal::Agrees {
            agreed: 1,
            needed: 2
        }
    );
    assert_eq!(
        removal(&three, &[], &[agreed(SECOND)], THIRD, &old),
        Removal::Now
    );
    assert_eq!(
        removal(&three, &[], &[agreed(THIRD)], THIRD, &old),
        Removal::Agreed {
            agreed: 1,
            needed: 2
        }
    );
    assert_eq!(removal(&three, &[], &[], BOB, &old), Removal::Kept);
    assert_eq!(
        removal(
            &[old.clone(), third.clone()],
            &[],
            &[agreed(THIRD)],
            THIRD,
            &old
        ),
        Removal::Now
    );
}
