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

/// The member of sealed groups one device keeps, which the view of a program and its notifier share.
#[derive(Clone)]
pub struct KeptMember {
    kept: Rc<Kept>,
    store: Rc<KeyStore>,
}

impl KeptMember {
    /// Answers for whatever runs behind `host`, which reads the chain by the id its programs know.
    pub fn answers(&self, host: &FakeHost) {
        let net = self.store.net.clone();
        host.handle::<ChainStatus>(move |()| {
            Ok(NodeStatus {
                chain_id: net.chain_id(),
                ..net.status()
            })
        });
        let member = self.clone();
        host.handle::<KeyMls>(move |ask| block_on(answered(&member.kept, &member.store, ask.call)));
    }

    pub fn signature_key(&self) -> [u8; 32] {
        let key = block_on(self.kept.at(&*self.store).signature_key());
        key.expect("a member has a signature key")
    }
}

impl Network {
    /// A new member of `me`'s sealed groups, as a device that held none makes it.
    pub fn a_member(&self) -> KeptMember {
        let store = Rc::new(KeyStore {
            net: self.clone(),
            draws: Cell::default(),
            secrets: RefCell::default(),
            kept: RefCell::default(),
        });
        let opened = Kept::open(
            &*store,
            NAMES,
            self.chain_id().into_bytes(),
            self.me(),
            mls_keys::group_id,
        );
        let kept = block_on(opened).expect("an empty store opens a new member");
        KeptMember {
            kept: Rc::new(kept),
            store,
        }
    }

    /// Keeps a member of `me`'s sealed groups for the view behind `host`. Answers its signature key.
    pub fn keeps_a_member(&self, host: &FakeHost) -> [u8; 32] {
        let member = self.a_member();
        member.answers(host);
        member.signature_key()
    }

    /// The keys the view lent this device, to open notices with while no view runs.
    pub fn lent_keys(&self) -> Option<Vec<u8>> {
        self.0.borrow().lent_keys.clone()
    }
}
