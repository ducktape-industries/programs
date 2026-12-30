//! Who sends what a device made: that device itself, in person, for an account that has devices. Anyone
//! else who wrote it would know the secret it brings.
use identity::{Holder, NamedOp, Script};

use super::*;

/// One of each op that brings what a device made, and its name.
fn of_a_device(device: &Device) -> [(&'static str, Op); 5] {
    let commit = Op::Commit {
        commit: b"a commit".to_vec(),
        welcome: None,
        key: same(1),
    };
    let found = Op::Found {
        generation: 1,
        key: next(2, Some(1)),
    };
    let seal = Op::Seal {
        version: 1,
        under: Under::Epoch {
            generation: 0,
            epoch: 1,
        },
        sealed: secret(1),
    };
    let to_words = Op::SealToWords {
        words: PAPER.to_vec(),
        version: 1,
        sealed: secret(1),
    };
    [
        ("offer", offer(device)),
        ("found", found),
        ("commit", commit),
        ("seal", seal),
        ("seal_to_words", to_words),
    ]
}

#[test]
fn nobody_sends_what_a_device_made_as_somebody_else_also_not_an_agent_she_let() {
    let world = world();
    let (laptop, _phone) = world.laptop_and_phone();
    let create = identity::Op::CreateAgent {
        name: "Helper".into(),
    };
    let agent: AccountNumber = abi::decode(&world.signs(LAPTOP, &create)).unwrap();
    let runs_in_harness = identity::Op::SetScript {
        account: agent,
        script: Some(Script {
            calls: HARNESS.into(),
            config: String::new(),
        }),
    };
    world.signs(LAPTOP, &runs_in_harness);
    let ops = of_a_device(&laptop);
    let entrusted = identity::Op::Entrust {
        to: Holder::Account(agent),
        managed_by: Some(world.alice),
        ops: ops
            .iter()
            .map(|(op, _)| NamedOp {
                program: PROGRAM.into(),
                op: (*op).into(),
            })
            .collect(),
    };
    world.signs(LAPTOP, &entrusted);
    let before = world.group();
    for (named, op) in ops {
        let as_alice = identity::Op::ActFor {
            account: world.alice,
            program: PROGRAM.into(),
            op: abi::encode(&op),
        };
        let sent = (world.chain).submit_acting(HARNESS, agent, identity::PROGRAM, &as_alice);
        let refused = sent.unwrap_err();
        assert!(
            refused.message.contains("in person"),
            "{named}: {}",
            refused.message
        );
    }
    assert_eq!(world.group(), before);
}

#[test]
fn a_device_that_offered_nothing_or_has_no_leaf_brings_nothing() {
    let world = world();
    let (_laptop, _phone) = world.laptop_and_phone();
    world.joins(TABLET);
    let tablet = with_an_app(world.alice, TABLET);
    let [_, found, commit, seal, to_words] = of_a_device(&tablet).map(|(_, op)| op);
    world.refuses(TABLET, &found, "Offer it first");
    world.refuses(TABLET, &commit, "Offer it first");
    world.sends(TABLET, &offer(&tablet)).unwrap();
    world.refuses(TABLET, &seal, "another device adds it");
    world.refuses(TABLET, &to_words, "another device adds it");
}

#[test]
fn a_computer_and_a_program_have_no_devices_to_share_a_key_among() {
    let world = world();
    let gets_an_account = identity::Op::NodeAccount {
        key: COMPUTER.to_vec(),
        active: true,
    };
    let halo = Origin::Program(MockHost::role(abi::role::HALO));
    (world.chain)
        .submit(halo, identity::PROGRAM, &gets_an_account)
        .unwrap();
    let computer = with_an_app(world.alice, COMPUTER);
    world.refuses(COMPUTER, &offer(&computer), "no devices to share a key");
    let by_a_program = Origin::Program(LISTENER.into());
    let sent = (world.chain).submit(by_a_program, PROGRAM, &offer(&computer));
    assert!(sent.is_err());
}

#[test]
fn a_package_of_another_account_or_another_mls_key_is_no_offer() {
    let world = world();
    let for_bob = with_an_app(world.bob, LAPTOP);
    world.refuses(LAPTOP, &offer(&for_bob), "this network and account");
    let (one, other) = (
        with_an_app(world.alice, LAPTOP),
        with_an_app(world.alice, LAPTOP),
    );
    let two_keys = Op::Offer {
        last_resort: bytes(&one.last_resort),
        key_packages: vec![bytes(&other.one_time)],
    };
    world.refuses(LAPTOP, &two_keys, "not the MLS key this device published");
    assert_eq!(world.group().devices, []);
}

#[test]
fn a_query_asks_of_so_many_at_most() {
    let world = world();
    let accounts = vec![world.alice; MOST_ASKED];
    let Reply::Keys(keys) = world.ask(Query::Keys { accounts }) else {
        panic!("Keys answers keys");
    };
    assert_eq!(keys.len(), MOST_ASKED);
    let too_many = [
        Query::Keys {
            accounts: vec![world.alice; MOST_ASKED + 1],
        },
        Query::Stand {
            keys: vec![(world.alice, 1); MOST_ASKED + 1],
        },
        Query::Packages {
            devices: vec![LAPTOP.to_vec(); MOST_ASKED + 1],
        },
    ];
    for asked in too_many {
        let refused = world.chain.query::<Query, Reply>(PROGRAM, &asked);
        assert!(refused.unwrap_err().message.contains("100 at most"));
    }
}
