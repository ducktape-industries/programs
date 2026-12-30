// Namespaces: who alone makes a new name under one, who holds the names made there, who hands
// one on, and a founding's namespace held by its founder's key.

use ::program::{AccountNumber, Error, Scheme};
use abi::kernel::identity::Founder;

use super::*;
use crate::NOTICE;
use crate::rules::OWNERS;

pub(super) const TIP: u64 = 10;
pub(super) const ADA: AccountNumber = 7;
pub(super) const BEN: AccountNumber = 8;
const FOUNDER: [u8; 32] = [4; 32];
const LAPTOP: [u8; 32] = [5; 32];

pub(super) fn founded(founder: Option<Founder>, namespaces: &[&str]) -> (MockHost, BlobId) {
    let store = MockHost::default();
    let mut genesis = genesis(
        vec![entry("chat", BlobId::Sha256([1; 32]))],
        Vec::new(),
        Vec::new(),
    );
    genesis.founder = founder;
    genesis.params = abi::encode(&crate::Founding {
        namespaces: namespaces.iter().map(|name| (*name).to_owned()).collect(),
    });
    crate::rules::init(&store.exec(env(0, Origin::Root)), genesis).unwrap();
    store.identity(Roster::default());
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

pub(super) fn by(account: AccountNumber) -> Env {
    Env {
        height: TIP + 1,
        ..MockHost::env(crate::PROGRAM)
    }
    .signed([account as u8; 32], Some(account))
}

pub(super) fn vote() -> Env {
    authority(TIP + 1)
}

pub(super) fn set(program: &str, code: BlobId) -> Op {
    Op::ScheduleOverIn {
        blocks: NOTICE,
        change: Change::Set(entry(program, code)),
        expected: None,
    }
}

pub(super) fn hand(namespace: &str, holder: Holder) -> Op {
    Op::OwnNamespace {
        namespace: namespace.into(),
        holder,
    }
}

pub(super) fn run(store: &MockHost, env: Env, op: Op) -> Result<(), Error> {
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
    let (store, code) = founded(None, &[]);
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
    let (store, _) = founded(None, &[]);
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
    let (store, _) = founded(None, &[]);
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
    let founder = Founder {
        scheme: Scheme::Ed25519,
        key: FOUNDER.to_vec(),
    };
    let (store, code) = founded(Some(founder), &["lab"]);
    let identity = identified(&store);
    assert_eq!(
        holder_of_namespace(&store, "lab"),
        Some(Holder::Key(FOUNDER.to_vec()))
    );
    assert_eq!(
        refused(&store, by(ADA), set("lab/game", code)),
        code::UNAUTHORIZED
    );
    let account = created(&identity, &FOUNDER);
    run(&store, by(account), set("lab/game", code)).unwrap();
}

#[test]
fn an_identity_that_answers_nothing_keeps_no_change_of_a_program_from_going_on() {
    let founder = Founder {
        scheme: Scheme::Ed25519,
        key: FOUNDER.to_vec(),
    };
    let (store, code) = founded(Some(founder), &["lab"]);
    let broken = |_: Env, _: &[u8]| Err(Error::new(code::WRONG_STATE, "it answers nothing"));
    let identity = MockHost::role(abi::role::IDENTITY);
    let answers = Box::new(broken);
    store.borrow_mut().siblings.insert(identity, answers);
    run(&store, vote(), set("lab/game", code)).unwrap();
}

#[test]
fn a_founding_with_no_founder_leaves_its_namespaces_to_the_vote() {
    let (store, code) = founded(None, &["lab"]);
    assert_eq!(holder_of_namespace(&store, "lab"), Some(Holder::Vote));
    assert_eq!(
        refused(&store, by(ADA), set("lab/game", code)),
        code::UNAUTHORIZED
    );
}

#[test]
fn a_founding_that_names_a_view_as_a_program_or_as_another_view_is_refused() {
    let view = |name: &str| View {
        name: name.into(),
        view: BlobId::Sha256([2; 32]),
    };
    let chat = || vec![entry("chat", BlobId::Sha256([1; 32]))];
    let twice = [
        genesis(chat(), vec![view("chat")], Vec::new()),
        genesis(chat(), vec![view("map"), view("map")], Vec::new()),
    ];
    for founding in twice {
        let store = MockHost::default();
        let refused =
            store.refused(|| crate::rules::init(&store.exec(env(0, Origin::Root)), founding));
        assert_eq!(refused.code, code::ALREADY_EXISTS);
    }
}

/// A founding that gives its founder's key `lab`, whose founder then replaced that key, before or after an
/// op came to this program, and a stranger who made an account with the old one.
fn replaced(settles: bool) -> (MockHost, BlobId, [AccountNumber; 2]) {
    let key = Founder {
        scheme: Scheme::Ed25519,
        key: FOUNDER.to_vec(),
    };
    let (store, code) = founded(Some(key), &["lab"]);
    let identity = identified(&store);
    identity.borrow_mut().verifier = Some(Box::new(|_, _, namespace, message, signature| {
        signature == [namespace, message].concat()
    }));
    let founder = created(&identity, &FOUNDER);
    if settles {
        run(&store, by(BEN), Op::Fold).unwrap();
    }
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
    let stranger = created(&identity, &FOUNDER);
    assert_ne!(stranger, founder);
    (store, code, [founder, stranger])
}

#[test]
fn a_founder_who_replaces_their_first_key_still_holds_what_was_given_to_it() {
    let (store, code, [founder, stranger]) = replaced(true);
    assert_eq!(
        holder_of_namespace(&store, "lab"),
        Some(Holder::Account(founder))
    );
    run(&store, by(founder), set("lab/game", code)).unwrap();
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
fn a_founders_key_replaced_before_any_op_came_is_nobodys_until_the_vote_hands_on_what_it_held() {
    let (store, code, [founder, stranger]) = replaced(false);
    for account in [founder, stranger] {
        assert_eq!(
            refused(&store, by(account), set("lab/game", code)),
            code::UNAUTHORIZED
        );
    }
    run(&store, vote(), hand("lab", Holder::Account(founder))).unwrap();
    run(&store, by(founder), set("lab/game", code)).unwrap();
}

#[test]
fn a_rename_lands_under_a_held_namespace_only_by_its_holder() {
    let (store, code) = founded(None, &[]);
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
