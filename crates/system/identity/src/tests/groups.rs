// Device groups: an account's devices found and commit their MLS group here, a key or entry that
// leaves marks it behind and retires the account's MLS key in the same op, and Departed counts it.

use super::nodes::{NODE, told_by_halo};
use super::*;
use crate::{
    AccountLeaf, Crossing, DeviceGroup, DeviceKind, RoleKey, SharedSecret, device_entry_statement,
    device_group_key,
};
use mls_groups::testing::{Handset, Shared, bytes, handset};

pub(super) const CHAT: &str = "chat";

fn group_id(place: &str) -> Vec<u8> {
    abi::encode(&(b"net".to_vec(), place.to_owned()))
}

fn device(store: &MockHost, key: &[u8], account: u64) -> Handset {
    let unused = Shared::default();
    let held = handset(&unused, CHAT, b"net", group_id, account, key.to_vec());
    publish(store, &held, key, account, CHAT);
    held
}

fn publish(store: &MockHost, held: &Handset, key: &[u8], account: u64, program: &str) {
    let mls_signature_key: [u8; 32] = held.signer.public().try_into().unwrap();
    let agreement_key = [1; 32];
    let statement = device_entry_statement(
        program,
        b"net",
        account,
        key,
        &agreement_key,
        &mls_signature_key,
    );
    let entry = Op::PublishDeviceEntry {
        kind: DeviceKind::Person,
        program: program.into(),
        agreement_key,
        mls_signature_key,
        signature: proof(::program::view_sign::VIEW_SIGN.as_bytes(), &statement),
    };
    run(store, &signed(store, key), entry).unwrap();
}

fn add_second(store: &MockHost, alice: u64) {
    run(
        store,
        &signed_at(store, SECOND, 150).unwrap(),
        consented_by(ALICE, alice, SECOND, 0),
    )
    .unwrap();
}

fn found(generation: u64, chain: &[u8]) -> Op {
    Op::FoundDeviceGroup {
        program: CHAT.into(),
        generation,
        chain: chain.to_vec(),
    }
}

pub(super) fn account_key(epoch: u64, seed: u8) -> Op {
    Op::SetAccountMlsKey {
        program: CHAT.into(),
        generation: 0,
        epoch,
        mls_signature_key: [seed; 32],
        sealed: b"sealed".to_vec(),
    }
}

pub(super) fn group(store: &MockHost, account: u64) -> Option<DeviceGroup> {
    let asked = Query::DeviceGroup {
        program: CHAT.into(),
        account,
    };
    match query(store, asked) {
        Reply::DeviceGroup(group) => group,
        other => panic!("{other:?}"),
    }
}

fn leaf(store: &MockHost, account: u64, key: &[u8]) -> Option<AccountLeaf> {
    let asked = Query::AccountLeaves {
        program: CHAT.into(),
        accounts: vec![account],
        device: key.to_vec(),
    };
    match query(store, asked) {
        Reply::AccountLeaves(mut leaves) => leaves.pop().flatten(),
        other => panic!("{other:?}"),
    }
}

fn departures(store: &MockHost, accounts: &[u64]) -> Vec<u64> {
    let asked = Query::Departures {
        accounts: accounts.to_vec(),
    };
    match query(store, asked) {
        Reply::Departures(counts) => counts,
        other => panic!("{other:?}"),
    }
}

pub(super) fn departed(store: &MockHost, account: u64) -> u64 {
    match query(store, Query::Departed { account }) {
        Reply::Departed(count) => count,
        other => panic!("{other:?}"),
    }
}

fn shared(store: &MockHost, account: u64, name: [u8; 32]) -> Option<SharedSecret> {
    let asked = Query::SharedSecret {
        program: CHAT.into(),
        account,
        name,
    };
    match query(store, asked) {
        Reply::SharedSecret(kept) => kept,
        other => panic!("{other:?}"),
    }
}

fn sealed(store: &MockHost, asked: Query) -> Vec<(u64, Vec<u8>)> {
    match query(store, asked) {
        Reply::Sealed(rows) => rows,
        other => panic!("{other:?}"),
    }
}

fn chain(store: &MockHost, account: u64, generation: u64) -> Vec<(u64, Vec<u8>)> {
    let asked = Query::DeviceGroupChain {
        program: CHAT.into(),
        account,
        generation,
        from: 0,
        limit: 5,
    };
    sealed(store, asked)
}

pub(super) struct Pair {
    pub(super) store: MockHost,
    pub(super) alice: u64,
    pub(super) laptop: Handset,
    pub(super) phone: Handset,
}

