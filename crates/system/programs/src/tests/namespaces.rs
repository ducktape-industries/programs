// Namespaces: who alone makes a new name under one, who holds the names made there, who hands
// one on, and a founding's namespace held by its founder's key.

use ::program::{AccountNumber, Error, Scheme};

use super::*;
use crate::NOTICE;
use crate::rules::OWNERS;

const TIP: u64 = 10;
const ADA: AccountNumber = 7;
const BEN: AccountNumber = 8;
const FOUNDER: [u8; 32] = [4; 32];
const LAPTOP: [u8; 32] = [5; 32];

fn founded(namespaces: Vec<programs_contract::Namespace>) -> (MockHost, BlobId) {
    let store = MockHost::default();
    let mut genesis = genesis(
        vec![entry("chat", BlobId::Sha256([1; 32]))],
        Vec::new(),
        Vec::new(),
    );
    genesis.namespaces = namespaces;
    crate::rules::init(&store.exec(env(0, Origin::Root)), genesis);
    let blobs = blobs_role(&store);
    fold_to(&store, TIP + 1);
    let code = readable(&store, &blobs, b"wasm");
    (store, code)
}

fn identified(store: &MockHost) -> MockHost {
    let identity = MockHost::default();
    identity::Identity::init(&identity.exec(MockHost::env(identity::PROGRAM).root()), &[]).unwrap();
    store.sibling::<identity::Identity>(MockHost::role(abi::role::IDENTITY), &identity);
    identity
}

fn created(identity: &MockHost, key: &[u8]) -> AccountNumber {
    let signed = MockHost::env(identity::PROGRAM).signed(key.to_vec(), None);
    let create = identity::Op::Create {
        name: "founder".into(),
        scheme: Scheme::Ed25519,
    };
    identity::Identity::execute(&identity.exec(signed), create).unwrap();
    abi::decode(&identity.take_output()).unwrap()
}

fn by(account: AccountNumber) -> Env {
    Env {
        height: TIP + 1,
        ..MockHost::env(crate::PROGRAM)
    }
    .signed([account as u8; 32], Some(account))
}

fn vote() -> Env {
    authority(TIP + 1)
}

fn set(program: &str, code: BlobId) -> Op {
    Op::ScheduleOverIn {
        blocks: NOTICE,
        change: Change::Set(entry(program, code)),
        expected: None,
    }
}

fn hand(namespace: &str, holder: Holder) -> Op {
    Op::OwnNamespace {
        namespace: namespace.into(),
        holder,
    }
}

fn run(store: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    store.attempt(|| Programs::execute(&store.exec(env), op))
}

fn refused(store: &MockHost, env: Env, op: Op) -> String {
    store
        .refused(|| Programs::execute(&store.exec(env), op))
        .code
}

fn holder_of_namespace(store: &MockHost, namespace: &str) -> Option<Holder> {
    let asked = Query::Namespace(namespace.into());
    let Reply::Namespace { holder, .. } =
        Programs::query(&store.query(env(TIP + 1, Origin::Root)), asked).unwrap()
    else {
        panic!("Namespace answers Namespace")
    };
    holder
}

#[test]
fn a_new_name_under_a_held_namespace_is_made_by_its_holder_alone_and_held_by_it() {
    let (store, code) = founded(Vec::new());
    run(&store, vote(), hand("lab", Holder::Accounts(vec![ADA]))).unwrap();
    assert_eq!(
        refused(&store, by(BEN), set("lab/game", code)),
        code::UNAUTHORIZED
    );
    run(&store, by(ADA), set("lab/game", code)).unwrap();
    let held = OWNERS.get(
        &store.query(env(TIP + 1, Origin::Root)),
        &"lab/game".to_owned(),
    );
    assert_eq!(held.unwrap(), Some(Holder::Accounts(vec![ADA])));
    run(&store, by(BEN), set("other/game", code)).unwrap();
}

#[test]
fn a_namespace_nobody_holds_is_handed_out_by_the_vote_alone_and_then_by_its_holder() {
    let (store, _) = founded(Vec::new());
    assert_eq!(holder_of_namespace(&store, "lab"), None);
    assert_eq!(
        refused(&store, by(BEN), hand("lab", Holder::Account(BEN))),
        code::UNAUTHORIZED
    );
    run(&store, vote(), hand("lab", Holder::Account(BEN))).unwrap();
    run(&store, by(BEN), hand("lab", Holder::Account(ADA))).unwrap();
    assert_eq!(
        refused(&store, by(BEN), hand("lab", Holder::Account(BEN))),
        code::UNAUTHORIZED
    );
    assert_eq!(
        holder_of_namespace(&store, "lab"),
        Some(Holder::Account(ADA))
    );
}

