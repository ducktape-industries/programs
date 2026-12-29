//! The member of sealed groups that the app host keeps for a view's program: `key.mls` and
//! `key.mls_turn` answered over keys held in memory, one turn at a time as the app gives them, so a
//! test opens a sealed view as a device. The keys the view lends the device for its notices the test reads
//! with [`Network::lent_keys`].
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use futures::executor::block_on;
use mls_keys::{Kept, Keys, Names, Store};
use view::host::Error;
use view::testing::FakeHost;
use view_wire::methods::{ChainStatus, KeyMls, NodeStatus};

use crate::Network;

const NAMES: Names = Names {
    device_secret: "seal/device",
    state_key: "mls/key",
    state: "mls/state",
};

struct KeyStore {
    net: Network,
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

    async fn lend_keys(&self, keys: Option<Vec<u8>>) -> Result<(), Error> {
        self.net.0.borrow_mut().lent_keys = keys;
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

impl Network {
    /// Keeps a member of `me`'s sealed groups for the view behind `host`, which reads the chain by
    /// the id its programs know. Answers the member's signature key.
    pub fn keeps_a_member(&self, host: &FakeHost) -> [u8; 32] {
        let chain = self.chain_id();
        let (net, chain_id) = (self.clone(), chain.clone());
        host.handle::<ChainStatus>(move |()| {
            Ok(NodeStatus {
                chain_id: chain_id.clone(),
                ..net.status()
            })
        });
        let store = Rc::new(KeyStore {
            net: self.clone(),
            draws: Cell::default(),
            secrets: RefCell::default(),
            kept: RefCell::default(),
        });
        let opened = Kept::open(
            &*store,
            NAMES,
            chain.into_bytes(),
            self.me(),
            mls_keys::group_id,
        );
        let member = Rc::new(block_on(opened).expect("an empty store opens a new member"));
        let key = block_on(member.at(&*store).signature_key());
        host.handle::<KeyMls>(move |ask| block_on(answered(&member, &store, ask.call)));
        key.expect("a new member has a signature key")
    }

    /// The keys the view lent this device, to open notices with while no view runs.
    pub fn lent_keys(&self) -> Option<Vec<u8>> {
        self.0.borrow().lent_keys.clone()
    }
}