pub(super) fn two_devices() -> Pair {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    add_second(&store, alice);
    let mut laptop = device(&store, ALICE, alice);
    let mut phone = device(&store, SECOND, alice);
    laptop.found(&device_group_key(CHAT, alice, 0));
    run(&store, &signed(&store, ALICE), found(0, b"")).unwrap();
    let package = phone.key_package();
    let offer = Op::PublishDeviceKeyPackages {
        program: CHAT.into(),
        key_packages: vec![bytes(&package)],
        last_resort: None,
    };
    run(&store, &signed(&store, SECOND), offer).unwrap();
    let (commit, welcome) = laptop.add(&[package]);
    let add = Op::CommitDeviceGroup {
        program: CHAT.into(),
        commit,
        welcome: Some(welcome),
        chain: b"first link".to_vec(),
    };
    run(&store, &signed(&store, ALICE), add).unwrap();
    laptop.merge();
    let asked = Query::DeviceGroupWelcome {
        program: CHAT.into(),
        account: alice,
        generation: 0,
        epoch: 0,
    };
    let Reply::Welcome(Some(welcome)) = query(&store, asked) else {
        panic!("the add's welcome is kept");
    };
    phone.join(&welcome);
    Pair {
        store,
        alice,
        laptop,
        phone,
    }
}

#[test]
fn a_device_founds_its_accounts_group_and_adds_the_next_device() {
    let Pair {
        store,
        alice,
        mut laptop,
        mut phone,
    } = two_devices();
    let kept = group(&store, alice).unwrap();
    assert_eq!((kept.generation, kept.epoch, kept.behind), (0, 1, false));
    assert_eq!(kept.group_id, group_id(&device_group_key(CHAT, alice, 0)));
    let keys: Vec<Vec<u8>> = (kept.leaves.iter().flatten())
        .map(|leaf| leaf.key.clone())
        .collect();
    assert_eq!(keys, [ALICE.to_vec(), SECOND.to_vec()]);
    let said = laptop.say("to my devices");
    assert_eq!(phone.hear(&said).unwrap(), Some(b"to my devices".to_vec()));

    let commits = Query::DeviceGroupCommits {
        program: CHAT.into(),
        account: alice,
        generation: 0,
        from: 0,
        limit: 5,
    };
    assert_eq!(sealed(&store, commits).len(), 1);
    assert_eq!(chain(&store, alice, 0), [(1, b"first link".to_vec())]);
    assert_eq!(group(&store, alice + 1), None);

    let read = store.query(env(Origin::Root, None, 100));
    let at = (CHAT.to_owned(), alice);
    let tables = (
        identity_contract::tables::DEVICE_GROUP_GENERATIONS.get(&read, &at),
        identity_contract::tables::DEVICE_OFFERS.get(&read, &at),
    );
    assert_eq!(
        (tables.0.unwrap(), tables.1.unwrap()),
        (Some(0), Some(1)),
        "the founding and the offer are written where the contract's tables say"
    );
    let link = (device_group_key(CHAT, alice, 0), 1);
    let chained = identity_contract::tables::DEVICE_GROUP_CHAINS.get(&read, &link);
    assert_eq!(chained.unwrap(), Some(b"first link".to_vec()));
}

#[test]
fn a_device_whose_own_leaf_is_the_only_live_one_founds_the_next_generation() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let mut laptop = device(&store, ALICE, alice);
    laptop.found(&device_group_key(CHAT, alice, 0));
    run(&store, &signed(&store, ALICE), found(0, b"")).unwrap();
    run(&store, &signed(&store, ALICE), found(1, b"")).unwrap();
    let kept = group(&store, alice).unwrap();
    assert_eq!((kept.generation, kept.epoch), (1, 0));
    let keys: Vec<Vec<u8>> = (kept.leaves.iter().flatten())
        .map(|leaf| leaf.key.clone())
        .collect();
    assert_eq!(keys, [ALICE.to_vec()]);
}

#[test]
fn a_live_device_outside_the_group_starts_the_next_generation_and_waits_for_no_other() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    add_second(&store, alice);
    device(&store, ALICE, alice);
    device(&store, SECOND, alice);
    run(&store, &signed(&store, ALICE), found(0, b"")).unwrap();
    run(&store, &signed(&store, SECOND), found(1, b"")).unwrap();
    let kept = group(&store, alice).unwrap();
    assert_eq!((kept.generation, kept.epoch, kept.behind), (1, 0, false));
    let keys: Vec<Vec<u8>> = (kept.leaves.iter().flatten())
        .map(|leaf| leaf.key.clone())
        .collect();
    assert_eq!(keys, [SECOND.to_vec()]);
    let lost = refused(&store, &signed(&store, ALICE), found(1, b""));
    assert_eq!(lost.code, code::WRONG_STATE, "one founder a generation");
}