#[test]
fn a_namespace_is_an_owner_without_a_slash() {
    let (store, _) = founded(Vec::new());
    assert_eq!(
        refused(&store, vote(), hand("lab/game", Holder::Vote)),
        code::INVALID_INPUT
    );
    assert_eq!(
        refused(&store, vote(), hand("", Holder::Vote)),
        code::INVALID_INPUT
    );
}

#[test]
fn a_foundings_namespace_is_held_by_its_founders_key_once_the_founder_has_an_account() {
    let founder = programs_contract::Namespace {
        name: "lab".into(),
        holder: Some(FOUNDER.to_vec()),
    };
    let voted = programs_contract::Namespace {
        name: "labs".into(),
        holder: None,
    };
    let (store, code) = founded(vec![founder, voted]);
    let identity = identified(&store);
    assert_eq!(
        holder_of_namespace(&store, "lab"),
        Some(Holder::Key(FOUNDER.to_vec()))
    );
    assert_eq!(holder_of_namespace(&store, "labs"), Some(Holder::Vote));
    assert_eq!(
        refused(&store, by(ADA), set("lab/game", code)),
        code::UNAUTHORIZED
    );
    let account = created(&identity, &FOUNDER);
    run(&store, by(account), set("lab/game", code)).unwrap();
    assert_eq!(
        refused(&store, by(account), set("labs/game", code)),
        code::UNAUTHORIZED
    );
}

#[test]
fn a_founder_who_replaces_their_first_key_still_holds_what_was_given_to_it() {
    let lab = programs_contract::Namespace {
        name: "lab".into(),
        holder: Some(FOUNDER.to_vec()),
    };
    let (store, code) = founded(vec![lab]);
    let identity = identified(&store);
    identity.borrow_mut().verifier = Some(Box::new(|_, _, namespace, message, signature| {
        signature == [namespace, message].concat()
    }));
    let founder = created(&identity, &FOUNDER);
    let consent = identity::Admission {
        network: MockHost::env(identity::PROGRAM).chain_id,
        scheme: Scheme::Ed25519,
        key: LAPTOP.to_vec(),
        generation: 0,
        account: founder,
        expires_at: u64::MAX,
    };
    let add = identity::Op::AddKey {
        scheme: Scheme::Ed25519,
        label: None,
        consent: identity::Consent {
            account: founder,
            key: FOUNDER.to_vec(),
            expires_at: u64::MAX,
            proof: [identity::CONSENT_NAMESPACE, &consent.preimage()].concat(),
        },
    };
    let laptop = MockHost::env(identity::PROGRAM).signed(LAPTOP.to_vec(), None);
    identity::Identity::execute(&identity.exec(laptop), add).unwrap();
    let drop = identity::Op::RemoveKey {
        account: founder,
        key: FOUNDER.to_vec(),
    };
    let own = MockHost::env(identity::PROGRAM).signed(FOUNDER.to_vec(), Some(founder));
    identity::Identity::execute(&identity.exec(own), drop).unwrap();
    assert_eq!(
        holder_of_namespace(&store, "lab"),
        Some(Holder::Account(founder))
    );
    run(&store, by(founder), set("lab/game", code)).unwrap();
    let stranger = created(&identity, &FOUNDER);
    assert_ne!(stranger, founder);
    assert_eq!(
        refused(&store, by(stranger), set("lab/other", code)),
        code::UNAUTHORIZED
    );
    assert_eq!(
        refused(&store, by(stranger), hand("lab", Holder::Account(stranger))),
        code::UNAUTHORIZED
    );
}

#[test]
fn a_rename_lands_under_a_held_namespace_only_by_its_holder() {
    let (store, code) = founded(Vec::new());
    run(&store, vote(), hand("lab", Holder::Accounts(vec![ADA]))).unwrap();
    run(&store, by(BEN), set("ben/game", code)).unwrap();
    let rename = |to: &str| Op::ScheduleOverIn {
        blocks: NOTICE + 1,
        change: Change::Rename {
            from: "ben/game".into(),
            to: to.into(),
        },
        expected: Some(code),
    };
    assert_eq!(
        refused(&store, by(BEN), rename("lab/game")),
        code::UNAUTHORIZED
    );
    run(&store, by(BEN), rename("ben/play")).unwrap();
}
