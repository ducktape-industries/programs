//! A device whose key is not in its account, over the fake node and a member the host holds: Chat
//! puts the key there as it opens, with nothing pressed and no signature asked beside the frame's.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chat_view::Chat;
use futures::executor::block_on;
use mls_view::mls_keys::{self, Kept, Keys, Names, Store};
use rig::Network;
use view::host::Error;
use view::methods::{
    ChainStatus, HostId, HostRandom, HostSession, HostVisible, KeyMls, KeyMlsTurn, KeySign,
    LivePublishTrack, LiveTracks, NodeStatus,
};
use view::testing::TestAppContext;

const NAMES: Names = Names {
    device_secret: "seal/device",
    state_key: "mls/key",
    state: "mls/state",
};

#[derive(Default)]
struct KeyStore {
    draws: Cell<u8>,
    secrets: RefCell<BTreeMap<String, [u8; 32]>>,
    kept: RefCell<BTreeMap<String, Vec<u8>>>,
}

impl Store for KeyStore {
    type Turn = ();

    async fn random32(&self) -> Result<[u8; 32], Error> {
        self.draws.set(self.draws.get() + 1);
        Ok([self.draws.get(); 32])
    }

    async fn secret(&self, name: &str) -> Result<[u8; 32], Error> {
        let made = self.random32().await?;
        let mut secrets = self.secrets.borrow_mut();
        Ok(*secrets.entry(name.to_owned()).or_insert(made))
    }

    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.kept.borrow().get(name).cloned())
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        self.kept.borrow_mut().insert(name.to_owned(), value);
        Ok(())
    }

    async fn remove(&self, name: &str) -> Result<(), Error> {
        self.kept.borrow_mut().remove(name);
        Ok(())
    }

    async fn shares_turns(&self) -> bool {
        false
    }

    async fn turn(&self, _name: &str) -> Result<(), Error> {
        Ok(())
    }

    fn log(&self, _line: &str) {}
}

async fn answered(member: &Kept, store: &KeyStore, call: Vec<u8>) -> Result<Vec<u8>, Error> {
    let call = mls_keys::read(&call)?;
    member.enter(store).await?;
    let answer = mls_keys::answer(&member.at(store), call).await;
    member.leave(store).await?;
    answer
}

fn holds_a_member(cx: &TestAppContext, chain: Vec<u8>, me: u64) -> [u8; 32] {
    let store = Rc::new(KeyStore::default());
    let opened = Kept::open(&*store, NAMES, chain, me, mls_keys::group_id);
    let member = Rc::new(block_on(opened).unwrap());
    let key = block_on(member.at(&*store).signature_key()).unwrap();
    cx.host()
        .handle::<KeyMls>(move |ask| block_on(answered(&member, &store, ask.call)));
    cx.host().stream::<KeyMlsTurn>().hold(());
    key
}

fn published(net: &Network) -> Option<[u8; 32]> {
    let asked = identity::Query::DeviceEntry {
        key: net.key_of(net.me()),
        program: chat::PROGRAM.into(),
    };
    let answered = net.query(identity::PROGRAM, &asked).unwrap();
    let identity::Reply::Device(device) = answered else {
        panic!("another question was answered");
    };
    device.map(|device| device.entries[0].mls_signature_key)
}

fn founded(net: &Network) -> Vec<[u8; 32]> {
    let asked = identity::Query::DeviceGroup {
        program: chat::PROGRAM.into(),
        account: net.me(),
    };
    let answered = net.query(identity::PROGRAM, &asked).unwrap();
    let identity::Reply::DeviceGroup(group) = answered else {
        panic!("another question was answered");
    };
    let leaves = group.map(|group| group.leaves).unwrap_or_default();
    leaves
        .into_iter()
        .flatten()
        .map(|leaf| leaf.mls_signature_key)
        .collect()
}

#[test]
fn a_device_whose_app_replaced_its_keys_enters_its_account_as_chat_opens_with_nothing_pressed() {
    let net = Network::new();
    net.seat::<chat::Chat>(chat::PROGRAM);
    let talk = net.seat::<conversations::Conversations>(conversations::PROGRAM);
    talk.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    net.submit(net.me(), chat::PROGRAM, &chat::Op::Discuss)
        .unwrap();
    let before = identity::Op::PublishDeviceEntry {
        kind: identity::DeviceKind::Person,
        program: chat::PROGRAM.into(),
        agreement_key: [1; 32],
        mls_signature_key: [2; 32],
        signature: Vec::new(),
    };
    net.submit(net.me(), identity::PROGRAM, &before).unwrap();
    assert_eq!(published(&net), Some([2; 32]));

    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    let status = net.clone();
    cx.host().handle::<ChainStatus>(move |()| {
        Ok(NodeStatus {
            chain_id: "net".into(),
            ..status.status()
        })
    });
    let key = holds_a_member(&cx, b"net".to_vec(), net.me());
    cx.host().handle::<HostRandom>(|n| Ok(vec![7; n as usize]));
    let _ = cx.host().stream::<LiveTracks>();
    let _ = cx.host().stream::<LivePublishTrack>();
    let mut minted = 0;
    cx.host().handle::<HostId>(move |prefix| {
        minted += 1;
        Ok(format!("{prefix}-{minted}"))
    });
    let session = cx.host().stream::<HostSession>();
    let visible = cx.host().stream::<HostVisible>();
    cx.open::<Chat>();
    cx.run_until_parked();
    session.send(net.session());
    visible.send(true);
    cx.run_until_parked();

    assert_eq!(published(&net), Some(key), "the key this device holds now");
    assert_eq!(founded(&net), [key], "alone, it is in its account at once");
    assert!(cx.host().requests::<KeySign>().is_empty());
}
