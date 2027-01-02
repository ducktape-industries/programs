//! push beside the real crosspond: whose phone notices this network's relay takes is what crosspond
//! lets each linked network use here, at the moment the relay asks; how many of them it takes in a day is
//! what whoever holds the links says, and how many it took is what that relay tells.
use std::collections::BTreeMap;

use crosspond::{CertificateKind, Crosspond, Decision};
use store::{PageRequest, PageResponse};

use super::*;

const CROSSPOND: &str = crosspond::PROGRAM;
const PUSH: &str = "renamed";
const HERE: [u8; 32] = [0x11; 32];
const THERE: [u8; 32] = [0x22; 32];
const OPENED: LinkId = 1;
const RELAY: Key = [5; 32];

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

fn by_the_vote() -> Origin {
    Origin::Program(MockHost::role(abi::role::VALIDATORS))
}

fn limits(chain: &MockChain, by: Origin, a_day: Option<u64>) -> Result<Vec<u8>, Error> {
    let network = None;
    chain.submit(by, PUSH, &Op::SetLimit { a_day, network })
}

fn limits_one(chain: &MockChain, network: NetworkId, a_day: Option<u64>) -> Result<Vec<u8>, Error> {
    let network = Some(network);
    chain.submit(by_the_vote(), PUSH, &Op::SetLimit { a_day, network })
}

fn limits_that_stand(chain: &MockChain) -> Limits {
    match chain.query(PUSH, &Query::Limits).unwrap() {
        Reply::Limits(said) => Open::<Limits>::read(&said).unwrap(),
        other => panic!("{other:?}"),
    }
}

fn whose_relay_runs_here() -> MockChain {
    let chain = linked_with_a_network_whose_push_sends_by_its_key();
    turned_on(&chain);
    let rows = chain.host(PUSH).exec(MockHost::env(PUSH));
    let route = Routed {
        link: None,
        key: [6; 32],
        relay: relay(),
    };
    ROUTED.put(&rows, &route);
    chain
}

fn counted(sent: u64, failed: u64, kept_back: u64) -> Counted {
    Counted {
        sent,
        failed,
        kept_back,
    }
}

fn on(day: u64, counted: Counted) -> Tallied {
    Tallied {
        link: OPENED,
        day,
        counted,
    }
}

fn tells(chain: &MockChain, key: Key, of: Vec<Tallied>) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(key.to_vec()), PUSH, &Op::Tally { of })
}

fn may_send(chain: &MockChain, link: Option<LinkId>) -> MaySend {
    match chain.query(PUSH, &Query::MaySend { link }).unwrap() {
        Reply::MaySend(said) => Open::<MaySend>::read(&said).unwrap(),
        other => panic!("{other:?}"),
    }
}

fn sent_by(chain: &MockChain) -> Vec<SentBy> {
    let page = PageRequest::default();
    let told: PageResponse<Open<SentBy>> = match chain.query(PUSH, &Query::Sent { page }).unwrap() {
        Reply::Sent(told) => told,
        other => panic!("{other:?}"),
    };
    told.items.iter().map(|row| row.read().unwrap()).collect()
}

#[test]
fn a_limit_holds_every_linked_network_and_only_whoever_holds_the_links_sets_it() {
    let chain = whose_relay_runs_here();
    assert_eq!(may_send(&chain, Some(OPENED)).a_day, None);

    chain.hold([2; 32], GUEST);
    let guest = Origin::Signed(vec![2; 32]);
    assert!(limits(&chain, guest, Some(10)).is_err());
    assert!(limits(&chain, by_the_vote(), Some(0)).is_err());
    limits(&chain, by_the_vote(), Some(10)).unwrap();

    chain.at(2, 5 * DAY_MS + 1);
    tells(&chain, RELAY, vec![on(5, counted(7, 1, 0))]).unwrap();
    let said = may_send(&chain, Some(OPENED));
    assert_eq!(said.sender.map(|named| named.key), Some(KEY));
    let of_that_day = (said.a_day, said.day, said.counted);
    assert_eq!(of_that_day, (Some(10), 5, counted(7, 1, 0)));
    assert_eq!(
        may_send(&chain, None).a_day,
        None,
        "its own are not limited"
    );

    chain.at(3, 6 * DAY_MS);
    let said = may_send(&chain, Some(OPENED));
    assert_eq!((said.day, said.counted), (6, Counted::default()));

    turned_off(&chain);
    assert_eq!(may_send(&chain, Some(OPENED)).sender, None);

    limits(&chain, by_the_vote(), None).unwrap();
    assert_eq!(may_send(&chain, Some(OPENED)).a_day, None);
}