#[test]
fn the_account_key_and_an_epochs_share_are_set_by_a_device_of_the_group() {
    let Pair { store, alice, .. } = two_devices();
    let as_phone = signed(&store, SECOND);
    let stale = refused(&store, &as_phone, account_key(0, 7));
    assert_eq!(stale.code, code::WRONG_STATE);
    run(&store, &as_phone, account_key(1, 7)).unwrap();
    let held = leaf(&store, alice, ALICE).unwrap();
    assert_eq!(
        (
            held.generation,
            held.epoch,
            held.mls_signature_key,
            held.acts
        ),
        (0, 1, Some([7; 32]), true)
    );
    assert!(!leaf(&store, alice, BOB).unwrap().acts);

    let share = |name: u8, epoch: u64, sealed: &[u8]| Op::ShareSecret {
        program: CHAT.into(),
        name: [name; 32],
        generation: 0,
        epoch,
        sealed: sealed.to_vec(),
    };
    run(&store, &as_phone, share(9, 1, b"first")).unwrap();
    run(&store, &signed(&store, ALICE), share(9, 1, b"second")).unwrap();
    let kept = SharedSecret {
        generation: 0,
        epoch: 1,
        sealed: b"first".to_vec(),
    };
    assert_eq!(shared(&store, alice, [9; 32]), Some(kept.clone()));
    assert_eq!(shared(&store, alice, [8; 32]), None);
    let several = Query::SharedSecrets {
        program: CHAT.into(),
        account: alice,
        names: vec![[8; 32], [9; 32]],
    };
    let Reply::SharedSecrets(several) = query(&store, several) else {
        panic!("another answer");
    };
    assert_eq!(several, [None, Some(kept)]);
    let ahead = refused(&store, &as_phone, share(8, 2, b"ahead"));
    assert_eq!(ahead.code, code::WRONG_STATE);
    let earlier = refused(&store, &as_phone, share(8, 0, b"earlier"));
    assert_eq!(earlier.code, code::WRONG_STATE);
    assert_eq!(shared(&store, alice, [8; 32]), None);

    let bob = create(&store, BOB, "Bob");
    let groupless = refused(&store, &signed(&store, BOB), share(7, 0, b"mine"));
    assert_eq!(groupless.code, code::WRONG_STATE);
    assert_eq!(leaf(&store, bob, BOB), None);
}

#[test]
fn a_key_that_leaves_marks_the_group_behind_and_retires_the_account_key_in_that_op() {
    let Pair {
        store,
        alice,
        mut laptop,
        ..
    } = two_devices();
    let as_laptop = signed(&store, ALICE);
    run(&store, &as_laptop, account_key(1, 7)).unwrap();
    assert_eq!(departed(&store, alice), 0);

    let removal = Op::RemoveKey {
        account: alice,
        key: SECOND.to_vec(),
    };
    run(&store, &signed(&store, SECOND), removal).unwrap();
    let kept = group(&store, alice).unwrap();
    assert!(kept.behind);
    assert!(kept.account_key.unwrap().retired);
    assert_eq!(departed(&store, alice), 1);
    let held = leaf(&store, alice, ALICE).unwrap();
    assert_eq!(
        (held.behind, held.mls_signature_key, held.acts),
        (true, None, true)
    );
    assert!(!leaf(&store, alice, SECOND).unwrap().acts);
    let behind = refused(&store, &as_laptop, account_key(1, 9));
    assert_eq!(behind.code, code::WRONG_STATE);
    let share = |epoch: u64| Op::ShareSecret {
        program: CHAT.into(),
        name: [5; 32],
        generation: 0,
        epoch,
        sealed: b"secret".to_vec(),
    };
    let exposed = refused(&store, &as_laptop, share(1));
    assert_eq!(exposed.code, code::WRONG_STATE);

    let cut = Op::CommitDeviceGroup {
        program: CHAT.into(),
        commit: laptop.remove(&[1]),
        welcome: None,
        chain: b"second link".to_vec(),
    };
    run(&store, &as_laptop, cut).unwrap();
    laptop.merge();
    run(&store, &as_laptop, account_key(2, 9)).unwrap();
    let left = refused(&store, &as_laptop, share(1));
    assert_eq!(left.code, code::WRONG_STATE);
    assert_eq!(shared(&store, alice, [5; 32]), None);
    run(&store, &as_laptop, share(2)).unwrap();
    assert_eq!(
        shared(&store, alice, [5; 32]).map(|kept| kept.epoch),
        Some(2)
    );
    let held = leaf(&store, alice, ALICE).unwrap();
    assert_eq!(
        (held.behind, held.epoch, held.mls_signature_key),
        (false, 2, Some([9; 32]))
    );
}

