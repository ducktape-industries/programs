//! What identity announces: a person's account once, as it is made, with an invite or without, and
//! no other account, no other key and no account refused.
use subscriptions_contract::Announced;

use super::invites::{INVITE, used_by};
use super::*;
use crate::{USER_CREATED_KIND, UserCreated};

const LISTENER: &str = "acme/subscriptions";
const CROSSPOND: &str = "crosspond";
const HALO: &str = "halo";

fn with_a_listener(env: Env) -> Env {
    let roles = MockHost::roles_with(subscriptions_contract::ROLE, LISTENER);
    let roles = MockHost::roles_and(roles, abi::role::CROSSPOND, CROSSPOND);
    Env { roles, ..env }
}

fn heard(store: &MockHost, env: Env, op: Op) -> Vec<Announced> {
    Identity::execute(&store.exec(with_a_listener(env)), op).unwrap();
    store.take_output();
    announced(store)
}

fn announced(store: &MockHost) -> Vec<Announced> {
    let sent = store.take_emissions().into_iter();
    let apart = sent.filter(|message| message.target == MockHost::role(abi::role::SCHEDULER));
    let read = apart.map(|message| {
        assert!(message.reply, "the scheduler's refusal undoes no account");
        let scheduler_contract::Op::Schedule {
            height,
            target,
            payload,
        } = abi::decode(&message.payload).unwrap()
        else {
            panic!("identity only schedules");
        };
        assert_eq!((height, target.as_str()), (8, LISTENER));
        match abi::decode(&payload).unwrap() {
            subscriptions_contract::Op::Announce(announced) => announced,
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
        text: format!("{name} joined the network"),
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
fn an_agent_a_program_a_node_a_foreign_user_and_another_key_are_not_announced() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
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
    let second = consented_by(ALICE, alice, SECOND, 0);
    assert_eq!(heard(&store, signed(&store, SECOND), second), []);
    assert_eq!(get(&store, alice).keys().len(), 2);
}

#[test]
fn an_account_is_made_all_the_same_where_nobody_hears() {
    let store = memory();
    assert_eq!(create(&store, ALICE, "Alice"), 1);
    assert_eq!(announced(&store), []);
}
