use ::program::{Program, Scheme, code};
use abi::carrier;

use super::{
    ALICE, BOB, SECOND, create, get, memory, proof, query, refused, run, signed, signed_at,
};
use crate::{
    Admission, CONSENT_NAMESPACE, Consent, INVITE_NAMESPACE, Identity, InviteUse, Op, PageRequest,
    Query, Reply,
};

pub(super) const INVITE: [u8; 32] = [9; 32];

fn maker(store: &::program::MockHost, key: &[u8]) -> Reply {
    query(store, Query::Invite { key: key.to_vec() })
}

pub(super) fn used_by(key: &[u8]) -> Vec<u8> {
    let bound = InviteUse {
        network: b"net".to_vec(),
        scheme: Scheme::Ed25519,
        key: key.to_vec(),
    };
    proof(INVITE_NAMESPACE, &bound.preimage())
}

fn made_by(store: &::program::MockHost, maker: u64) -> Vec<Vec<u8>> {
    let asked = Query::Invites {
        maker,
        page: PageRequest::first(20),
    };
    match query(store, asked) {
        Reply::Invites(page) => page.items,
        other => panic!("Invites answers a page of keys, not {other:?}"),
    }
}

fn invited(store: &::program::MockHost, key: &[u8]) -> carrier::Answer {
    let asked = carrier::Read::Identity(carrier::identity::Read::Invite(key.to_vec()));
    let ctx = store.query(super::env(::program::Origin::Root, None, 100));
    Identity::read(&ctx, asked).unwrap()
}

#[test]
fn an_account_makes_an_invite_that_stands_until_its_maker_withdraws_it() {
    let store = memory();
    create(&store, ALICE, "Alice");
    create(&store, BOB, "Bob");
    let make = || Op::Invite {
        key: INVITE.to_vec(),
    };
    let short = Op::Invite { key: vec![9; 31] };
    assert_eq!(
        refused(&store, &signed(&store, ALICE), short).code,
        code::INVALID_INPUT
    );
    run(&store, &signed(&store, ALICE), make()).unwrap();
    assert_eq!(maker(&store, &INVITE), Reply::Number(Some(1)));
    let answer = carrier::Answer::Identity(carrier::identity::Answer::Invited(Some(1)));
    assert_eq!(invited(&store, &INVITE), answer);
    assert_eq!(
        refused(&store, &signed(&store, BOB), make()).code,
        code::ALREADY_EXISTS
    );
    let withdraw = || Op::WithdrawInvite {
        key: INVITE.to_vec(),
    };
    assert_eq!(
        refused(&store, &signed(&store, BOB), withdraw()).code,
        code::UNAUTHORIZED
    );
    run(&store, &signed(&store, ALICE), withdraw()).unwrap();
    assert_eq!(maker(&store, &INVITE), Reply::Number(None));
    let none = carrier::Answer::Identity(carrier::identity::Answer::Invited(None));
    assert_eq!(invited(&store, &INVITE), none);
    assert_eq!(
        refused(&store, &signed(&store, ALICE), withdraw()).code,
        code::NOT_FOUND
    );
}

#[test]
fn an_invited_device_creates_its_account_once_and_the_invite_is_gone() {
    let store = memory();
    create(&store, ALICE, "Alice");
    run(
        &store,
        &signed(&store, ALICE),
        Op::Invite {
            key: INVITE.to_vec(),
        },
    )
    .unwrap();
    let create_invited = |proof: Vec<u8>| Op::CreateInvited {
        name: "Bob".into(),
        scheme: Scheme::Ed25519,
        invite: INVITE.to_vec(),
        proof,
    };
    let burnt = refused(
        &store,
        &signed(&store, SECOND),
        create_invited(used_by(BOB)),
    );
    assert_eq!(burnt.code, code::UNAUTHORIZED);
    let unproven = refused(&store, &signed(&store, SECOND), create_invited(Vec::new()));
    assert_eq!(unproven.code, code::UNAUTHORIZED);
    assert_eq!(maker(&store, &INVITE), Reply::Number(Some(1)));
    assert_eq!(
        run(&store, &signed(&store, BOB), create_invited(used_by(BOB))).unwrap(),
        2
    );
    assert_eq!(get(&store, 2).card.name, "Bob");
    assert_eq!(maker(&store, &INVITE), Reply::Number(None));
    assert_eq!(made_by(&store, 1), Vec::<Vec<u8>>::new());
    let again = refused(
        &store,
        &signed(&store, SECOND),
        create_invited(used_by(SECOND)),
    );
    assert_eq!(again.code, code::NOT_FOUND);
}

