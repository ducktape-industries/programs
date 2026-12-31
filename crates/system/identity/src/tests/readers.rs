// Reader keys: a key that reads as its account and signs nothing for it, added and removed by the
// account or its manager, dropped with the account's revocation, and never against the key's own word.

use super::*;
use crate::ReaderKey;

const READER: &[u8] = b"alice-reader-key";

pub(super) fn add_reader(account: u64, key: &[u8]) -> Op {
    Op::AddReaderKey {
        account,
        scheme: Scheme::Ed25519,
        key: key.to_vec(),
        label: Some("push server".into()),
    }
}

pub(super) fn reads_as(store: &MockHost, key: &[u8]) -> Result<Option<u64>, ::program::Error> {
    let asked = Query::ReadsAs { key: key.to_vec() };
    match Identity::query(&store.query(env(Origin::Root, None, 100)), asked)? {
        Reply::Number(number) => Ok(number),
        other => panic!("{other:?}"),
    }
}

fn node_reads_as(store: &MockHost, key: &[u8]) -> Option<u64> {
    use abi::carrier::{Answer, Read, identity};
    let asked = Read::Identity(identity::Read::ReadsAs(key.to_vec()));
    let ctx = store.query(env(Origin::Root, None, 100));
    match Identity::read(&ctx, asked).unwrap() {
        Answer::Identity(identity::Answer::Account(account)) => account,
        other => panic!("{other:?}"),
    }
}

fn reader_keys(store: &MockHost, account: u64) -> Vec<Vec<u8>> {
    let asked = Query::ReaderKeys {
        account,
        page: PageRequest::every(),
    };
    match query(store, asked) {
        Reply::ReaderKeys(page) => page.items.into_iter().map(|reader| reader.key).collect(),
        other => panic!("{other:?}"),
    }
}

fn of_key(store: &MockHost, key: &[u8]) -> Result<Reply, ::program::Error> {
    let asked = Query::OfKey { key: key.to_vec() };
    Identity::query(&store.query(env(Origin::Root, None, 100)), asked)
}

#[test]
fn a_reader_key_reads_as_its_account_and_signs_as_a_key_on_no_account() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    run(&store, &signed(&store, ALICE), add_reader(alice, READER)).unwrap();

    assert_eq!(reads_as(&store, READER).unwrap(), Some(alice));
    assert_eq!(reads_as(&store, ALICE).unwrap(), Some(alice));
    assert_eq!(reads_as(&store, BOB).unwrap(), None);
    assert_eq!(node_reads_as(&store, READER), Some(alice));
    assert_eq!(node_reads_as(&store, BOB), None);
    assert_eq!(of_key(&store, READER).unwrap(), Reply::Number(None));
    assert_eq!(signed(&store, READER).sender, None);
    assert_eq!(reader_keys(&store, alice), vec![READER.to_vec()]);
    assert!(
        keys_of(&get(&store, alice)).iter().all(|key| key != READER),
        "a reader key is no key the account signs with"
    );
    let kept = match query(
        &store,
        Query::ReaderKeys {
            account: alice,
            page: PageRequest::every(),
        },
    ) {
        Reply::ReaderKeys(page) => page.items,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        kept,
        vec![ReaderKey {
            account: alice,
            scheme: Scheme::Ed25519,
            key: READER.to_vec(),
            label: Some("push server".into()),
            added_at: 100,
            added_by: ALICE.to_vec(),
        }]
    );
}

#[test]
fn only_the_account_or_its_manager_adds_one_and_no_key_is_two_accounts() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let by_another = refused(&store, &signed(&store, BOB), add_reader(alice, READER));
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    let empty = refused(&store, &signed(&store, ALICE), add_reader(alice, b""));
    assert_eq!(
        empty.code,
        code::INVALID_INPUT,
        "an unsigned query would read as the account"
    );
    let a_signing_key = refused(&store, &signed(&store, ALICE), add_reader(alice, BOB));
    assert_eq!(a_signing_key.code, code::ALREADY_EXISTS);

    run(&store, &signed(&store, ALICE), add_reader(alice, READER)).unwrap();
    let again = refused(&store, &signed(&store, BOB), add_reader(bob, READER));
    assert_eq!(again.code, code::ALREADY_EXISTS);

    let agent = create_agent(&store, ALICE, "Scout");
    run(&store, &signed(&store, ALICE), add_reader(agent, BOT)).unwrap();
    assert_eq!(reads_as(&store, BOT).unwrap(), Some(agent));
    add_agent_key(&store, ALICE, agent, BOT).unwrap();
    assert!(
        reader_keys(&store, agent).is_empty(),
        "a key the account signs with is still its reader key"
    );
    let by_a_stranger = refused(&store, &signed(&store, BOB), add_reader(agent, SPARE));
    assert_eq!(by_a_stranger.code, code::UNAUTHORIZED);

    let system = account_of(&store, "chat");
    let of_a_system_account = refused(
        &store,
        &from_program(&store, "chat"),
        add_reader(system, SPARE),
    );
    assert_eq!(of_a_system_account.code, code::WRONG_STATE);
}

