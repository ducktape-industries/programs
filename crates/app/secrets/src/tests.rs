//! secrets over a MockHost: every op acts on the sender's own secret, a remove drops its offers
//! on both sides, and the listings page by owner and by account.
use ::program::{Env, Error, MockHost, Program, code};
use identity_contract::mock::{HostIdentity as _, Roster};

use crate::*;

const ALICE: u64 = 31;
const BOB: u64 = 32;
const CAROL: u64 = 33;
const STRANGER: u64 = 34;

fn env() -> Env {
    Env {
        time: 1_800_000_000_000,
        ..MockHost::env(PROGRAM)
    }
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let key = format!("key-{account}").into_bytes();
    let env = env().signed(key, Some(account));
    host.attempt(|| Secrets::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Secrets::query(&host.query(env()), query).unwrap()
}

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(10),
    }
}

fn create(host: &MockHost, account: u64, name: &str) -> Result<(), Error> {
    let op = Op::Create {
        name: name.into(),
        kind: SecretKind::Value,
        label: format!("label of {name}"),
        access: Access::default(),
    };
    send(host, account, op)
}

fn offer(name: &str, accounts: Vec<u64>) -> Op {
    Op::Offer {
        name: name.into(),
        accounts,
    }
}

fn secret(host: &MockHost, owner: u64, name: &str) -> Option<SecretRow> {
    match ask(
        host,
        Query::Ref {
            owner,
            name: name.into(),
        },
    ) {
        Reply::Ref(row) => row,
        other => panic!("{other:?}"),
    }
}

fn names(host: &MockHost, owner: u64) -> Vec<String> {
    match ask(
        host,
        Query::Refs {
            owner,
            page: page(),
        },
    ) {
        Reply::Refs(listed) => listed.items.into_iter().map(|row| row.name).collect(),
        other => panic!("{other:?}"),
    }
}

fn offered(host: &MockHost, account: u64) -> Vec<SecretRef> {
    match ask(
        host,
        Query::Offered {
            account,
            page: page(),
        },
    ) {
        Reply::Offered(listed) => listed.items,
        other => panic!("{other:?}"),
    }
}