#[test]
fn a_device_left_behind_in_the_generation_that_set_the_account_key_retires_it_as_it_leaves() {
    let Pair { store, alice, .. } = two_devices();
    let as_laptop = signed(&store, ALICE);
    run(&store, &as_laptop, account_key(1, 7)).unwrap();
    run(&store, &as_laptop, found(1, b"")).unwrap();
    let kept = group(&store, alice).unwrap();
    assert_eq!(kept.generation, 1);
    assert!(!kept.account_key.unwrap().retired);

    let removal = Op::RemoveKey {
        account: alice,
        key: SECOND.to_vec(),
    };
    run(&store, &as_laptop, removal).unwrap();
    let kept = group(&store, alice).unwrap();
    assert!(!kept.behind, "it held no leaf of the new generation");
    assert!(
        kept.account_key.unwrap().retired,
        "it could open the key set in the generation it held"
    );
}

#[test]
fn a_device_that_leaves_retires_the_account_key_of_a_group_founded_before_a_rename() {
    let removal = |account| Op::RemoveKey {
        account,
        key: SECOND.to_vec(),
    };
    let retire = |_| Op::RetireDeviceEntry {
        program: "o/chat".into(),
    };
    let leaving: [&dyn Fn(u64) -> Op; 2] = [&removal, &retire];
    for leaves in leaving {
        let Pair {
            store,
            alice,
            laptop,
            phone,
        } = two_devices();
        run(&store, &signed(&store, ALICE), account_key(1, 7)).unwrap();
        store.renamed(CHAT, "o/chat");
        publish(&store, &laptop, ALICE, alice, "o/chat");
        publish(&store, &phone, SECOND, alice, "o/chat");
        let kept = group(&store, alice).unwrap();
        assert!(
            !kept.behind,
            "the same keys under the new name left nothing"
        );

        run(&store, &signed(&store, SECOND), leaves(alice)).unwrap();
        let kept = group(&store, alice).unwrap();
        assert!(kept.behind);
        assert!(kept.account_key.unwrap().retired);
    }
}

#[test]
fn an_entry_of_another_program_that_leaves_keeps_the_account_key() {
    let Pair {
        store,
        alice,
        phone,
        ..
    } = two_devices();
    run(&store, &signed(&store, ALICE), account_key(1, 7)).unwrap();
    publish(&store, &phone, SECOND, alice, "files");
    let retire = Op::RetireDeviceEntry {
        program: "files".into(),
    };
    run(&store, &signed(&store, SECOND), retire).unwrap();
    let kept = group(&store, alice).unwrap();
    assert!(!kept.behind);
    assert!(!kept.account_key.unwrap().retired);
}

#[test]
fn every_key_or_entry_that_stops_acting_for_an_account_is_counted() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    add_second(&store, alice);
    assert_eq!(departed(&store, alice), 0);
    let removal = Op::RemoveKey {
        account: alice,
        key: SECOND.to_vec(),
    };
    run(&store, &signed(&store, SECOND), removal).unwrap();
    assert_eq!(departed(&store, alice), 1);

    device(&store, ALICE, alice);
    assert_eq!(departed(&store, alice), 1);
    device(&store, ALICE, alice);
    assert_eq!(departed(&store, alice), 2);
    let retire = Op::RetireDeviceEntry {
        program: CHAT.into(),
    };
    run(&store, &signed(&store, ALICE), retire).unwrap();
    assert_eq!(departed(&store, alice), 3);

    let bob = create(&store, BOB, "Bob");
    assert_eq!(departed(&store, bob), 0);
    assert_eq!(departures(&store, &[bob, alice, bob]), [0, 3, 0]);
    assert_eq!(departures(&store, &[]), [0u64; 0]);
}

