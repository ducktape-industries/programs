//! push beside the real crosspond: whose phone notices this network's relay takes is what crosspond
//! lets each linked network use here, at the moment the relay asks.
use crosspond::{CertificateKind, Crosspond, Decision};

use super::*;

const CROSSPOND: &str = crosspond::PROGRAM;
const PUSH: &str = "renamed";
const HERE: [u8; 32] = [0x11; 32];
const THERE: [u8; 32] = [0x22; 32];
const OPENED: LinkId = 1;

fn vote(chain: &MockChain, op: &crosspond::Op) -> Vec<u8> {
    let validators = MockHost::role(abi::role::VALIDATORS);
    chain
        .submit(Origin::Program(validators), CROSSPOND, op)
        .unwrap()
}

fn decides(chain: &MockChain, decision: Decision) {
    let network = THERE;
    vote(chain, &crosspond::Op::Decide { network, decision });
}

fn turned_on(chain: &MockChain) {
    let role = ROLE.to_owned();
    decides(
        chain,
        Decision::Take {
            role,
            welcome: None,
        },
    );
}

fn turned_off(chain: &MockChain) {
    let role = ROLE.to_owned();
    decides(chain, Decision::StopTaking { role });
}

fn linked_with_a_network_whose_push_sends_by_its_key() -> MockChain {
    let roles = MockHost::roles_with(abi::role::CROSSPOND, CROSSPOND);
    let mut chain = MockChain::founded(MockHost::roles_and(roles, ROLE, PUSH));
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat_awaiting::<Crosspond>(CROSSPOND);
    chain.seat::<crosspond_rig::halo::Halo>(abi::role::HALO);
    chain.seat_awaiting::<Push>(PUSH);
    chain.register(CROSSPOND, 901);
    chain.init(CROSSPOND, &HERE).unwrap();
    let opened = vote(
        &chain,
        &crosspond::Op::Open {
            network: THERE,
            name: "there".into(),
            epoch_length: 4,
            epoch: 0,
            kind: CertificateKind::Ed25519SimplexFinalize,
            validators: vec![vec![1; 32]],
            peer: Some(9),
        },
    );
    assert_eq!(abi::decode::<LinkId>(&opened).unwrap(), OPENED);
    let rows = chain.host(PUSH).exec(MockHost::env(PUSH));
    PEERS.put(&rows, &OPENED, &KEY);
    chain
}

fn named_to_the_relay(chain: &MockChain) -> Option<Key> {
    let link = Some(OPENED);
    match chain.query(PUSH, &Query::Sender { link }).unwrap() {
        Reply::Authority(named) => named.map(|authority: Authority| authority.key),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_relay_is_named_a_networks_sender_only_while_that_network_may_use_push_here() {
    let chain = linked_with_a_network_whose_push_sends_by_its_key();
    assert_eq!(named_to_the_relay(&chain), None, "nobody let it yet");
    turned_on(&chain);
    assert_eq!(named_to_the_relay(&chain), Some(KEY));
    turned_off(&chain);
    assert_eq!(named_to_the_relay(&chain), None, "its key outlived the yes");
    turned_on(&chain);
    assert_eq!(named_to_the_relay(&chain), Some(KEY));
    vote(&chain, &crosspond::Op::Close { link: OPENED });
    assert_eq!(named_to_the_relay(&chain), None);
}