#[test]
fn a_networks_own_limit_goes_before_the_one_for_all_until_it_is_taken_away() {
    let chain = whose_relay_runs_here();
    limits(&chain, by_the_vote(), Some(10)).unwrap();
    assert!(limits_one(&chain, [0x33; 32], Some(40)).is_err());
    assert!(limits_one(&chain, THERE, Some(0)).is_err());
    limits_one(&chain, THERE, Some(40)).unwrap();
    assert_eq!(may_send(&chain, Some(OPENED)).a_day, Some(40));
    let stand = Limits {
        for_all: Some(10),
        of_one: BTreeMap::from([(THERE, 40)]),
    };
    assert_eq!(limits_that_stand(&chain), stand);

    limits(&chain, by_the_vote(), None).unwrap();
    assert_eq!(may_send(&chain, Some(OPENED)).a_day, Some(40));
    limits(&chain, by_the_vote(), Some(10)).unwrap();
    limits_one(&chain, THERE, None).unwrap();
    assert_eq!(may_send(&chain, Some(OPENED)).a_day, Some(10));
}

#[test]
fn what_a_network_sent_is_told_by_the_relay_alone_and_adds_nothing_told_again() {
    let chain = whose_relay_runs_here();
    chain.hold([2; 32], GUEST);
    chain.at(2, 41 * DAY_MS);
    for other in [[2; 32], [6; 32], KEY, [9; 32]] {
        assert!(tells(&chain, other, vec![on(41, counted(1, 0, 0))]).is_err());
    }
    assert!(tells(&chain, RELAY, vec![on(42, counted(1, 0, 0))]).is_err());
    assert!(sent_by(&chain).is_empty());

    let nobodys = Tallied {
        link: 99,
        ..on(41, counted(8, 0, 0))
    };
    tells(&chain, RELAY, vec![nobodys, on(41, counted(5, 1, 0))]).unwrap();
    for _ in 0..2 {
        tells(&chain, RELAY, vec![on(41, counted(9, 1, 2))]).unwrap();
    }
    tells(&chain, RELAY, vec![on(41, counted(3, 0, 0))]).unwrap();
    tells(&chain, RELAY, vec![on(40, counted(4, 0, 0))]).unwrap();
    let told = SentBy {
        network: THERE,
        link: OPENED,
        name: sent_by(&chain)[0].name.clone(),
        total: counted(13, 1, 2),
        days: BTreeMap::from([(40, counted(4, 0, 0)), (41, counted(9, 1, 2))]),
    };
    assert_eq!(sent_by(&chain), [told]);

    chain.at(3, 90 * DAY_MS);
    let a_while = (60..=90).map(|day| on(day, counted(1, 0, 0))).collect();
    tells(&chain, RELAY, a_while).unwrap();
    let told = &sent_by(&chain)[0];
    assert_eq!(told.total.sent, 13 + 31);
    assert_eq!(told.days.keys().copied().min(), Some(60));
    assert_eq!(told.days.len(), 31);
    for _ in 0..2 {
        tells(&chain, RELAY, vec![on(59, counted(7, 0, 0))]).unwrap();
    }
    assert_eq!(sent_by(&chain)[0].total.sent, 13 + 31, "let go already");

    let rows = chain.host(PUSH).exec(MockHost::env(PUSH));
    let over_another = Routed {
        link: Some(OPENED),
        key: [6; 32],
        relay: relay(),
    };
    ROUTED.put(&rows, &over_another);
    assert!(tells(&chain, RELAY, vec![on(90, counted(2, 0, 0))]).is_err());
}