#[test]
fn a_group_is_refounded_as_the_next_generation_once_no_device_of_it_is_live() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let as_alice = signed(&store, ALICE);
    device(&store, ALICE, alice);
    run(&store, &as_alice, found(5, b"carried over")).unwrap();
    assert_eq!(chain(&store, alice, 5), [(0, b"carried over".to_vec())]);

    device(&store, ALICE, alice);
    assert!(group(&store, alice).unwrap().behind);
    let skipped = refused(&store, &as_alice, found(8, b""));
    assert_eq!(skipped.code, code::WRONG_STATE);
    run(&store, &as_alice, found(6, b"")).unwrap();
    let kept = group(&store, alice).unwrap();
    assert_eq!((kept.generation, kept.epoch, kept.behind), (6, 0, false));
    assert!(chain(&store, alice, 6).is_empty());
}

#[test]
fn a_device_of_a_person_or_an_agent_with_an_entry_founds_a_group_and_a_computer_none() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let entryless = refused(&store, &signed(&store, ALICE), found(0, b""));
    assert_eq!(entryless.code, code::WRONG_STATE);
    let bot = create_agent(&store, ALICE, "bot");
    add_agent_key(&store, ALICE, bot, BOT).unwrap();
    device(&store, BOT, bot);
    run(&store, &signed(&store, BOT), found(0, b"")).unwrap();
    assert_eq!(group(&store, bot).map(|group| group.epoch), Some(0));
    assert_eq!(group(&store, alice), None);

    let machine = told_by_halo(&store, &NODE, true).expect("the node's key gets an account");
    device(&store, &NODE, machine);
    let computer = refused(&store, &signed(&store, &NODE), found(0, b""));
    assert_eq!(computer.code, code::UNAUTHORIZED);
}

pub(super) fn last_left(store: &MockHost, account: u64) -> [Option<u64>; 3] {
    let asked = Query::LastLeft {
        program: CHAT.into(),
        keys: vec![(account, 0), (account, 1), (account, 2)],
    };
    match query(store, asked) {
        Reply::LastLeft(heights) => heights.try_into().unwrap(),
        other => panic!("{other:?}"),
    }
}

pub(super) fn leaves_at(store: &MockHost, by: &[u8], height: u64, account: u64, key: &[u8]) {
    let removal = Op::RemoveKey {
        account,
        key: key.to_vec(),
    };
    let env = Env {
        height,
        ..signed(store, by)
    };
    run(store, &env, removal).unwrap();
}

#[test]
fn a_key_that_leaves_is_noted_for_the_generations_it_was_in_and_not_for_the_next() {
    let Pair { store, alice, .. } = two_devices();
    run(&store, &signed(&store, ALICE), found(1, b"")).unwrap();
    assert_eq!(last_left(&store, alice), [None; 3]);
    leaves_at(&store, ALICE, 9, alice, SECOND);
    assert_eq!(last_left(&store, alice), [Some(9), None, None]);
    assert_eq!(last_left(&store, alice + 1), [None; 3]);

    let joins = consented_by(ALICE, alice, SPARE, 0);
    run(&store, &signed_at(&store, SPARE, 150).unwrap(), joins).unwrap();
    device(&store, SPARE, alice);
    run(&store, &signed(&store, SPARE), found(2, b"")).unwrap();
    leaves_at(&store, ALICE, 12, alice, SPARE);
    assert_eq!(
        last_left(&store, alice),
        [Some(12); 3],
        "a founding carries the earlier generations over"
    );
}

#[test]
fn a_device_taken_out_of_the_group_before_its_key_leaves_is_noted_as_it_leaves() {
    let Pair {
        store,
        alice,
        mut laptop,
        ..
    } = two_devices();
    let retire = Op::RetireDeviceEntry {
        program: CHAT.into(),
    };
    run(&store, &signed(&store, SECOND), retire).unwrap();
    let cut = Op::CommitDeviceGroup {
        program: CHAT.into(),
        commit: laptop.remove(&[1]),
        welcome: None,
        chain: b"second link".to_vec(),
    };
    run(&store, &signed(&store, ALICE), cut).unwrap();
    assert_eq!(
        last_left(&store, alice),
        [None; 3],
        "its key still acts for the account"
    );
    leaves_at(&store, ALICE, 9, alice, SECOND);
    assert_eq!(last_left(&store, alice), [Some(9), None, None]);
}

#[test]
fn account_leaves_answer_each_account_in_the_order_asked() {
    let Pair { store, alice, .. } = two_devices();
    let asked = Query::AccountLeaves {
        program: CHAT.into(),
        accounts: vec![alice + 1, alice],
        device: ALICE.to_vec(),
    };
    let Reply::AccountLeaves(leaves) = query(&store, asked) else {
        panic!("the reply is not the accounts' leaves");
    };
    assert_eq!(leaves.len(), 2);
    assert!(leaves[0].is_none());
    assert!(leaves[1].as_ref().is_some_and(|leaf| leaf.acts));
}