#[test]
fn what_an_account_says_of_a_key_takes_nothing_from_it() {
    let store = memory();
    create(&store, BOB, "Bob");
    let agent = create_agent(&store, BOB, "Scout");
    run(&store, &signed(&store, BOB), add_reader(agent, SPARE)).unwrap();
    run(&store, &signed(&store, BOB), Op::Suspend { account: agent }).unwrap();
    assert_eq!(
        reads_as(&store, SPARE).unwrap(),
        None,
        "the key's own questions were refused with the account that named it"
    );

    let carol = create(&store, SPARE, "Carol");
    assert_eq!(reads_as(&store, SPARE).unwrap(), Some(carol));
    assert!(reader_keys(&store, agent).is_empty());
}

#[test]
fn remove_key_takes_a_reader_key_away_and_revoking_drops_them_all() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    run(&store, &signed(&store, ALICE), add_reader(alice, READER)).unwrap();
    run(&store, &signed(&store, BOB), add_reader(bob, SPARE)).unwrap();

    let remove = |account: u64, key: &[u8]| Op::RemoveKey {
        account,
        key: key.to_vec(),
    };
    let not_bobs = refused(&store, &signed(&store, BOB), remove(bob, READER));
    assert_eq!(not_bobs.code, code::NOT_FOUND);
    let by_bob = refused(&store, &signed(&store, BOB), remove(alice, READER));
    assert_eq!(by_bob.code, code::UNAUTHORIZED);
    run(&store, &signed(&store, ALICE), remove(alice, READER)).unwrap();
    assert_eq!(reads_as(&store, READER).unwrap(), None);
    assert_eq!(of_key(&store, READER).unwrap(), Reply::Number(None));
    assert!(reader_keys(&store, alice).is_empty());
    assert_eq!(keys_of(&get(&store, alice)), vec![ALICE.to_vec()]);

    let validators = MockHost::role(abi::role::VALIDATORS);
    account_of(&store, &validators);
    let vote = from_program(&store, &validators);
    run(&store, &vote, Op::Revoke { account: bob }).unwrap();
    assert_eq!(reads_as(&store, SPARE).unwrap(), None);
    assert!(reader_keys(&store, bob).is_empty());
}

#[test]
fn a_reader_key_goes_with_the_manager_who_ran_the_account() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let agent = create_agent(&store, ALICE, "Scout");
    run(&store, &signed(&store, ALICE), add_reader(agent, READER)).unwrap();
    let hand = Op::SetManager {
        account: agent,
        manager: bob,
    };
    run(&store, &signed(&store, ALICE), hand).unwrap();
    assert_eq!(reads_as(&store, READER).unwrap(), None);
    assert!(reader_keys(&store, agent).is_empty());
}

#[test]
fn a_suspended_agents_reader_key_reads_as_nobody_until_it_resumes() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    run(&store, &signed(&store, ALICE), add_reader(agent, BOT)).unwrap();
    run(
        &store,
        &signed(&store, ALICE),
        Op::Suspend { account: agent },
    )
    .unwrap();
    assert_eq!(reads_as(&store, BOT).unwrap(), None);
    run(
        &store,
        &signed(&store, ALICE),
        Op::Resume { account: agent },
    )
    .unwrap();
    assert_eq!(reads_as(&store, BOT).unwrap(), Some(agent));
}

#[test]
fn a_reader_key_goes_when_the_key_that_added_it_leaves_its_account() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    run(
        &store,
        &signed(&store, SPARE),
        consented_by(ALICE, alice, SPARE, 0),
    )
    .unwrap();
    run(&store, &signed(&store, ALICE), add_reader(alice, READER)).unwrap();
    run(&store, &signed(&store, SPARE), add_reader(alice, BOT)).unwrap();
    let remove_alice = Op::RemoveKey {
        account: alice,
        key: ALICE.to_vec(),
    };
    run(&store, &signed(&store, ALICE), remove_alice).unwrap();
    assert_eq!(reads_as(&store, READER).unwrap(), None);
    assert_eq!(reader_keys(&store, alice), vec![BOT.to_vec()]);
    assert_eq!(reads_as(&store, BOT).unwrap(), Some(alice));
}
