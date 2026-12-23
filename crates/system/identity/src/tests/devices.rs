// Device records: one entry per program on the key that signs it, a replaced or retired entry
// logged, and the record gone and logged with its key or its account.

use super::*;
use crate::{Device, DeviceKind, device_entry_statement};
use ::program::ProgramId;

fn entry(key: &[u8], account: u64, program: &str, seed: u8) -> Op {
    let agreement_key = [seed; 32];
    let mls_signature_key = [seed.wrapping_add(1); 32];
    let statement = device_entry_statement(
        program,
        b"net",
        account,
        key,
        &agreement_key,
        &mls_signature_key,
    );
    Op::PublishDeviceEntry {
        kind: DeviceKind::Person,
        program: program.into(),
        agreement_key,
        mls_signature_key,
        signature: proof(::program::view_sign::VIEW_SIGN.as_bytes(), &statement),
    }
}

fn retire(program: &str) -> Op {
    Op::RetireDeviceEntry {
        program: program.into(),
    }
}

fn device(store: &MockHost, key: &[u8]) -> Option<Device> {
    match query(store, Query::Device { key: key.to_vec() }) {
        Reply::Device(device) => device,
        other => panic!("{other:?}"),
    }
}

fn programs_of(store: &MockHost, key: &[u8]) -> Vec<ProgramId> {
    device(store, key)
        .map(|device| {
            device
                .entries
                .into_iter()
                .map(|entry| entry.program)
                .collect()
        })
        .unwrap_or_default()
}

type Logged = (Vec<(Vec<u8>, Option<ProgramId>)>, u64);

fn removals(store: &MockHost, after: u64) -> Logged {
    match query(store, Query::Removals { after, limit: 10 }) {
        Reply::Removals { removed, head } => (
            removed
                .into_iter()
                .map(|removed| (removed.key, removed.program))
                .collect(),
            head,
        ),
        other => panic!("{other:?}"),
    }
}

fn add_second(store: &MockHost, alice: u64) {
    run(
        store,
        &signed_at(store, SECOND, 150).unwrap(),
        consented_by(ALICE, alice, SECOND, 0),
    )
    .unwrap();
}

#[test]
fn a_key_holds_one_entry_per_program_and_a_replaced_or_retired_entry_is_logged() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let as_alice = signed(&store, ALICE);
    run(&store, &as_alice, entry(ALICE, alice, "chat", 1)).unwrap();
    run(&store, &as_alice, entry(ALICE, alice, "files", 3)).unwrap();
    assert_eq!(programs_of(&store, ALICE), ["chat", "files"]);
    assert_eq!(removals(&store, 0), (vec![], 0));

    run(&store, &as_alice, entry(ALICE, alice, "chat", 5)).unwrap();
    let held = device(&store, ALICE).unwrap();
    assert_eq!(held.account, alice);
    let chat = held
        .entries
        .iter()
        .find(|entry| entry.program == "chat")
        .unwrap();
    assert_eq!(chat.agreement_key, [5; 32]);
    assert_eq!(
        removals(&store, 0),
        (vec![(ALICE.to_vec(), Some("chat".into()))], 1)
    );

    run(&store, &as_alice, retire("files")).unwrap();
    assert_eq!(programs_of(&store, ALICE), ["chat"]);
    assert_eq!(
        removals(&store, 1),
        (vec![(ALICE.to_vec(), Some("files".into()))], 2)
    );
    run(&store, &as_alice, retire("chat")).unwrap();
    assert_eq!(device(&store, ALICE), None);
    assert_eq!(removals(&store, 2).1, 3);
    assert_eq!(
        refused(&store, &as_alice, retire("chat")).code,
        code::NOT_FOUND
    );
}

#[test]
fn an_entry_another_key_signed_or_for_another_account_is_refused() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let as_alice = signed(&store, ALICE);
    let mut forged = entry(ALICE, alice, "chat", 1);
    if let Op::PublishDeviceEntry { signature, .. } = &mut forged {
        *signature = b"nope".to_vec();
    }
    assert_eq!(refused(&store, &as_alice, forged).code, code::INVALID_INPUT);
    assert_eq!(
        refused(&store, &as_alice, entry(ALICE, bob, "chat", 1)).code,
        code::INVALID_INPUT
    );
    assert_eq!(
        refused(&store, &as_alice, entry(BOB, alice, "chat", 1)).code,
        code::INVALID_INPUT
    );
    assert_eq!(device(&store, ALICE), None);
}

#[test]
fn an_entry_with_no_signature_of_its_own_stands_on_the_key_that_signed_its_frame() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let unsigned = Op::PublishDeviceEntry {
        kind: DeviceKind::Person,
        program: "chat".into(),
        agreement_key: [1; 32],
        mls_signature_key: [2; 32],
        signature: Vec::new(),
    };
    run(&store, &signed(&store, ALICE), unsigned.clone()).unwrap();
    let held = device(&store, ALICE).unwrap();
    assert_eq!((held.account, held.entries.len()), (alice, 1));
    assert_eq!(held.entries[0].mls_signature_key, [2; 32]);
    assert_eq!(device(&store, BOB), None, "no other key's record moved");
    run(&store, &signed(&store, BOB), unsigned).unwrap();
    assert_eq!(device(&store, BOB).unwrap().account, bob);
}

