//! Whose cards identity has crosspond bring to linked networks: a card that came to say something
//! else, once for each change.
use ::program::{BlobId, MessageId, Outcome, invalid};
use crosspond_role::Op as Crossing;

use super::*;
use crate::{Being, Change};

const CROSSPOND: &str = "crosspond";

fn linked(env: Env) -> Env {
    let roles = MockHost::roles_with(abi::role::CROSSPOND, CROSSPOND);
    Env { roles, ..env }
}

fn brought(store: &MockHost) -> Vec<u64> {
    store
        .take_emissions()
        .into_iter()
        .filter(|told| told.target == CROSSPOND)
        .map(|told| match abi::decode(&told.payload).unwrap() {
            Crossing::BringCard {
                account,
                after: None,
            } => account,
            other => panic!("identity only has a card brought: {other:?}"),
        })
        .collect()
}

fn by(store: &MockHost, key: &[u8], op: Op) -> u64 {
    let env = linked(signed_at(store, key, 200).unwrap());
    run(store, &env, op).unwrap()
}

fn alice(store: &MockHost) -> u64 {
    let create = Op::Create {
        name: "alice".into(),
        scheme: Scheme::Ed25519,
    };
    run(store, &linked(signed(store, ALICE)), create).unwrap()
}

fn named(account: u64, name: &str) -> Op {
    Op::SetName {
        account,
        name: name.into(),
    }
}

fn picture(store: &MockHost) -> BlobId {
    store
        .exec(root())
        .blob_put(::program::HashKind::Sha256, "picture", b"alice".to_vec())
        .unwrap()
}

#[test]
fn a_new_name_and_a_new_picture_are_each_brought_once() {
    let store = memory();
    let number = alice(&store);
    assert_eq!(brought(&store), [0; 0], "an account made is no change");
    by(&store, ALICE, named(number, "alicia"));
    assert_eq!(brought(&store), [number]);
    let avatar = picture(&store);
    let show = Op::SetProfile {
        account: number,
        avatar: Some(avatar),
        bio: None,
    };
    by(&store, ALICE, show);
    assert_eq!(brought(&store), [number]);
}

#[test]
fn a_name_a_picture_and_a_bio_changed_together_are_brought_once() {
    let store = memory();
    let number = alice(&store);
    let changes = vec![
        Change::Name("alicia".into()),
        Change::Avatar(Some(picture(&store))),
        Change::Bio(Some("hello".into())),
        Change::Status(Some("away".into())),
    ];
    let set = |changes| Op::SetAccount {
        account: number,
        changes,
    };
    by(&store, ALICE, set(changes));
    assert_eq!(brought(&store), [number]);
    by(&store, ALICE, set(vec![Change::Status(None)]));
    assert_eq!(brought(&store), [0; 0], "a status is no part of the card");
}

#[test]
fn a_write_that_leaves_the_card_as_it_was_is_brought_to_no_one() {
    let store = memory();
    let number = alice(&store);
    by(&store, ALICE, named(number, "alice"));
    let bio = Op::SetProfile {
        account: number,
        avatar: None,
        bio: Some("hello".into()),
    };
    by(&store, ALICE, bio);
    assert_eq!(brought(&store), [0; 0]);
}

#[test]
fn an_agent_suspended_is_brought() {
    let store = memory();
    alice(&store);
    let made = Op::CreateAgent { name: "bot".into() };
    let agent = by(&store, ALICE, made);
    assert_eq!(brought(&store), [0; 0]);
    by(&store, ALICE, Op::Suspend { account: agent });
    assert_eq!(brought(&store), [agent]);
}

#[test]
fn an_agent_the_network_suspends_is_brought_and_again_once_it_is_lifted() {
    let store = memory();
    super::operators::seat_owners(&store, alice(&store));
    let bob = create(&store, BOB, "bob");
    let agent = by(&store, BOB, Op::CreateAgent { name: "bot".into() });
    assert_eq!(brought(&store), [0; 0]);
    by(&store, ALICE, Op::Suspend { account: agent });
    assert_eq!(brought(&store), [agent]);
    by(&store, BOB, Op::Suspend { account: agent });
    assert_eq!(brought(&store), [0; 0], "it was told as suspended already");
    by(&store, BOB, Op::Resume { account: agent });
    assert_eq!(brought(&store), [0; 0], "the network's suspension stands");
    by(&store, ALICE, Op::Resume { account: agent });
    assert_eq!(brought(&store), [agent]);
    by(&store, ALICE, Op::Suspend { account: bob });
    assert_eq!(brought(&store), [0; 0], "a person's card tells no standing");
}

#[test]
fn a_resources_account_is_brought_once_its_program_asks_under_another_name() {
    let store = memory();
    account_of(&store, "tidepool/collectives");
    let keeper = linked(from_program(&store, "tidepool/collectives"));
    let asked = |name: &str| {
        let op = Op::ResourceAccount {
            kind: "collective".into(),
            id: "7".into(),
            name: name.into(),
        };
        run(&store, &keeper, op).unwrap()
    };
    let lab = asked("Tidepool Lab");
    asked("Tidepool Lab");
    assert_eq!(brought(&store), [0; 0]);
    asked("Reef Lab");
    assert_eq!(brought(&store), [lab]);
}

#[test]
fn another_networks_card_is_brought_to_no_one() {
    let store = memory();
    super::foreign::links_are_named(&store);
    kernel(
        &store,
        abi::kernel::identity::Ask::RegisterProgram {
            program: CROSSPOND.into(),
        },
    )
    .unwrap();
    for (name, updated_at) in [("mei", 1), ("mei lin", 2)] {
        let card = crate::HomeCard {
            name: name.into(),
            avatar: None,
            updated_at,
            being: Being::Person,
        };
        let op = Op::ForeignCard {
            link: 1,
            account: 9,
            card,
        };
        run(&store, &linked(from_program(&store, CROSSPOND)), op).unwrap();
    }
    assert_eq!(brought(&store), [0; 0]);
}

#[test]
fn a_crosspond_that_refuses_or_none_at_all_undoes_no_change() {
    let store = memory();
    let number = alice(&store);
    let env = signed(&store, ALICE);
    run(&store, &env, named(number, "alicia")).unwrap();
    assert_eq!(brought(&store), [0; 0]);
    assert_eq!(get(&store, number).card.name, "alicia");
    let id = MessageId {
        program: crate::PROGRAM.into(),
        seq: 1,
    };
    let refused = Outcome::Rejected(invalid("crosspond refused it"));
    Identity::reply(&store.exec(root()), &id, &refused).unwrap();
}

#[test]
fn an_account_that_comes_to_be_a_computers_is_brought_as_one() {
    const SEAT: [u8; 32] = [0x41; 32];
    let store = memory();
    super::computers::has_computers(&store, &[SEAT], &[]);
    alice(&store);
    let made = Op::CreateAgent {
        name: "validator".into(),
    };
    let seat = by(&store, ALICE, made);
    by(&store, ALICE, agent_key(seat, &SEAT, 0));
    assert_eq!(brought(&store), [seat]);
}
