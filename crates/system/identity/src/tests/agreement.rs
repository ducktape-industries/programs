use super::*;

const THIRD: &[u8] = b"alice-third-key";
const FOURTH: &[u8] = b"alice-fourth-key";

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
    use crate::view::{Removal, removal};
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
        removal(std::slice::from_ref(&old), &[], ALICE, &old),
        Removal::Kept
    );
    assert_eq!(removal(&three, &[], ALICE, &third), Removal::Now);
    assert_eq!(removal(&three, &[], THIRD, &third), Removal::Now);
    assert_eq!(
        removal(&[old.clone(), third.clone()], &[], THIRD, &old),
        Removal::Now
    );
    assert_eq!(
        removal(&three, &[], THIRD, &old),
        Removal::Agrees {
            agreed: 1,
            needed: 2
        }
    );
    assert_eq!(
        removal(&three, &[agreed(SECOND)], THIRD, &old),
        Removal::Now
    );
    assert_eq!(
        removal(&three, &[agreed(THIRD)], THIRD, &old),
        Removal::Agreed {
            agreed: 1,
            needed: 2
        }
    );
    assert_eq!(removal(&three, &[], BOB, &old), Removal::Kept);
    assert_eq!(
        removal(&[old.clone(), third.clone()], &[agreed(THIRD)], THIRD, &old),
        Removal::Now
    );
}
