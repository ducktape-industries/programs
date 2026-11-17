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
