//! secrets on any device: a value sealed to each of its readers (`sealing`), a reader's copy opened
//! (`opening`), the key an account's copies are sealed to (`keys`) and how a secret stands
//! (`standing`). A client that only seals brings a `Client`; one that opens holds a device's member of
//! its account's group too (`Holder`) and calls `enter` before anything else.
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use error::Error;
use mls_keys::Keys;
use mls_view::{Add, Device, Group, Program, fault, ready};
use program::Ask;
use secret_copy::At;
use secrets_contract::{AccountNumber, BlobId, Op, PROGRAM, SecretRef, ask};

#[cfg(feature = "view")]
mod in_view;
mod keys;
mod opening;
mod sealing;
mod standing;
#[cfg(test)]
mod tests;

pub use devices_sealed::Ended;
#[cfg(feature = "view")]
pub use devices_sealed::{Devices, Entering, Press};
#[cfg(feature = "view")]
pub use in_view::InApp;
pub use keys::{Reader, reader};
pub use opening::{Opened, Shut, open};
pub use sealing::{New, Unput, copies_in, put, share};
pub use standing::{Stands, ToChange, mine, shared, stands};

/// As many readers as one op or one question names.
const PAGE: u64 = 50;

/// Why an act that a client sent did not land, or may not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unlanded {
    /// It was refused, and nothing of it was done.
    Refused(Error),
    /// It ended some other way (nobody can tell, no block took it, its person declined it). The
    /// message is the client's own whole sentence of it, which goes into no other.
    Otherwise(Error),
}

impl From<Error> for Unlanded {
    fn from(error: Error) -> Self {
        Unlanded::Refused(error)
    }
}

impl From<Unlanded> for Error {
    fn from(unlanded: Unlanded) -> Self {
        let (Unlanded::Refused(error) | Unlanded::Otherwise(error)) = unlanded;
        error
    }
}

/// What a client brings to seal a value: the network, and nothing that opens one.
pub trait Client {
    /// The network's name, which every copy and key is bound to.
    fn network(&self) -> impl Future<Output = Result<Vec<u8>, Error>>;
    fn answer<A: Ask + 'static>(&self, ask: A) -> impl Future<Output = Result<A::Reply, Error>>;
    /// Puts sealed copies on the network, each a blob of kind `COPY_KIND`, and names them in order.
    fn put(&self, copies: Vec<Vec<u8>>) -> impl Future<Output = Result<Vec<BlobId>, Error>>;
    /// Sends the ops as one act. The copies they name are secrets' own to keep from then on, and where
    /// the act is refused they go from the network again.
    fn land(&self, ops: Vec<Op>) -> impl Future<Output = Result<(), Unlanded>>;
    fn blob(&self, copy: &BlobId) -> impl Future<Output = Result<Vec<u8>, Error>>;
}

/// Where a client keeps its device's member of the account's group.
pub trait Holder: 'static {
    type Host: Device + Client;
    type Kept;
    type Keys<'a>: Keys
    where
        Self: 'a;

    fn open(
        host: &Self::Host,
        chain: Vec<u8>,
        account: AccountNumber,
    ) -> impl Future<Output = Result<Self::Kept, Error>>;
    fn keys<'a>(host: &'a Self::Host, kept: &'a Self::Kept) -> Self::Keys<'a>;
}

/// secrets as mls-view's client reads it.
pub struct Secrets<H>(PhantomData<H>);

pub type Held<H> = mls_view::Held<Secrets<H>>;
pub type Slot<H> = mls_view::Slot<Secrets<H>>;

/// What every copy and key of one network's secrets is bound to.
#[derive(Clone, Debug)]
pub struct Here {
    network: Vec<u8>,
    kept_as: String,
}

impl Here {
    pub async fn of(client: &impl Client) -> Result<Self, Error> {
        Ok(Self {
            network: client.network().await?,
            kept_as: client.answer(ask::KeptAs).await?,
        })
    }

    fn at<'a>(&'a self, of: &'a SecretRef, reader: AccountNumber, account_key: [u8; 32]) -> At<'a> {
        At {
            network: &self.network,
            program: &self.kept_as,
            owner: of.owner,
            name: &of.name,
            reader,
            account_key,
        }
    }
}

#[derive(Default)]
pub struct Local {
    shared: devices_sealed::Local,
    here: RefCell<Option<Rc<Here>>>,
}

pub(crate) async fn here<H: Holder>(host: &H::Host, held: &Held<H>) -> Result<Rc<Here>, Error> {
    if let Some(here) = held.local.here.borrow().clone() {
        return Ok(here);
    }
    let here = Rc::new(Here::of(host).await?);
    *held.local.here.borrow_mut() = Some(here.clone());
    Ok(here)
}

