//! What identity announces: a person's account once, as it is made, with an invite or without, and
//! no other account and no account refused; each key that comes to one there is; each account that stops or
//! acts again, as its own standing moves and only then; each that another account comes to manage; and
//! each key that leaves an account whose devices' shared keys it could open.
use ::program::implements::Called;
use scheduler_role::When;
use subscriptions_trait::{Announced, Op as Announcing};

use super::groups::{CHAT, Pair, two_devices};
use super::invites::{INVITE, used_by};
use super::*;
use crate::{
    HANDED_OVER_KIND, HandedOver, KEY_CAME_KIND, KEY_GONE_KIND, KeyCame, OPENERS_LEFT_KIND,
    OpenersLeft, StandingMoved, USER_CREATED_KIND, UserCreated,
};

const LISTENER: &str = "acme/subscriptions";
const CROSSPOND: &str = "crosspond";
const HALO: &str = "halo";

pub(super) fn with_a_listener(env: Env) -> Env {
    let roles = MockHost::roles_with(subscriptions_trait::NAME, LISTENER);
    let roles = MockHost::roles_and(roles, abi::role::CROSSPOND, CROSSPOND);
    Env { roles, ..env }
}

pub(super) fn heard(store: &MockHost, env: Env, op: Op) -> Vec<Announced> {
    Identity::execute(&store.exec(with_a_listener(env)), op).unwrap();
    store.take_output();
    announced(store)
}

pub(super) fn announced(store: &MockHost) -> Vec<Announced> {
    let sent = store.take_emissions().into_iter();
    let apart = sent.filter(|message| message.target == MockHost::role(abi::role::SCHEDULER));
    let read = apart.map(|message| {
        assert!(message.reply, "the scheduler's refusal undoes no account");
        let scheduler_role::Op::Book {
            when: When::Height(height),
            target,
            payload,
            ..
        } = abi::decode(&message.payload).unwrap()
        else {
            panic!("identity only schedules");
        };
        assert_eq!((height, target.as_str()), (8, LISTENER));
        match Called::opened::<Announcing, _>(&payload) {
            Some(Announcing::Announce { announced, .. }) => announced,
            other => panic!("identity only announces: {other:?}"),
        }
    });
    read.collect()
}

fn creating(name: &str) -> Op {
    Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    }
}

fn a_person_came(number: u64, name: &str) -> Announced {
    Announced {
        addresses: vec![format!("identity/{number}")],
        kind: USER_CREATED_KIND.into(),
        by: None,
        text: format!("{name} joined the workspace"),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&UserCreated { account: number }),
    }
}

#[test]
fn a_persons_account_is_announced_once_as_it_is_made() {
    let store = memory();
    let alice = heard(&store, signed(&store, ALICE), creating("Alice"));
    assert_eq!(alice, [a_person_came(1, "Alice")]);
    let again = with_a_listener(signed(&store, ALICE));
    refused(&store, &again, creating("Alice again"));
    assert_eq!(announced(&store), []);
}

#[test]
fn a_person_who_comes_by_an_invite_is_announced_like_any_other() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let invite = Op::Invite {
        key: INVITE.to_vec(),
    };
    assert_eq!(heard(&store, signed(&store, ALICE), invite), []);
    let invited = Op::CreateInvited {
        name: "Bob".into(),
        scheme: Scheme::Ed25519,
        invite: INVITE.to_vec(),
        proof: used_by(BOB),
    };
    let bob = heard(&store, signed(&store, BOB), invited);
    assert_eq!(bob, [a_person_came(2, "Bob")]);
}

#[test]
fn an_agent_a_program_a_node_and_a_foreign_user_are_not_announced() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let registered = with_a_listener(root());
    for program in [CROSSPOND, HALO] {
        let ask = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let ctx = store.exec(registered.clone());
        Identity::kernel(&ctx, abi::kernel::Ask::Identity(ask)).unwrap();
    }
    assert_eq!(announced(&store), [], "a program's own account");
    let agent = Op::CreateAgent { name: "bot".into() };
    assert_eq!(heard(&store, signed(&store, ALICE), agent), []);
    super::foreign::links_are_named(&store);
    let foreign = Op::Foreign {
        link: 1,
        account: 4,
        name: "Zoe".into(),
    };
    assert_eq!(heard(&store, from_program(&store, CROSSPOND), foreign), []);
    let node = Op::NodeAccount {
        key: vec![0x35; 32],
        active: true,
    };
    assert_eq!(heard(&store, from_program(&store, HALO), node), []);
}

#[test]
fn a_key_that_comes_to_an_account_is_announced_there_and_one_it_has_already_is_not() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let joins = || consented_by(ALICE, alice, SECOND, 0);
    let told = heard(&store, signed(&store, SECOND), joins());
    let came = Announced {
        kind: KEY_CAME_KIND.into(),
        text: "A key came to Alice".into(),
        event: abi::encode(&KeyCame { account: alice }),
        ..a_person_came(alice, "Alice")
    };
    assert_eq!(told, std::slice::from_ref(&came));
    assert_eq!(get(&store, alice).keys().len(), 2);
    assert_eq!(heard(&store, signed(&store, SECOND), joins()), []);
    let guard = || super::guards::guard(alice, b"alice-face-key");
    let by_her = Announced {
        by: Some(alice),
        ..came
    };
    assert_eq!(heard(&store, signed(&store, ALICE), guard()), [by_her]);
}

