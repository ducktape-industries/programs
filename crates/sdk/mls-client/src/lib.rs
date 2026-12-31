//! mls on any device: this device offered to its account's others and in the group they share the
//! account's key by (`pass`), what the rows of mls open here (`secrets`), and what was sealed to the
//! account opened (`answer`). A client brings a store, a way to send (`Client`) and where its MLS
//! member is kept (`Holder`).
use std::marker::PhantomData;

use error::Error;
use futures::lock::Mutex;
use mls_contract::{
    AccountNumber, Answer, Ask, ByWords, OPENS_FOR, Op, PROGRAM, PageRequest, Seats, ask, place,
};
use mls_keys::Keys;
use mls_view::{Add, Device, Group, Leaf, Program, fault, ready};
use programs_role::Filled;
use seal::account::{At, Opening};
use store::{Page, all_pages};

mod devices;
#[cfg(feature = "view")]
mod in_view;
mod pass;
mod secrets;

pub use devices::{HasKey, Listed, devices, left_to, opened_by};
#[cfg(feature = "view")]
pub use in_view::{InApp, keeps_up};
pub use pass::{KeptBy, Stands, enter, is_handed_on, kept_by};

/// What a client brings: its questions and its store (`Device`), and the ops of mls.
pub trait Client: Device {
    /// Sends an op of mls signed with this device's own key, and ends once it landed.
    fn send(&self, op: Op) -> impl Future<Output = Result<(), Error>>;
    /// What the app opened here as the account's recovery words were typed (`BY_WORDS`).
    fn by_words(&self) -> impl Future<Output = Result<Vec<ByWords>, Error>>;
}

/// Where a client keeps its device's MLS member.
pub trait Holder: 'static {
    type Host: Client;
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

const PAGE: u64 = 200;

/// Every row of a query that answers page by page.
async fn every<C: Client, A: program::Ask<Reply: Page> + 'static>(
    host: &C,
    mut asked: impl FnMut(PageRequest) -> A,
) -> Result<Vec<<A::Reply as Page>::Row>, Error> {
    let page = |after| {
        let answered = host.query(asked(PageRequest::resume(after, PAGE)));
        async move { answered.await.map(Page::into_parts) }
    };
    all_pages(page).await
}

/// mls as mls-view's client reads it.
pub struct Mls<H>(PhantomData<H>);

pub type Held<H> = mls_view::Held<Mls<H>>;
pub type Slot<H> = mls_view::Slot<Mls<H>>;

/// What a client remembers between passes: whose turn it is.
#[derive(Default)]
pub struct Local {
    alone: Mutex<()>,
}

/// Whether another app offered itself under this device's signing key: one that runs on it somewhere
/// else, or this one before its data was erased. A pass of an app that never offered takes its place.
pub async fn is_anothers<H: Holder>(
    host: &H::Host,
    slot: &Slot<H>,
    me: AccountNumber,
    signer: &[u8],
) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    let own = held.keys(host).signature_key().await?;
    let group = host.query(ask::Group { account: me }).await?;
    let mut offered = group.devices.iter();
    let offered = offered.find(|offered| offered.device == signer);
    Ok(offered.is_some_and(|offered| offered.mls_key != own))
}