#[test]
fn an_invite_lets_nobody_in_while_the_network_stops_whoever_made_it() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    super::operators::seat_owners(&store, alice);
    let made = Op::Invite {
        key: INVITE.to_vec(),
    };
    run(&store, &signed(&store, BOB), made).unwrap();
    let operator = signed(&store, ALICE);
    let joins = || Op::CreateInvited {
        name: "Carol".into(),
        scheme: Scheme::Ed25519,
        invite: INVITE.to_vec(),
        proof: used_by(SECOND),
    };

    run(&store, &operator, Op::Suspend { account: bob }).unwrap();
    assert_eq!(maker(&store, &INVITE), Reply::Number(None));
    let none = carrier::Answer::Identity(carrier::identity::Answer::Invited(None));
    assert_eq!(invited(&store, &INVITE), none);
    let turned_down = refused(&store, &signed(&store, SECOND), joins());
    assert_eq!(turned_down.code, code::UNAUTHORIZED);

    run(&store, &operator, Op::Resume { account: bob }).unwrap();
    assert_eq!(maker(&store, &INVITE), Reply::Number(Some(bob)));
    run(&store, &signed(&store, SECOND), joins()).unwrap();
    assert_eq!(maker(&store, &INVITE), Reply::Number(None));
}

#[test]
fn an_invited_device_joins_an_account_by_consent_and_uses_the_invite_up() {
    let store = memory();
    create(&store, ALICE, "Alice");
    run(
        &store,
        &signed(&store, ALICE),
        Op::Invite {
            key: INVITE.to_vec(),
        },
    )
    .unwrap();
    let admission = Admission {
        network: b"net".to_vec(),
        scheme: Scheme::Ed25519,
        key: SECOND.to_vec(),
        generation: 0,
        account: 1,
        expires_at: 200,
    };
    let add = || Op::AddKeyInvited {
        scheme: Scheme::Ed25519,
        label: Some("phone".into()),
        consent: Consent {
            key: ALICE.to_vec(),
            account: 1,
            expires_at: 200,
            proof: proof(CONSENT_NAMESPACE, &admission.preimage()),
        },
        invite: INVITE.to_vec(),
        proof: used_by(SECOND),
    };
    let second = signed_at(&store, SECOND, 150).unwrap();
    run(&store, &second, add()).unwrap();
    assert!(get(&store, 1).holds(SECOND));
    assert_eq!(maker(&store, &INVITE), Reply::Number(None));
    assert_eq!(refused(&store, &second, add()).code, code::NOT_FOUND);
}

#[test]
fn a_maker_lists_the_invites_that_still_stand_and_withdraws_one_by_its_key() {
    let store = memory();
    create(&store, ALICE, "Alice");
    create(&store, BOB, "Bob");
    let other = [8u8; 32];
    for key in [INVITE, other] {
        let make = Op::Invite { key: key.to_vec() };
        run(&store, &signed(&store, ALICE), make).unwrap();
    }
    let mut listed = made_by(&store, 1);
    listed.sort();
    assert_eq!(listed, vec![other.to_vec(), INVITE.to_vec()]);
    assert_eq!(made_by(&store, 2), Vec::<Vec<u8>>::new());
    let withdraw = Op::WithdrawInvite {
        key: other.to_vec(),
    };
    run(&store, &signed(&store, ALICE), withdraw).unwrap();
    assert_eq!(made_by(&store, 1), vec![INVITE.to_vec()]);
}
