use ::program::Env;
use commonware_cryptography::Digestible as _;

use super::*;
use crate::queries::{genesis, offered};
use crate::rules::{closing::close, open_offered};
use crate::state::{GENESIS, HOME, LINKS, OPENED, PORTS, RELAYS};

const FOUNDED: u64 = 1_700_000_000_000;

fn env_at(height: u64) -> Env {
    Env {
        height,
        time: FOUNDED,
        chain_id: b"sealpond".to_vec(),
        ..MockHost::env(PROGRAM).root()
    }
}

fn home(host: &MockHost, env: Env) -> Option<NetworkId> {
    HOME.get(&host.query(env)).unwrap()
}

fn anchor() -> Anchor {
    Anchor {
        network: THERE,
        name: "duckpond".into(),
        epoch_length: 64,
        epoch: 3,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: seat_keys(&[1, 2, 3]),
        relays: vec![Relay {
            key: vec![7; 32],
            at: "halo.duckpond.example:9100".into(),
        }],
        ports: vec!["chat".into()],
    }
}

#[test]
fn at_founding_crosspond_takes_its_networks_genesis_digest_as_its_id_and_keeps_its_name_and_time() {
    let host = alone();
    Crosspond::init(&host.exec(env_at(0)), &[]).unwrap();
    let genesis = Block::genesis(b"sealpond", FOUNDED).digest();
    assert_eq!(home(&host, env_at(0)), Some(genesis.0));
    let kept = GENESIS.get(&host.query(env_at(0))).unwrap();
    let expected = crate::Genesis {
        name: "sealpond".into(),
        time: FOUNDED,
        epoch_length: None,
    };
    assert_eq!(kept, Some(expected));
}

#[test]
fn crosspond_opens_its_relay_lane_as_it_starts_and_leaves_one_already_open() {
    let host = alone();
    Crosspond::init(&host.exec(env_at(0)), &[]).unwrap();
    let asked: Vec<halo::Op> = (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == halo::PROGRAM)
        .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
        .collect();
    let open = halo::Op::Open {
        name: crosspond_contract::RELAY_LANE.into(),
        cap: halo::Class::Client,
    };
    assert_eq!(asked, vec![open]);
    let chain = chain();
    assert_eq!(rig::lanes(&chain).len(), 1);
    chain.init(PROGRAM, &HERE).unwrap();
    assert_eq!(rig::lanes(&chain).len(), 1);
}

#[test]
fn the_genesis_query_answers_the_name_time_and_epoch_length_founding_kept() {
    let host = alone();
    let ctx = host.query(env_at(0));
    assert_eq!(genesis(&ctx).unwrap(), None);
    let founding = Founding {
        epoch_length: Some(64),
        links: Vec::new(),
        offered: Vec::new(),
    };
    Crosspond::init(&host.exec(env_at(0)), &abi::encode(&founding)).unwrap();
    let expected = crate::Genesis {
        name: "sealpond".into(),
        time: FOUNDED,
        epoch_length: Some(64),
    };
    assert_eq!(genesis(&host.query(env_at(0))).unwrap(), Some(expected));
}

