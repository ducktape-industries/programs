//! A listed node's key: the account halo manages for it, made the first time, and stopped or let
//! act again at halo's word.

use super::*;

const HALO: &str = "halo";
const NODE: [u8; 32] = [0x35; 32];
const OTHER_NODE: [u8; 32] = [0x36; 32];
const REMOVED: [u8; 32] = [0x37; 32];
const READER: [u8; 32] = [0x38; 32];
const FRESH: [u8; 32] = [0x39; 32];
const NOT_ED25519: [u8; 33] = [0x3a; 33];

fn as_halo(store: &MockHost) -> Env {
    let number = account_of(store, HALO);
    env(
        Origin::Program(HALO.into()),
        Some(Principal::Account(number)),
        100,
    )
}

fn told(store: &MockHost, halo: &Env, key: &[u8], active: bool) -> Option<u64> {
    let op = Op::NodeAccount {
        key: key.to_vec(),
        active,
    };
    Identity::execute(&store.exec(halo.clone()), op).unwrap();
    abi::decode(&store.take_output()).unwrap()
}

fn refused_an_account(store: &MockHost, halo: &Env, key: &[u8]) -> ::program::Error {
    let op = Op::NodeAccount {
        key: key.to_vec(),
        active: true,
    };
    refused(store, halo, op)
}

#[test]
fn halo_gives_a_node_key_that_never_held_an_account_one_it_manages() {
    let store = memory();
    let halo = as_halo(&store);
    let manager = account_of(&store, HALO);
    let machine = told(&store, &halo, &NODE, true).expect("the node's key gets an account");
    let account = get(&store, machine);
    assert_eq!(account.card.name, "machine-35353535");
    let held = crate::Key {
        scheme: Scheme::Ed25519,
        key: NODE.to_vec(),
        label: Some("halo node".into()),
        added_at: 100,
    };
    let managed = Control::Program {
        manager,
        category: Category::Agent,
        life: Life::Active { keys: vec![held] },
        script: None,
    };
    assert_eq!(account.control, managed);
    assert_eq!(
        signed(&store, &NODE).sender,
        Some(Principal::Account(machine))
    );
    assert_eq!(told(&store, &halo, &NODE, true), Some(machine));
    assert_eq!(create(&store, ALICE, "Alice"), machine + 1);
}

#[test]
fn halo_stops_the_node_account_and_lets_it_act_again_whatever_state_it_finds() {
    let store = memory();
    let halo = as_halo(&store);
    let machine = told(&store, &halo, &NODE, true).unwrap();
    assert_eq!(told(&store, &halo, &NODE, false), Some(machine));
    let stopped = signed_at(&store, &NODE, 100).unwrap_err();
    assert_eq!(stopped.code, code::UNAUTHORIZED);
    assert_eq!(told(&store, &halo, &NODE, false), Some(machine));
    assert_eq!(told(&store, &halo, &NODE, true), Some(machine));
    assert_eq!(
        signed(&store, &NODE).sender,
        Some(Principal::Account(machine))
    );
    let itself = signed(&store, &NODE);
    run(&store, &itself, Op::Suspend { account: machine }).unwrap();
    assert_eq!(told(&store, &halo, &NODE, false), Some(machine));
    assert_eq!(told(&store, &halo, &NODE, true), Some(machine));
    assert_eq!(
        signed(&store, &NODE).sender,
        Some(Principal::Account(machine))
    );
}

#[test]
fn a_node_key_whose_account_halo_stopped_says_until_which_height_it_acted() {
    use super::revoke::acting;
    let store = memory();
    let halo = as_halo(&store);
    let halo_at = |height| Env {
        height,
        ..halo.clone()
    };
    let machine = told(&store, &halo_at(3), &NODE, true).unwrap();
    assert_eq!(acting(&store, machine, &NODE), Acting::Now);
    told(&store, &halo_at(7), &NODE, false).unwrap();
    assert_eq!(acting(&store, machine, &NODE), Acting::Until(7));
    told(&store, &halo_at(8), &NODE, false).unwrap();
    assert_eq!(
        acting(&store, machine, &NODE),
        Acting::Until(7),
        "stopped once, however often halo says so"
    );
    told(&store, &halo_at(9), &NODE, true).unwrap();
    assert_eq!(acting(&store, machine, &NODE), Acting::Now);
}

#[test]
fn a_key_that_holds_an_account_keeps_it_and_one_that_held_one_or_only_reads_is_refused() {
    let store = memory();
    let halo = as_halo(&store);
    let person = create(&store, &NODE, "Nadia");
    assert_eq!(told(&store, &halo, &NODE, true), None);
    assert_eq!(told(&store, &halo, &NODE, false), None);
    assert_eq!(
        signed(&store, &NODE).sender,
        Some(Principal::Account(person))
    );
    let alice = create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, agent, &OTHER_NODE).unwrap();
    assert_eq!(told(&store, &halo, &OTHER_NODE, false), None);
    assert_eq!(
        signed(&store, &OTHER_NODE).sender,
        Some(Principal::Account(agent))
    );
    add_agent_key(&store, ALICE, agent, &REMOVED).unwrap();
    let removal = Op::RemoveKey {
        account: agent,
        key: REMOVED.to_vec(),
    };
    run(&store, &signed(&store, ALICE), removal).unwrap();
    let held_before = refused_an_account(&store, &halo, &REMOVED);
    assert_eq!(held_before.code, code::WRONG_STATE);
    assert_eq!(told(&store, &halo, &REMOVED, false), None);
    assert_eq!(signed(&store, &REMOVED).sender, None);
    let reader = Op::AddReaderKey {
        account: alice,
        scheme: Scheme::Ed25519,
        key: READER.to_vec(),
        label: None,
    };
    run(&store, &signed(&store, ALICE), reader).unwrap();
    assert!(
        told(&store, &halo, &READER, true).is_some(),
        "a stranger's word kept a node from its account"
    );
    let no_node_key = refused_an_account(&store, &halo, &NOT_ED25519);
    assert_eq!(no_node_key.code, code::INVALID_INPUT);
    assert_eq!(told(&store, &halo, &FRESH, false), None);
    assert_eq!(signed(&store, &FRESH).sender, None);
}

#[test]
fn a_node_account_revoked_never_comes_back() {
    let store = memory();
    let halo = as_halo(&store);
    let machine = told(&store, &halo, &NODE, true).unwrap();
    run(&store, &halo, Op::Revoke { account: machine }).unwrap();
    let revoked = refused_an_account(&store, &halo, &NODE);
    assert_eq!(revoked.code, code::WRONG_STATE);
    assert_eq!(signed(&store, &NODE).sender, None);
}

#[test]
fn only_the_halo_role_acting_as_itself_gives_a_node_key_its_account() {
    let store = memory();
    let halo = account_of(&store, HALO);
    let chat = account_of(&store, "chat");
    let alice = create(&store, ALICE, "Alice");
    let strangers = [
        signed(&store, ALICE),
        env(Origin::Program(HALO.into()), None, 100),
        env(
            Origin::Program(HALO.into()),
            Some(Principal::Account(alice)),
            100,
        ),
        env(
            Origin::Program("chat".into()),
            Some(Principal::Account(chat)),
            100,
        ),
        env(
            Origin::Program("chat".into()),
            Some(Principal::Account(halo)),
            100,
        ),
    ];
    for stranger in strangers {
        let op = Op::NodeAccount {
            key: NODE.to_vec(),
            active: true,
        };
        assert_eq!(refused(&store, &stranger, op).code, code::UNAUTHORIZED);
    }
    assert_eq!(signed(&store, &NODE).sender, None);
}
