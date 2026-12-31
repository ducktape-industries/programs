use ::program::{Program, Scheme, code};
use abi::carrier;

use super::{
    ALICE, BOB, SECOND, create, get, memory, proof, query, refused, run, signed, signed_at,
};
use crate::invites::{BY_KEY_ALONE, UNTIL, UNUSED};
use crate::{
    Admission, CONSENT_NAMESPACE, Consent, INVITE_NAMESPACE, Identity, InviteUse,
    LONGEST_INVITE_MINUTES, Op, PageRequest, Query, Reply, UnusedInvite,
};
use identity_contract::tables::INVITES;

pub(super) const INVITE: [u8; 32] = [9; 32];
/// When `signed` signs, and three days in the same milliseconds.
const NOW: u64 = 100;
pub(super) const THREE_DAYS: u64 = 3 * 24 * 60 * 60 * 1_000;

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
    invited_at(store, NOW, key)
}

fn invited_at(store: &::program::MockHost, time: u64, key: &[u8]) -> carrier::Answer {
    let asked = carrier::Read::Identity(carrier::identity::Read::Invite(key.to_vec()));
    let ctx = store.query(super::env(::program::Origin::Root, None, time));
    Identity::read(&ctx, asked).unwrap()
}

pub(super) fn query_at(store: &::program::MockHost, time: u64, asked: Query) -> Reply {
    let ctx = store.query(super::env(::program::Origin::Root, None, time));
    Identity::query(&ctx, asked).unwrap()
}

fn unused_at(store: &::program::MockHost, time: u64, page: PageRequest) -> Vec<UnusedInvite> {
    match query_at(store, time, Query::UnusedInvites { maker: 1, page }) {
        Reply::UnusedInvites(page) => {
            let read = page.items.iter().map(|invite| invite.read().unwrap());
            read.collect()
        }
        other => panic!("UnusedInvites answers a page of them, not {other:?}"),
    }
}

/// Alice makes an invite for so many minutes, and hears when it ends.
fn made_for(store: &::program::MockHost, key: [u8; 32], minutes: u32) -> UnusedInvite {
    let key = key.to_vec();
    let make = Op::InviteFor {
        key: key.clone(),
        minutes,
    };
    let until = run(store, &signed(store, ALICE), make).unwrap();
    UnusedInvite { key, until }
}

fn comes_in(name: &str, key: &[u8]) -> Op {
    Op::CreateInvited {
        name: name.into(),
        scheme: Scheme::Ed25519,
        invite: INVITE.to_vec(),
        proof: used_by(key),
    }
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

#[test]
fn an_invite_works_for_as_long_as_its_maker_chose_and_three_days_at_most() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let alice = signed(&store, ALICE);
    for minutes in [0, LONGEST_INVITE_MINUTES + 1, u32::MAX] {
        let key = INVITE.to_vec();
        let never = refused(&store, &alice, Op::InviteFor { key, minutes });
        assert_eq!(never.code, code::INVALID_INPUT);
    }
    let hour = made_for(&store, [1; 32], 60);
    assert_eq!(hour.until, NOW + 60 * 60 * 1_000);
    let longest = made_for(&store, [2; 32], LONGEST_INVITE_MINUTES);
    assert_eq!(longest.until, NOW + THREE_DAYS);
    let key = vec![3; 32];
    run(&store, &alice, Op::Invite { key: key.clone() }).unwrap();
    let unsaid = UnusedInvite {
        key,
        until: longest.until,
    };
    let listed = unused_at(&store, NOW, PageRequest::first(20));
    assert_eq!(listed, [longest, unsaid, hour]);
}

