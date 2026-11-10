use ::program::Env;
use commonware_cryptography::Digestible as _;

use super::*;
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
    let host = MockHost::default();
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
fn at_founding_params_that_are_no_founding_are_refused() {
    let host = MockHost::default();
    let refused = Crosspond::init(&host.exec(env_at(0)), &[1, 2, 3]).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

#[test]
fn at_founding_each_anchored_link_opens_with_no_peer_its_relays_and_its_ports() {
    let host = MockHost::default();
    let founding = Founding {
        epoch_length: Some(64),
        links: vec![anchor()],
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
    let host = MockHost::default();
    let refused = Crosspond::init(&host.exec(env_at(5)), &[]).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    let refused = Crosspond::init(&host.exec(env_at(5)), &[1, 2, 3]).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    Crosspond::init(&host.exec(env_at(5)), &abi::encode(&HERE)).unwrap();
    assert_eq!(home(&host, env_at(5)), Some(HERE));
    assert_eq!(GENESIS.get(&host.query(env_at(5))).unwrap(), None);
}