#[test]
fn an_account_is_made_all_the_same_where_nobody_hears() {
    let store = memory();
    assert_eq!(create(&store, ALICE, "Alice"), 1);
    assert_eq!(announced(&store), []);
}

fn stands(store: &MockHost, by: &[u8], op: Op) -> Vec<(u64, Standing, Option<u64>, String)> {
    let told = heard(store, signed(store, by), op).into_iter();
    let read = told.map(|told| {
        let moved: StandingMoved = abi::decode(&told.event).unwrap();
        assert_eq!(told.kind, moved.now.kind());
        assert_eq!(told.addresses, [format!("identity/{}", moved.account)]);
        (moved.account, moved.now, told.by, told.text)
    });
    read.collect()
}

#[test]
fn an_account_that_stops_acts_again_or_is_revoked_is_announced_as_it_moves_and_only_then() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    let moved = |now, text: &str| vec![(agent, now, Some(alice), text.to_owned())];
    let suspend = || Op::Suspend { account: agent };
    let resume = || Op::Resume { account: agent };
    let revoke = || Op::Revoke { account: agent };
    let suspended = moved(Standing::Suspended, "Scout was suspended");
    assert_eq!(stands(&store, ALICE, suspend()), suspended);
    assert_eq!(stands(&store, ALICE, suspend()), []);
    let resumed = moved(Standing::Active, "Scout acts again");
    assert_eq!(stands(&store, ALICE, resume()), resumed);
    let revoked = moved(Standing::Revoked, "Scout was revoked");
    assert_eq!(stands(&store, ALICE, revoke()), revoked);
    assert_eq!(stands(&store, ALICE, revoke()), []);
}

#[test]
fn an_account_another_comes_to_manage_is_announced_as_it_moves_and_only_then() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let agent = create_agent(&store, ALICE, "Scout");
    let hand = |manager| Op::SetManager {
        account: agent,
        manager,
    };
    let goes = |by: &[u8], manager| {
        let told = heard(&store, signed(&store, by), hand(manager)).into_iter();
        let read = told.map(|told| {
            assert_eq!(told.kind, HANDED_OVER_KIND);
            assert_eq!(told.addresses, [format!("identity/{agent}")]);
            let moved: HandedOver = abi::decode(&told.event).unwrap();
            (moved.account, moved.manager, told.by, told.text)
        });
        read.collect::<Vec<_>>()
    };
    assert_eq!(goes(ALICE, alice), [], "it had that manager already");
    let to_bob = (agent, bob, Some(alice), "Bob manages Scout now".to_owned());
    assert_eq!(goes(ALICE, bob), [to_bob]);
    let to_itself = (
        agent,
        agent,
        Some(bob),
        "Scout manages itself now".to_owned(),
    );
    assert_eq!(goes(BOB, agent), [to_itself]);
}

#[test]
fn a_manager_of_a_linked_network_is_announced_by_its_networks_name_too() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    let afar = super::foreign::issue(&store, 1, 18, "Alice");
    let hand = Op::SetManager {
        account: agent,
        manager: afar,
    };
    let told = heard(&store, signed(&store, ALICE), hand);
    let said: Vec<&str> = told.iter().map(|told| told.text.as_str()).collect();
    assert_eq!(said, ["there/Alice manages Scout now"]);
}

#[test]
fn accounts_revoked_together_are_each_announced_once() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let agents = ["Scout", "Clerk"].map(|name| create_agent(&store, ALICE, name));
    let accounts = [agents, agents].concat();
    let told = stands(&store, ALICE, Op::RevokeMany { accounts });
    let told: Vec<_> = told
        .into_iter()
        .map(|(account, now, by, _)| (account, now, by))
        .collect();
    let each = agents.map(|agent| (agent, Standing::Revoked, Some(alice)));
    assert_eq!(told, each);
}

#[test]
fn a_key_that_could_open_what_the_devices_share_is_announced_as_it_leaves_and_no_other() {
    let Pair { store, alice, .. } = two_devices();
    let joins = consented_by(ALICE, alice, SPARE, 0);
    run(&store, &signed_at(&store, SPARE, 150).unwrap(), joins).unwrap();
    let removal = |key: &[u8]| Op::RemoveKey {
        account: alice,
        key: key.to_vec(),
    };
    let openers = |key: &[u8]| {
        let mut told = heard(&store, signed(&store, ALICE), removal(key));
        told.retain(|told| told.kind != KEY_GONE_KIND);
        told
    };
    assert_eq!(openers(SPARE), []);

    let told = openers(SECOND);
    let [told] = told.as_slice() else {
        panic!("one key left: {told:?}");
    };
    assert_eq!(told.addresses, [format!("identity/{alice}")]);
    assert_eq!(
        (told.kind.as_str(), told.by),
        (OPENERS_LEFT_KIND, Some(alice))
    );
    let left = OpenersLeft {
        account: alice,
        height: 7,
        programs: vec![(CHAT.into(), 0)],
    };
    assert_eq!(abi::decode::<OpenersLeft>(&told.event).unwrap(), left);
}