#[test]
fn at_founding_params_that_are_no_founding_are_refused() {
    let host = alone();
    let refused = Crosspond::init(&host.exec(env_at(0)), &[1, 2, 3]).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

#[test]
fn at_founding_each_anchored_link_opens_with_no_peer_its_relays_and_its_ports() {
    let host = alone();
    let founding = Founding {
        epoch_length: Some(64),
        links: vec![anchor()],
        offered: Vec::new(),
    };
    Crosspond::init(&host.exec(env_at(0)), &abi::encode(&founding)).unwrap();
    let ctx = host.query(env_at(0));
    let kept = GENESIS
        .get(&ctx)
        .unwrap()
        .expect("founding kept its genesis");
    assert_eq!(kept.epoch_length, Some(64));
    let row = LINKS
        .get(&ctx, &1)
        .unwrap()
        .expect("founding opened link 1");
    assert_eq!((row.network, row.peer), (THERE, None));
    assert_eq!(row.name, "duckpond");
    assert_eq!(row.trusted.epoch, 3);
    let opened = OPENED.get(&ctx, &1).unwrap().expect("link 1 is opened");
    assert_eq!((opened.network, opened.peer), (THERE, None));
    assert_eq!(RELAYS.get(&ctx, &1).unwrap(), Some(anchor().relays));
    assert_eq!(PORTS.get(&ctx, &"chat".to_owned()).unwrap(), Some(vec![1]));
}

#[test]
fn published_after_founding_crosspond_takes_its_id_from_its_params() {
    let host = alone();
    let refused = Crosspond::init(&host.exec(env_at(5)), &[]).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    let refused = Crosspond::init(&host.exec(env_at(5)), &[1, 2, 3]).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    Crosspond::init(&host.exec(env_at(5)), &abi::encode(&HERE)).unwrap();
    assert_eq!(home(&host, env_at(5)), Some(HERE));
    assert_eq!(GENESIS.get(&host.query(env_at(5))).unwrap(), None);
}

fn founded_offering(host: &MockHost) {
    let founding = Founding {
        epoch_length: Some(64),
        links: Vec::new(),
        offered: vec![anchor()],
    };
    Crosspond::init(&host.exec(env_at(0)), &abi::encode(&founding)).unwrap();
    let holder = crate::Holder::Accounts(vec![ALICE]);
    crate::state::HOLDER.put(&host.exec(env_at(0)), &holder);
}

fn held_at(height: u64) -> Env {
    Env {
        sender: Some(::program::Principal::Account(ALICE)),
        ..env_at(height)
    }
}

#[test]
fn at_founding_an_offered_link_is_kept_and_opens_nothing() {
    let host = alone();
    founded_offering(&host);
    let ctx = host.query(env_at(0));
    assert_eq!(LINKS.get(&ctx, &1).unwrap(), None);
    assert_eq!(PORTS.get(&ctx, &"chat".to_owned()).unwrap(), None);
    assert_eq!(offered(&ctx, None, None).unwrap(), (vec![anchor()], None));
}

#[test]
fn link_opens_an_offered_link_as_founding_opens_an_anchored_one_and_not_twice_while_open() {
    let host = alone();
    founded_offering(&host);
    open_offered(&host.exec(held_at(5)), THERE).unwrap();
    let ctx = host.query(env_at(5));
    let row = LINKS.get(&ctx, &1).unwrap().expect("link 1 is opened");
    assert_eq!((row.network, row.peer), (THERE, None));
    assert_eq!(row.trusted.epoch, 3);
    assert_eq!(RELAYS.get(&ctx, &1).unwrap(), Some(anchor().relays));
    assert_eq!(PORTS.get(&ctx, &"chat".to_owned()).unwrap(), Some(vec![1]));
    assert_eq!(offered(&ctx, None, None).unwrap(), (vec![anchor()], None));
    let again = open_offered(&host.exec(held_at(6)), THERE).unwrap_err();
    assert_eq!(again.code, code::ALREADY_EXISTS);
    assert_eq!(LINKS.get(&host.query(env_at(6)), &2).unwrap(), None);
}

#[test]
fn after_its_link_closes_an_offered_link_opens_again_as_a_new_link() {
    let host = alone();
    founded_offering(&host);
    open_offered(&host.exec(held_at(5)), THERE).unwrap();
    close(&host.exec(held_at(6)), 1).unwrap();
    open_offered(&host.exec(held_at(7)), THERE).unwrap();
    let ctx = host.query(env_at(7));
    assert!(LINKS.get(&ctx, &1).unwrap().expect("link 1 is kept").closed);
    let row = LINKS.get(&ctx, &2).unwrap().expect("link 2 is opened");
    assert_eq!((row.network, row.closed), (THERE, false));
}

#[test]
fn link_to_a_network_no_offer_names_is_not_found() {
    let host = alone();
    founded_offering(&host);
    let refused = open_offered(&host.exec(held_at(5)), HERE).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
}