#[test]
fn a_founding_names_a_generation_with_one_after_it() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let _laptop = device(&store, ALICE, alice);
    let last = refused(&store, &signed(&store, ALICE), found(u64::MAX, b""));
    assert_eq!(last.code, code::INVALID_INPUT);
    assert_eq!(group(&store, alice), None);
}

#[test]
fn a_devices_key_packages_are_kept_for_the_program_they_were_offered_to() {
    const FILES: &str = "files";
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let laptop = device(&store, ALICE, alice);
    let mls_signature_key: [u8; 32] = laptop.signer.public().try_into().unwrap();
    let agreement_key = [1; 32];
    let statement = device_entry_statement(
        FILES,
        b"net",
        alice,
        ALICE,
        &agreement_key,
        &mls_signature_key,
    );
    let entry = Op::PublishDeviceEntry {
        kind: DeviceKind::Person,
        program: FILES.into(),
        agreement_key,
        mls_signature_key,
        signature: proof(::program::view_sign::VIEW_SIGN.as_bytes(), &statement),
    };
    let as_laptop = signed(&store, ALICE);
    run(&store, &as_laptop, entry).unwrap();
    let offered = |program: &str| {
        let asked = Query::DeviceKeyPackages {
            program: program.into(),
            devices: vec![ALICE.to_vec()],
        };
        match query(&store, asked) {
            Reply::KeyPackages(mut offered) => offered.pop().and_then(|(_, package)| package),
            other => panic!("{other:?}"),
        }
    };
    let last_resort = |program: &str, package: &[u8]| Op::PublishDeviceKeyPackages {
        program: program.into(),
        key_packages: Vec::new(),
        last_resort: Some(package.to_vec()),
    };
    let for_chat = bytes(&laptop.key_package());
    let for_files = bytes(&laptop.key_package());
    run(&store, &as_laptop, last_resort(CHAT, &for_chat)).unwrap();
    assert_eq!(offered(FILES), None);
    run(&store, &as_laptop, last_resort(FILES, &for_files)).unwrap();
    run(&store, &as_laptop, last_resort(FILES, &for_chat)).unwrap();
    assert_eq!(offered(CHAT), Some(for_chat.clone()));
    assert_eq!(offered(FILES), Some(for_chat));
}

const LETTERS: &str = "crosspond/letters";
const CROSSPOND: &str = "crosspond";

fn speaking(env: Env) -> Env {
    let crossing = MockHost::roles_with(abi::role::CROSSPOND, CROSSPOND);
    Env {
        roles: MockHost::roles_and(crossing, LETTERS, "o/chat"),
        ..env
    }
}

fn card(store: &MockHost, account: u64) -> Crossing {
    let ctx = store.query(speaking(env(Origin::Root, None, 100)));
    match Identity::query(&ctx, Query::Crossing { number: account }).unwrap() {
        Reply::Crossing(Some(card)) => card.read().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn brought(store: &MockHost) -> usize {
    let told = store.take_emissions().into_iter();
    told.filter(|told| told.target == CROSSPOND).count()
}

#[test]
fn an_account_key_is_on_the_card_under_the_role_its_program_fills_and_leaves_it_when_retired() {
    let Pair { store, alice, .. } = two_devices();
    store.renamed(CHAT, "o/chat");
    assert_eq!(card(&store, alice).keys.0, []);
    brought(&store);

    let as_phone = speaking(signed_at(&store, SECOND, 200).unwrap());
    run(&store, &as_phone, account_key(1, 7)).unwrap();
    let keyed = card(&store, alice);
    let sits_under = RoleKey {
        role: LETTERS.into(),
        mls_signature_key: [7; 32],
    };
    assert_eq!((keyed.keys.0, keyed.updated_at), (vec![sits_under], 200));
    assert_eq!(brought(&store), 1);

    let removal = Op::RemoveKey {
        account: alice,
        key: SECOND.to_vec(),
    };
    let as_phone = speaking(signed_at(&store, SECOND, 300).unwrap());
    run(&store, &as_phone, removal).unwrap();
    let left = card(&store, alice);
    assert_eq!((left.keys.0, left.updated_at), (Vec::new(), 300));
    assert_eq!(brought(&store), 1);
}
