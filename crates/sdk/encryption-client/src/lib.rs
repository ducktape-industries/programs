//! encryption on a device of somebody who opens things: what the code of the programs that keep them is
//! answered (`asks`), the keys of their versions (`opening`) and what the account's devices owe the others
//! who open the same things (`paying`). The account's own key stays with whoever answers `open`.
use std::cell::RefCell;
use std::collections::BTreeMap;

use encryption_contract::{Op, PageRequest, Resource};
use error::Error;
use futures::lock::Mutex;
use mls_keys::mls_member::random;
use mls_role::Answer;
use store::{Page, all_pages};
use thing_keys::{At, ThingKey};

mod asks;
#[cfg(feature = "view")]
mod in_view;
mod opening;
mod paying;
#[cfg(feature = "testing")]
pub mod testing;
#[cfg(test)]
mod tests;

pub use asks::Usable;
#[cfg(feature = "view")]
pub use in_view::{Lender, comes, has_one_of, keeps_up, waits};
pub use opening::Newest;

const PAGE: u64 = 50;

/// What a client brings: its questions, its ops, and what the program at the role `mls` answers on this
/// device.
pub trait Client {
    fn query<A: program::Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<A::Reply, Error>>;

    fn send(&self, op: Op) -> impl Future<Output = Result<(), Error>>;

    fn open(
        &self,
        version: u32,
        label: Vec<u8>,
        sealed: Vec<u8>,
    ) -> impl Future<Output = Result<Answer, Error>>;

    fn random32(&self) -> impl Future<Output = Result<[u8; 32], Error>>;

    fn log(&self, line: &str);
}

/// This device on the network of this name, as one of an account's, with every key it opened so far.
pub struct Opener<C> {
    client: C,
    network: Vec<u8>,
    keys: RefCell<BTreeMap<Of, ThingKey>>,
    things: RefCell<BTreeMap<String, Bound>>,
    reaching: Mutex<()>,
}

/// The name a thing's program had as the thing was made, the thing's kind and id, and a version of its key.
type Of = (String, String, String, u32);

/// A thing by the name all that is encrypted in it is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Bound {
    thing: Resource,
    bound_to: String,
}

impl Bound {
    fn at<'a>(&'a self, network: &'a [u8], version: u32) -> At<'a> {
        At {
            network,
            bound_to: &self.bound_to,
            kind: &self.thing.kind,
            id: &self.thing.id,
            version,
        }
    }

    fn of(&self, version: u32) -> Of {
        let Resource { kind, id, .. } = &self.thing;
        (self.bound_to.clone(), kind.clone(), id.clone(), version)
    }
}

impl<C: Client> Opener<C> {
    pub fn new(client: C, chain_id: &str) -> Self {
        Self {
            client,
            network: mls_keys::network(chain_id).into_bytes(),
            keys: RefCell::default(),
            things: RefCell::default(),
            reaching: Mutex::default(),
        }
    }

    pub fn client(&self) -> &C {
        &self.client
    }

    async fn drawn<const N: usize>(&self) -> Result<[u8; N], Error> {
        if !random::seeded() {
            random::seed(self.client.random32().await?);
        }
        random::bytes().ok_or_else(|| Error::new("no_randomness", "nothing random is to be had"))
    }

    async fn every<A: program::Ask<Reply: Page> + 'static>(
        &self,
        mut ask: impl FnMut(PageRequest) -> A,
    ) -> Result<Vec<<A::Reply as Page>::Row>, Error> {
        let page = |after| {
            let asked = self.client.query(ask(PageRequest::resume(after, PAGE)));
            async move { asked.await.map(Page::into_parts) }
        };
        all_pages(page).await
    }
}

fn refused(what: thing_keys::Refused) -> Error {
    Error::new(
        error::code::UNEXPECTED_REPLY,
        format!("a key does not seal: {what:?}"),
    )
}
