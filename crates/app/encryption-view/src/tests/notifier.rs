//! The notifier on a device of the sitting account, with the page closed: the keys it makes and seals to
//! others with nobody looking, and those it lends for notices.
use encryption_client::testing::{self, Device, KEEPER, Own, owns, says};
use encryption_contract::{Op, PROGRAM};
use program::abi;
use rig::KeptMember;
use thing_keys::Lent;
use view::methods::{
    ChainHeads, Head, HostLog, HostMethods, HostRandom, Hosted, SignForProgram, WaitDevice, refusal,
};
use view::testing::TestNotifier;

use super::*;
use crate::notifier::KeepsKeys;

struct Closed {
    net: Network,
    device: Device,
    _member: KeptMember,
    notifier: TestNotifier<KeepsKeys>,
}

pub(super) fn the(id: &str) -> Resource {
    Resource::new(KEEPER, "box", id)
}

pub(super) fn makes(net: &Network, id: &str, openers: &[u64]) {
    let made = Op::Create {
        kind: "box".to_owned(),
        id: id.to_owned(),
        openers: openers.to_vec(),
    };
    says(net, &made);
}

pub(super) fn changes(net: &Network, id: &str, joined: &[u64], left: &[u64]) {
    let changed = Op::Openers {
        kind: "box".to_owned(),
        id: id.to_owned(),
        joined: joined.to_vec(),
        left: left.to_vec(),
    };
    says(net, &changed);
}

pub(super) fn founds(net: &Network) {
    testing::founds::<scheduler::Scheduler, subscriptions::Subscriptions, encryption::Encryption>(
        net,
    );
}

pub(super) fn network() -> Network {
    let net = Network::new();
    founds(&net);
    owns(&net, Own::Makes(net.me()));
    net
}

impl Closed {
    fn unstarted(net: &Network) -> Closed {
        let (notifier, member) = (TestNotifier::new(), net.a_member());
        let device = Device::of(net, net.me());
        let host = notifier.host();
        net.back(&host);
        net.signs_for(PROGRAM, &host);
        member.answers(&host);
        device.opens(&host);
        host.handle::<HostRandom>(|length| Ok(vec![7; length as usize]));
        Closed {
            net: net.clone(),
            device,
            _member: member,
            notifier,
        }
    }

    fn started(net: &Network) -> Closed {
        let mut closed = Closed::unstarted(net);
        closed.starts();
        closed
    }

    fn starts(&mut self) {
        self.notifier.start();
        let session = self.notifier.host().stream::<HostSession>();
        session.send(Session {
            chain_id: self.net.chain_id(),
            ..self.net.session()
        });
        self.notifier.run_until_parked();
    }

    fn hears_blocks(&mut self, heights: impl IntoIterator<Item = u64>) {
        let heads = self.notifier.host().stream::<ChainHeads>();
        for height in heights {
            heads.send(Head {
                height,
                time: 0,
                id: [0; 32],
            });
            self.notifier.run_until_parked();
        }
    }

    fn sent(&self) -> usize {
        self.notifier.host().requests::<SignForProgram>().len()
    }

    fn lent(&self) -> Vec<(String, u32)> {
        let lent = self.net.lent_keys().unwrap_or_default();
        let lent: Vec<Lent> = abi::decode(&lent).unwrap();
        (lent.into_iter())
            .map(|key| (key.id, key.version))
            .collect()
    }

    fn logged(&self, words: &str) -> bool {
        let logged = self.notifier.host().requests::<HostLog>();
        logged.iter().any(|line| line.contains(words))
    }
}

#[test]
fn a_things_first_key_is_made_and_lent_with_nobody_looking_and_nothing_more_is_sent() {
    let net = network();
    makes(&net, "3", &[net.me()]);
    let mut app = Closed::started(&net);
    assert_eq!(app.lent(), [("3".to_owned(), 1)]);
    let sealed = app.device.encrypt(&the("3"), "a letter", b"Hello").unwrap();
    let opened = app.device.decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(opened, Ok(b"Hello".to_vec()));
    let sent = app.sent();
    app.notifier.run_until_parked();
    assert_eq!((app.sent(), sent), (1, 1));
}

#[test]
fn somebody_let_in_gets_the_key_from_an_app_that_only_runs() {
    let net = network();
    let mina = net.person("Mina Park");
    owns(&net, Own::Makes(mina));
    makes(&net, "3", &[net.me()]);
    let mut app = Closed::started(&net);
    let sealed = app.device.encrypt(&the("3"), "a letter", b"Hello").unwrap();
    changes(&net, "3", &[mina], &[]);
    app.notifier.run_until_parked();
    let opened = Device::of(&net, mina).decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(opened, Ok(b"Hello".to_vec()));
}

#[test]
fn an_account_whose_own_key_comes_later_makes_the_key_it_was_asked_for_before() {
    let net = Network::new();
    founds(&net);
    makes(&net, "3", &[net.me()]);
    let mut app = Closed::started(&net);
    assert_eq!(app.sent(), 0);
    owns(&net, Own::Makes(net.me()));
    app.notifier.run_until_parked();
    assert_eq!(app.lent(), [("3".to_owned(), 1)]);
}

#[test]
fn a_new_phone_lends_its_keys_once_its_accounts_own_key_has_come_to_it() {
    let net = network();
    makes(&net, "3", &[net.me()]);
    Device::of(&net, net.me()).pays();
    let mut phone = Closed::unstarted(&net);
    phone.device.has(1, false);
    phone.starts();
    assert_eq!(phone.lent(), []);
    phone.device.has(1, true);
    phone.notifier.host().answer_held::<WaitDevice>();
    phone.notifier.run_until_parked();
    assert_eq!(phone.lent(), [("3".to_owned(), 1)]);
}

#[test]
fn an_app_that_signs_only_what_its_person_sees_sends_nothing() {
    let net = network();
    makes(&net, "3", &[net.me()]);
    let mut app = Closed::unstarted(&net);
    let older = |()| Ok(Hosted::default());
    app.notifier.host().handle::<HostMethods>(older);
    app.starts();
    assert_eq!(app.sent(), 0);
}

#[test]
fn a_key_no_node_took_is_made_again_once_one_answers_and_a_refused_one_is_not() {
    let net = network();
    makes(&net, "3", &[net.me()]);
    let mut app = Closed::unstarted(&net);
    let host = app.notifier.host();
    host.refuse::<SignForProgram>("unauthorized", "another program hands keys out here");
    app.starts();
    assert_eq!(app.sent(), 1);
    assert!(app.logged("another program hands keys out here"));
    let is_waiting = host.stream::<ChainHeads>().subscribed();
    assert!(!is_waiting, "no block sends a refused key again");

    let mut app = Closed::unstarted(&net);
    let host = app.notifier.host();
    host.refuse::<SignForProgram>(refusal::STALE_CONNECTION, "network connection changed");
    app.starts();
    assert_eq!(app.sent(), 1);
    net.signs_for(PROGRAM, &host);
    app.hears_blocks(1..=2);
    assert_eq!((app.sent(), app.lent()), (2, vec![("3".to_owned(), 1)]));
}