#[test]
fn a_removed_key_takes_its_record_with_it_into_the_log() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    add_second(&store, alice);
    let as_second = signed(&store, SECOND);
    run(&store, &as_second, entry(SECOND, alice, "chat", 7)).unwrap();
    run(
        &store,
        &signed(&store, ALICE),
        entry(ALICE, alice, "chat", 9),
    )
    .unwrap();
    let listed = match query(
        &store,
        Query::Devices {
            account: alice,
            page: PageRequest::every(),
        },
    ) {
        Reply::Devices(page) => page.items.len(),
        other => panic!("{other:?}"),
    };
    assert_eq!(listed, 2);

    let removal = Op::RemoveKey {
        account: alice,
        key: SECOND.to_vec(),
    };
    run(&store, &as_second, removal).unwrap();
    assert_eq!(device(&store, SECOND), None);
    assert_eq!(removals(&store, 0), (vec![(SECOND.to_vec(), None)], 1));
    assert!(device(&store, ALICE).is_some());
}

#[test]
fn a_revoked_agent_takes_its_records_with_it_into_the_log() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let bot = create_agent(&store, ALICE, "bot");
    add_agent_key(&store, ALICE, bot, BOT).unwrap();
    run(&store, &signed(&store, BOT), entry(BOT, bot, "chat", 2)).unwrap();
    assert!(device(&store, BOT).is_some());

    run(&store, &signed(&store, ALICE), Op::Revoke { account: bot }).unwrap();
    assert_eq!(device(&store, BOT), None);
    assert_eq!(removals(&store, 0), (vec![(BOT.to_vec(), None)], 1));
}

fn departed(store: &MockHost, account: u64) -> u64 {
    match query(store, Query::Departed { account }) {
        Reply::Departed(count) => count,
        other => panic!("{other:?}"),
    }
}

fn serving(store: &MockHost, key: &[u8], program: &str) -> Option<Vec<ProgramId>> {
    let asked = Query::DeviceEntry {
        key: key.to_vec(),
        program: program.into(),
    };
    match query(store, asked) {
        Reply::Device(device) => device.map(|device| {
            device
                .entries
                .into_iter()
                .map(|entry| entry.program)
                .collect()
        }),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_entry_serves_its_program_under_every_id_a_rename_gave_it() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let as_alice = signed(&store, ALICE);
    run(&store, &as_alice, entry(ALICE, alice, "chat", 1)).unwrap();
    run(&store, &as_alice, entry(ALICE, alice, "files", 3)).unwrap();
    store.renamed("chat", "o/chat");
    assert_eq!(serving(&store, ALICE, "o/chat"), Some(vec!["chat".into()]));
    assert_eq!(serving(&store, ALICE, "o/sketch"), None);

    let before = departed(&store, alice);
    run(&store, &as_alice, entry(ALICE, alice, "o/chat", 1)).unwrap();
    assert_eq!(
        programs_of(&store, ALICE),
        ["files", "o/chat"],
        "the new id's entry replaces the old id's"
    );
    assert_eq!(
        departed(&store, alice),
        before,
        "the same keys left nothing"
    );
    assert_eq!(removals(&store, 0), (vec![], 0));

    run(&store, &as_alice, entry(ALICE, alice, "o/chat", 5)).unwrap();
    assert_eq!(departed(&store, alice), before + 1, "other keys departed");
    assert_eq!(
        removals(&store, 0),
        (vec![(ALICE.to_vec(), Some("o/chat".into()))], 1)
    );
    let asked = Query::DeviceEntries {
        account: alice,
        program: "chat".into(),
        page: crate::PageRequest::first(10),
    };
    let listed = match query(&store, asked) {
        Reply::Devices(page) => page.items,
        other => panic!("{other:?}"),
    };
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].entries.len(), 1);
    assert_eq!(listed[0].entries[0].agreement_key, [5; 32]);

    run(&store, &as_alice, retire("chat")).unwrap();
    assert_eq!(programs_of(&store, ALICE), ["files"]);
}

#[test]
fn a_key_keeping_both_ids_of_a_renamed_program_serves_the_newest() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let as_alice = signed(&store, ALICE);
    run(&store, &as_alice, entry(ALICE, alice, "o/chat", 7)).unwrap();
    run(&store, &as_alice, entry(ALICE, alice, "chat", 1)).unwrap();
    assert_eq!(programs_of(&store, ALICE), ["o/chat", "chat"]);
    store.renamed("chat", "o/chat");
    let newest = device(&store, ALICE).unwrap();
    let asked = Query::DeviceEntry {
        key: ALICE.to_vec(),
        program: "o/chat".into(),
    };
    let Reply::Device(Some(served)) = query(&store, asked) else {
        panic!("no entry serves o/chat");
    };
    let expected = (newest.entries.iter())
        .max_by_key(|entry| entry.added_at)
        .unwrap()
        .clone();
    assert_eq!(served.entries, [expected]);
}
