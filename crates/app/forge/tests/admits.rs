//! Whom a repository admits, asked of forge before an op is run, is what forge answers when that
//! account sends the op.
use crate::common;
use common::*;

use forge::{Guarded, Right};

const REPO: &str = "project";

fn admitted(sandbox: &MemorySandbox, account: u64, right: Right) -> bool {
    let query = Query::Admits {
        repo: REPO.into(),
        account,
        right,
    };
    match abi::decode(&ask(sandbox, &query).unwrap()).unwrap() {
        Reply::Admits { admitted, .. } => admitted,
        other => panic!("{other:?}"),
    }
}

fn access(sandbox: &MemorySandbox) -> [Guarded; 2] {
    let query = Query::Access { repo: REPO.into() };
    match abi::decode(&ask(sandbox, &query).unwrap()).unwrap() {
        Reply::Access { push, settings, .. } => [push, settings],
        other => panic!("{other:?}"),
    }
}

fn number(key: &[u8]) -> u64 {
    person(key).account().unwrap()
}

fn op_of(right: Right, commit: Oid) -> Op {
    match right {
        Right::Push => Op::Dispatch {
            repo: REPO.into(),
            event_type: "nightly".into(),
            payload: Vec::new(),
            at: forge::Revision::Oid(commit.to_hex()),
        },
        Right::Settings => Op::RequireReview {
            repo: REPO.into(),
            required: false,
        },
    }
}

#[track_caller]
fn agrees_with_what_forge_does(
    sandbox: &MemorySandbox,
    commit: Oid,
    expected: [(&[u8], Right, bool); 4],
) {
    for (key, right, expects) in expected {
        let does = act(sandbox, key, &op_of(right, commit)).is_ok();
        let says = admitted(sandbox, number(key), right);
        let who = String::from_utf8_lossy(key);
        assert_eq!((does, says), (expects, expects), "{who} {right:?}");
    }
}

fn seeded() -> (MemorySandbox, Oid) {
    let mut sandbox = founded();
    sandbox
        .chain
        .seat::<ownership::Ownership>(ownership::PROGRAM);
    create(&sandbox, REPO, HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let main = file_commit(&mut store, &[], 1, &[("a", b"1\n")]);
    let zero = Hash::Sha1.zero();
    let pack = pack_of(&store, &all_ids(&store));
    push(
        &sandbox,
        OWNER,
        REPO,
        &[(zero, main, "refs/heads/main")],
        &pack,
    )
    .unwrap();
    (sandbox, main)
}

fn as_owner<O: borsh::BorshSerialize>(sandbox: &MemorySandbox, op: &O) -> Vec<u8> {
    let owner = Origin::Signed(OWNER.to_vec());
    sandbox.chain.submit(owner, ownership::PROGRAM, op).unwrap()
}

#[test]
fn a_repository_admits_its_owner_alone_until_its_owner_lists_another() {
    let (sandbox, main) = seeded();
    agrees_with_what_forge_does(
        &sandbox,
        main,
        [
            (OWNER, Right::Push, true),
            (OWNER, Right::Settings, true),
            (WRITER, Right::Push, false),
            (WRITER, Right::Settings, false),
        ],
    );

    sandbox
        .list_writers(OWNER, REPO, &[person(WRITER)])
        .unwrap();
    assert!(
        !admitted(&sandbox, number(WRITER), Right::Push),
        "ownership still refuses whom access now admits"
    );

    let let_in = |guarded: &Guarded| {
        let amend = ownership::Op::AmendItem {
            program: forge::PROGRAM.into(),
            key: guarded.key.clone(),
            name: "writers".into(),
            add: vec![ownership::Party::Account(number(WRITER))],
            remove: Vec::new(),
            like: None,
        };
        as_owner(&sandbox, &amend);
    };
    let [push, settings] = access(&sandbox);
    let owner = ownership::Party::Account(number(OWNER));
    for guarded in [&push, &settings] {
        assert_eq!(guarded.record.as_ref().unwrap().owner, owner);
    }
    let_in(&push);
    agrees_with_what_forge_does(
        &sandbox,
        main,
        [
            (OWNER, Right::Push, true),
            (OWNER, Right::Settings, true),
            (WRITER, Right::Push, true),
            (WRITER, Right::Settings, false),
        ],
    );

    let settings_list = forge::settings_key(REPO);
    sandbox
        .list_on(OWNER, &settings_list, &[person(WRITER)])
        .unwrap();
    let_in(&settings);
    agrees_with_what_forge_does(
        &sandbox,
        main,
        [
            (OWNER, Right::Push, true),
            (OWNER, Right::Settings, true),
            (WRITER, Right::Push, true),
            (WRITER, Right::Settings, true),
        ],
    );
}

#[test]
fn an_archived_repository_admits_no_one() {
    let (sandbox, main) = seeded();
    let archive = Op::Archive {
        repo: REPO.into(),
        archived: true,
    };
    act(&sandbox, OWNER, &archive).unwrap();
    agrees_with_what_forge_does(
        &sandbox,
        main,
        [
            (OWNER, Right::Push, false),
            (OWNER, Right::Settings, false),
            (WRITER, Right::Push, false),
            (WRITER, Right::Settings, false),
        ],
    );
}

#[test]
fn a_repository_forge_does_not_hold_is_refused_by_name() {
    let sandbox = founded();
    let query = Query::Admits {
        repo: "elsewhere".into(),
        account: 11,
        right: Right::Push,
    };
    let refused = ask(&sandbox, &query).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    assert!(refused.message.contains("elsewhere"), "{}", refused.message);
}