/// Answers what `asker`'s code on this device asks, which is told by the app and not by the asker: the
/// program in the role [`OPENS_FOR`] and no other. A wait is answered as it stands now: who answers it
/// goes on with [`has`] where that is [`Answer::Waiting`], and with [`is_handed_on`] for [`Ask::Comes`].
pub async fn answer<H: Holder>(
    host: &H::Host,
    slot: &Slot<H>,
    me: AccountNumber,
    asker: &str,
    asked: &Ask,
) -> Result<Answer, Error> {
    let filled = host.query(programs_role::ask::Filled).await?;
    let is_asker = |filled: &Filled| (filled.role == OPENS_FOR) & (filled.program == asker);
    if !filled.iter().any(is_asker) {
        return Err(program::unauthorized(format!(
            "{PROGRAM} opens what is sealed to an account for the program in the role {OPENS_FOR} alone, \
             and {asker} isn't that one; ask that program"
        )));
    }
    let kept = secrets::kept(host, me).await?;
    let (Ask::Open { version, .. } | Ask::Wait { version } | Ask::Comes { version }) = asked;
    let Some(secret) = kept.secret(*version) else {
        return Ok(Answer::Waiting);
    };
    let Ask::Open { label, sealed, .. } = asked else {
        return Ok(Answer::Ready);
    };
    let held = ready(host, slot, me).await?;
    let at = At {
        network: &held.chain,
        account: me,
        version: *version,
        label,
    };
    Ok(match Opening::of(&secret).open(sealed, &at) {
        Ok(plain) => Answer::Plain(plain),
        Err(_) => Answer::Broken,
    })
}

/// Whether this device has a version of its account's key.
pub async fn has<C: Client>(host: &C, me: AccountNumber, version: u32) -> Result<bool, Error> {
    let kept = secrets::kept(host, me).await?;
    Ok(kept.secret(version).is_some())
}

/// The account and the generation of its group that a place names.
fn placed(place_of_a_group: &str) -> Option<(AccountNumber, u64)> {
    let (named, generation) = mls_groups::placed(place_of_a_group);
    let account = named.rsplit_once('/')?.1.parse().ok()?;
    (place(account) == named).then_some((account, generation))
}

fn of_mls(place: &str) -> Result<(AccountNumber, u64), Error> {
    placed(place).ok_or_else(|| fault(format!("{place} is no account's group")))
}

fn as_group(account: AccountNumber, seats: &Seats) -> Group {
    let leaves = seats.leaves.iter().map(|leaf| {
        leaf.as_ref().map(|leaf| Leaf {
            device: leaf.device.clone(),
            account,
            mls_signature_key: leaf.mls_key,
            added: leaf.added,
            rejoining: false,
        })
    });
    Group {
        group_id: seats.group_id.clone(),
        epoch: seats.epoch,
        leaves: leaves.collect(),
        behind: false,
        seated: vec![account],
    }
}

impl<H: Holder> Program for Mls<H> {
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
        let (account, generation) = of_mls(place)?;
        let now = host.query(ask::Group { account }).await?.seats;
        let stands = now.filter(|seats| seats.generation == generation);
        Ok(stands.map(|seats| as_group(account, &seats)))
    }

    async fn welcome(host: &H::Host, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        let (account, generation) = of_mls(place)?;
        let asked = ask::Welcome {
            account,
            generation,
            epoch,
        };
        host.query(asked).await
    }

    async fn commits(
        host: &H::Host,
        place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let (account, generation) = of_mls(place)?;
        let asked = ask::Commits {
            account,
            generation,
            from,
            limit,
        };
        host.query(asked).await
    }

    async fn key_packages(host: &H::Host, devices: Vec<Vec<u8>>) -> Result<Vec<Add>, Error> {
        let asked = ask::Packages {
            devices: devices.clone(),
        };
        let offered = host.query(asked).await?;
        let add = |(device, key_package): (Vec<u8>, Option<Vec<u8>>)| {
            Some(Add {
                device,
                key_package: key_package?,
            })
        };
        Ok(devices.into_iter().zip(offered).filter_map(add).collect())
    }

    /// A state that was lost is made anew, and another device adds it: nothing else recovers one.
    async fn recover(_: &H::Host, _: &Held<H>, _: &str, _: &Group) -> Result<bool, Error> {
        Ok(false)
    }

    async fn publish_key_packages(
        host: &H::Host,
        key_packages: Vec<Vec<u8>>,
        last_resort: Vec<u8>,
    ) -> Result<(), Error> {
        let offer = Op::Offer {
            last_resort,
            key_packages,
        };
        host.send(offer).await
    }
}