fn offered_to(host: &MockHost, owner: u64, name: &str) -> Vec<u64> {
    let query = Query::OfferedTo {
        owner,
        name: name.into(),
        page: page(),
    };
    match ask(host, query) {
        Reply::OfferedTo(listed) => listed.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_secret_is_made_under_its_senders_own_name_and_a_second_of_the_same_name_is_refused() {
    let host = MockHost::default();
    create(&host, ALICE, "deploy").unwrap();
    create(&host, BOB, "deploy").unwrap();
    let again = create(&host, ALICE, "deploy").unwrap_err();
    assert_eq!(again.code, code::ALREADY_EXISTS);
    let row = secret(&host, ALICE, "deploy").unwrap();
    assert_eq!(row.kind, SecretKind::Value);
    assert_eq!(row.access, Access::default());
    assert_eq!(row.created, 1_800_000_000_000);
    assert_eq!(names(&host, ALICE), ["deploy"]);
    assert_eq!(names(&host, BOB), ["deploy"]);
}

#[test]
fn a_blank_name_is_refused() {
    let host = MockHost::default();
    let refused = create(&host, ALICE, "").unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(names(&host, ALICE).is_empty());
}

#[test]
fn a_key_and_a_policy_nothing_uses_are_refused_and_change_nothing() {
    let host = MockHost::default();
    let made = |kind, access| Op::Create {
        name: "signer".into(),
        kind,
        label: "a signer".into(),
        access,
    };
    let sign = Access {
        sign: Some(7),
        ..Access::default()
    };
    let inject = Access {
        inject: Some(7),
        ..Access::default()
    };
    let key = made(SecretKind::Key(Algorithm::Ed25519), Access::default());
    for unused in [
        key,
        made(SecretKind::Value, sign),
        made(SecretKind::Value, inject),
    ] {
        let refused = send(&host, ALICE, unused).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    assert!(names(&host, ALICE).is_empty());
    create(&host, ALICE, "deploy").unwrap();
    for access in [sign, inject] {
        let name = "deploy".to_owned();
        let refused = send(&host, ALICE, Op::SetAccess { name, access }).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
}

#[test]
fn access_and_label_change_only_the_senders_own_secret() {
    let host = MockHost::default();
    create(&host, ALICE, "deploy").unwrap();
    let access = Access {
        read: Some(7),
        sign: None,
        inject: None,
    };
    let set = Op::SetAccess {
        name: "deploy".into(),
        access,
    };
    let by_bob = send(&host, BOB, set.clone()).unwrap_err();
    assert_eq!(by_bob.code, code::NOT_FOUND);
    send(&host, ALICE, set).unwrap();
    let relabel = Op::Relabel {
        name: "deploy".into(),
        label: "Deploy token".into(),
    };
    send(&host, ALICE, relabel).unwrap();
    let row = secret(&host, ALICE, "deploy").unwrap();
    assert_eq!(row.access, access);
    assert_eq!(row.label, "Deploy token");
}

#[test]
fn an_offer_lists_on_both_sides_and_a_remove_drops_it_from_both() {
    let host = MockHost::default();
    host.identity(Roster::users([ALICE, BOB, CAROL]));
    create(&host, ALICE, "deploy").unwrap();
    create(&host, ALICE, "signing").unwrap();
    send(&host, ALICE, offer("deploy", vec![BOB, CAROL])).unwrap();
    send(&host, ALICE, offer("signing", vec![BOB])).unwrap();
    let missing = send(&host, BOB, offer("deploy", vec![CAROL])).unwrap_err();
    assert_eq!(missing.code, code::NOT_FOUND);
    let nobody = send(&host, ALICE, offer("deploy", vec![STRANGER])).unwrap_err();
    assert_eq!(nobody.code, code::NOT_FOUND);
    send(&host, ALICE, offer("deploy", vec![ALICE])).unwrap();
    assert_eq!(offered_to(&host, ALICE, "deploy"), [BOB, CAROL]);
    let to_bob: Vec<String> = offered(&host, BOB).into_iter().map(|r| r.name).collect();
    assert_eq!(to_bob, ["deploy", "signing"]);
    let shared = ask(
        &host,
        Query::Shared {
            account: BOB,
            page: page(),
        },
    );
    let Reply::Shared(shared) = shared else {
        panic!("{shared:?}");
    };
    let labels: Vec<String> = (shared.items.into_iter())
        .map(|row| row.secret.label)
        .collect();
    assert_eq!(labels, ["label of deploy", "label of signing"]);
    let withdraw = Op::Withdraw {
        name: "signing".into(),
        accounts: vec![BOB],
    };
    send(&host, ALICE, withdraw).unwrap();
    send(
        &host,
        ALICE,
        Op::Remove {
            name: "deploy".into(),
        },
    )
    .unwrap();
    assert!(offered(&host, BOB).is_empty());
    assert!(offered(&host, CAROL).is_empty());
    assert!(offered_to(&host, ALICE, "deploy").is_empty());
    assert_eq!(secret(&host, ALICE, "deploy"), None);
    assert_eq!(names(&host, ALICE), ["signing"]);
}

#[test]
fn whoever_signs_an_offer_or_a_withdrawal_reads_which_accounts_it_names() {
    let accounts = vec![BOB, CAROL];
    let withdraw = Op::Withdraw {
        name: "deploy".into(),
        accounts: accounts.clone(),
    };
    for op in [offer("deploy", accounts), withdraw] {
        let named = [BOB, CAROL].map(describe::Value::Account).to_vec();
        let fields = [describe::field("accounts", describe::Value::List(named))];
        assert_eq!(crate::describe(&op).fields, fields);
    }
}