/// Brings this device into its account, keeps the account's sealing key and pays the copies the
/// account's devices owe. False where another device of the account has to let this one in, or its
/// person's press.
pub async fn enter<H: Holder>(
    host: &H::Host,
    slot: &Slot<H>,
    me: AccountNumber,
    signer: &[u8],
    pressed: bool,
) -> Result<Ended, Error> {
    let held = ready(host, slot, me).await?;
    let _alone = devices_sealed::alone::<Secrets<H>>(&held).await;
    let pass = async || pass::<H>(host, &held, signer, pressed).await;
    devices_sealed::turns::<Secrets<H>, _>(host, &held, pass).await
}

/// What `enter` goes by: while it stays as it was read, there is nothing new for it to do.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptBy {
    devices: devices_sealed::KeptBy,
    owed_at: Option<u64>,
}

pub async fn kept_by<H: Holder>(
    host: &H::Host,
    slot: &Slot<H>,
    account: AccountNumber,
) -> Result<KeptBy, Error> {
    let held = ready(host, slot, account).await?;
    let devices = devices_sealed::kept_by::<Secrets<H>>(host, &held).await?;
    let owed_at = host.query(ask::OwedAt { account }).await?;
    Ok(KeptBy { devices, owed_at })
}

async fn pass<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    signer: &[u8],
    pressed: bool,
) -> Result<Ended, Error> {
    let enrolled = devices_sealed::enroll::<Secrets<H>>(host, held, signer, pressed).await?;
    if enrolled != Ended::Within {
        return Ok(enrolled);
    }
    let (ended, account_key) = account::<H>(host, held, pressed).await?;
    if let Some(account_key) = account_key {
        keys::keep::<H>(host, held, account_key).await?;
        sealing::pay::<H>(host, held).await?;
    }
    Ok(ended)
}

/// Brings this device into its account's group and hands the account's others the keys it holds.
/// Answers the account's key beside how that ended. One that is in the group and holds that key not
/// yet waits for another device to hand it on.
async fn account<H: Holder>(
    host: &H::Host,
    held: &Held<H>,
    pressed: bool,
) -> Result<(Ended, Option<[u8; devices_sealed::KEY]>), Error> {
    let ended = devices_sealed::devices::<Secrets<H>>(host, held, pressed).await;
    devices_sealed::keep_recovery::<Secrets<H>>(host, held).await;
    let ended = ended?;
    let stands_in = held.local.shared.standing();
    let Some((devices, generation)) = stands_in.filter(|_| ended == Ended::Within) else {
        return Ok((ended, None));
    };
    let key = devices_sealed::account_key::<Secrets<H>>(host, held, &devices, generation).await?;
    devices_sealed::share_archives::<Secrets<H>>(host, held, &devices, generation).await?;
    let ended = match key {
        Some(_) => Ended::Within,
        None => Ended::Waits,
    };
    Ok((ended, key))
}

impl<H: Holder> devices_sealed::Groups for Secrets<H> {
    fn shared(local: &Local) -> &devices_sealed::Local {
        &local.shared
    }

    async fn named(host: &H::Host, held: &Held<H>) -> Result<String, Error> {
        Ok(here::<H>(host, held).await?.kept_as.clone())
    }

    async fn keep_devices(host: &H::Host, held: &Held<H>, signer: &[u8]) -> Result<Ended, Error> {
        let _alone = devices_sealed::alone::<Self>(held).await;
        let pass = async || match devices_sealed::enroll_unseen::<Self>(host, held, signer).await? {
            Ended::Within => Ok(account::<H>(host, held, false).await?.0),
            outside => Ok(outside),
        };
        devices_sealed::turns::<Self, _>(host, held, pass).await
    }
}

impl<H: Holder> Program for Secrets<H> {
    const PROGRAM: &'static str = PROGRAM;
    type Local = Local;
    type Host = H::Host;
    type Kept = H::Kept;
    type Keys<'a>
        = H::Keys<'a>
    where
        Self: 'a;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        mls_keys::group_id(chain, place)
    }

    async fn open(host: &H::Host, chain: Vec<u8>, account: u64) -> Result<H::Kept, Error> {
        H::open(host, chain, account).await
    }

    fn keys<'a>(host: &'a H::Host, kept: &'a H::Kept) -> H::Keys<'a> {
        H::keys(host, kept)
    }

    async fn group(host: &H::Host, place: &str) -> Result<Option<Group>, Error> {
        devices_sealed::group(host, place).await
    }

    async fn welcome(host: &H::Host, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        devices_sealed::welcome(host, place, epoch).await
    }

    async fn commits(
        host: &H::Host,
        place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        devices_sealed::commits(host, place, from, limit).await
    }

    /// Its only groups are each account's own, whose KeyPackages identity keeps.
    async fn key_packages(_: &H::Host, _: Vec<Vec<u8>>) -> Result<Vec<Add>, Error> {
        Ok(Vec::new())
    }

    async fn recover(_: &H::Host, _: &Held<H>, _: &str, _: &Group) -> Result<bool, Error> {
        Ok(false)
    }

    async fn publish_key_packages(_: &H::Host, _: Vec<Vec<u8>>, _: Vec<u8>) -> Result<(), Error> {
        Err(fault("secrets has no group but each account's own"))
    }
}