#[test]
fn an_invite_that_ran_out_lets_nobody_in_by_any_way_and_says_so() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let until = made_for(&store, INVITE, 60).until;
    let asked = || Query::Invite {
        key: INVITE.to_vec(),
    };
    let stands = |by| carrier::Answer::Identity(carrier::identity::Answer::Invited(by));
    assert_eq!(query_at(&store, until - 1, asked()), Reply::Number(Some(1)));
    assert_eq!(invited_at(&store, until - 1, &INVITE), stands(Some(1)));
    assert_eq!(query_at(&store, until, asked()), Reply::Number(None));
    assert_eq!(invited_at(&store, until, &INVITE), stands(None));

    let late = signed_at(&store, BOB, until).unwrap();
    let consent = Consent {
        key: ALICE.to_vec(),
        account: 1,
        expires_at: until + 100,
        proof: Vec::new(),
    };
    let joins = Op::AddKeyInvited {
        scheme: Scheme::Ed25519,
        label: None,
        consent,
        invite: INVITE.to_vec(),
        proof: used_by(BOB),
    };
    for op in [comes_in("Bob", BOB), joins] {
        let turned_down = refused(&store, &late, op);
        assert_eq!(turned_down.code, code::WRONG_STATE);
        assert!(turned_down.to_string().contains("ran out"));
    }
    let unused_until = || {
        let key = INVITE.to_vec();
        match query_at(&store, until, Query::UnusedInvite { key }) {
            Reply::UnusedInvite(unused) => unused.map(|invite| invite.read().unwrap().until),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        unused_until(),
        Some(until),
        "nobody used it, and that stays known"
    );
    let in_time = signed_at(&store, BOB, until - 1).unwrap();
    run(&store, &in_time, comes_in("Bob", BOB)).unwrap();
    assert_eq!(unused_until(), None);
}

#[test]
fn the_unused_invites_of_an_account_end_at_the_first_that_ran_out() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let [day, hour, two] =
        [24 * 60, 60, 2 * 60].map(|minutes| made_for(&store, [minutes as u8; 32], minutes));
    let all = PageRequest::first(20);
    let listed = unused_at(&store, NOW, all.clone());
    assert_eq!(listed, [day.clone(), two.clone(), hour.clone()]);
    assert_eq!(unused_at(&store, hour.until, all), [day.clone(), two]);

    let page = PageRequest::first(2);
    let asked = |maker| Query::UnusedInvites {
        maker,
        page: page.clone(),
    };
    let next = |time| match query_at(&store, time, asked(1)) {
        Reply::UnusedInvites(page) => (page.items.len(), page.next.is_some()),
        other => panic!("{other:?}"),
    };
    assert_eq!(next(NOW), (2, true));
    assert_eq!(next(day.until - 1), (1, false));
    assert_eq!(next(day.until), (0, false));
    let older = Query::Invites {
        maker: 1,
        page: page.clone(),
    };
    match query_at(&store, day.until - 1, older) {
        Reply::Invites(page) => assert_eq!((page.items, page.next), (vec![day.key], None)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_invite_from_before_they_ended_works_for_three_days_from_the_upgrade_on() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let before = store.exec(signed(&store, ALICE));
    INVITES.put(&before, &INVITE.to_vec(), &1);
    let alone = [BY_KEY_ALONE.as_bytes(), &1u64.to_be_bytes(), &INVITE].concat();
    before.set(alone.clone(), Vec::new());
    let used = made_for(&store, [7; 32], 60);
    assert_eq!(maker(&store, &INVITE), Reply::Number(Some(1)));

    let landed = NOW + THREE_DAYS;
    let upgrading = || store.exec(super::env(::program::Origin::Root, None, landed));
    moves::walked(upgrading, crate::upgrade::MOVES);
    let after = upgrading();
    assert_eq!(after.get(&alone), None);
    let kept = UnusedInvite {
        key: INVITE.to_vec(),
        until: landed + THREE_DAYS,
    };
    assert_eq!(unused_at(&store, landed, PageRequest::first(20)), [kept]);
    assert_eq!(UNTIL.get(&after, &used.key).unwrap(), Some(used.until));
    assert_eq!(UNUSED.all(&after).unwrap().len(), 2);
    run(
        &store,
        &signed_at(&store, BOB, landed + THREE_DAYS - 1).unwrap(),
        comes_in("Bob", BOB),
    )
    .unwrap();
    assert_eq!(UNTIL.get(&upgrading(), &INVITE.to_vec()).unwrap(), None);
}
