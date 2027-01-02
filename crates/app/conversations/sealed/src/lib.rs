//! A client's side of conversations' sealed conversations over mls-view: each room's group as its
//! people use it (`room`), both groups of one between two networks (`across`), the account's one leaf
//! in each room and the `archive` its devices open rooms from. A `talk` with an agent uses the person’s
//! own key instead of a room group. The account's device group under it is
//! devices-sealed's.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::marker::PhantomData;
use std::rc::Rc;

pub use conversations_contract::Op;
use conversations_contract::view::Stored;
use conversations_contract::{AccountSeat, Group, MlsRow, Resource, generation_of};
use devices_sealed::{
    Archives, Groups, KEY, Shared, account_key_label, archive_key, devices_of, devices_place, hex,
    hold_account_key, seal, share_secret,
};
use error::Error;
use mls_keys::{Ending, Keys, Store};
use mls_view::{Add, Device, Program, Target, fault, refused};

mod across;
mod archive;
pub mod frame;
#[cfg(feature = "view")]
mod held;
mod holder;
#[cfg(feature = "view")]
mod in_view;
mod room;
pub mod talk;

#[cfg(test)]
mod tests;

pub use across::{Afar, Crossing, PeerKeys, peer, reach};
pub use archive::{History, row_label, send_archives};
#[cfg(feature = "view")]
pub use devices_sealed::{Devices, Entering, Press};
pub use devices_sealed::{Ended, KeptBy};
#[cfg(feature = "view")]
pub use held::{AsHeld, held};
pub use holder::Holder;
#[cfg(feature = "view")]
pub use in_view::{landed, submit};
pub use room::{
    Dues, Opened, Post, Posted, Read, Readers, Standing, Words, commit, dues, group, kept_posts,
    named, open_posts, post, read, read_on, restart, seal as seal_room,
};

const PAGE: u32 = 200;
const PEOPLE: [identity_contract::DeviceKind; 1] = [identity_contract::DeviceKind::Person];

pub enum Sent {
    Taken,
    Refused(Error),
    Unknown(Error),
}

impl Sent {
    pub fn taken(self) -> Result<(), Error> {
        match self {
            Sent::Taken => Ok(()),
            Sent::Refused(error) | Sent::Unknown(error) => Err(error),
        }
    }
}

/// Why ops of a sealed conversation's group show nowhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unlanded {
    /// They were refused or never sent: no block did any of it, nor ever will.
    Refused(Error),
    /// Nothing says whether a block did it, and one still may.
    Unanswered(Error),
}

impl From<Unlanded> for Error {
    fn from(unlanded: Unlanded) -> Self {
        let (Unlanded::Refused(error) | Unlanded::Unanswered(error)) = unlanded;
        error
    }
}

pub trait Client: 'static {
    const PROGRAM: &'static str;
    type Host: Device;
    type Kept;
    type Keys<'a>: Keys
    where
        Self: 'a;

    fn words() -> Words;
    fn open(
        host: &Self::Host,
        chain: Vec<u8>,
        account: u64,
    ) -> impl Future<Output = Result<Self::Kept, Error>>;
    fn keys<'a>(host: &'a Self::Host, kept: &'a Self::Kept) -> Self::Keys<'a>;
    fn resource(place: &str) -> Resource;
    fn place(resource: &Resource) -> String;
    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8>;
    fn readers(host: &Self::Host, place: &str) -> impl Future<Output = Result<Readers, Error>>;
    fn between_networks(place: &str) -> bool;
    fn id_there(message_id: &str) -> Option<&str>;
    fn crossing(host: &Self::Host, place: &str) -> impl Future<Output = Result<Crossing, Error>>;
    fn submit(host: &Self::Host, op: Op) -> impl Future<Output = Sent>;
    /// Sends ops the network keeps all of or none, and waits until what they do shows: none where no
    /// block took them in time, and none can any more.
    fn landed<T>(
        host: &Self::Host,
        ops: Vec<Op>,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> impl Future<Output = Result<Option<T>, Unlanded>>;
}

#[derive(Default)]
pub struct Local {
    shared: devices_sealed::Local,
    stored: RefCell<Option<Rc<Stored>>>,
    emulation: RefCell<Option<Vec<u8>>>,
    turns: room::Turns,
    afar: RefCell<BTreeMap<String, Vec<u8>>>,
    sending: futures::lock::Mutex<()>,
    lent: RefCell<BTreeMap<String, u64>>,
}

impl Local {
    pub(crate) fn may_write(&self) -> bool {
        self.shared.may_write()
    }
}

pub struct Sealed<C>(PhantomData<C>);

pub type Held<C> = mls_view::Held<Sealed<C>>;

enum Place {
    Devices { account: u64, generation: u64 },
    Room(across::Kept),
}

fn place_of<C: Client>(place: &str) -> Place {
    match devices_of(place) {
        Some((_, account, generation)) => Place::Devices {
            account,
            generation,
        },
        None => Place::Room(across::kept_as::<C>(place)),
    }
}

pub(crate) fn named_generation(row: &MlsRow) -> u64 {
    let read = mls_check::application(&row.message);
    read.map_or(0, |said| generation_of(&said.group_id))
}

async fn stored<C: Client>(host: &C::Host, held: &Held<C>) -> Result<Rc<Stored>, Error> {
    if let Some(stored) = held.local.stored.borrow().clone() {
        return Ok(stored);
    }
    let read = conversations_contract::view::stored(|asked| host.query(asked)).await?;
    let stored = Rc::new(read);
    *held.local.stored.borrow_mut() = Some(stored.clone());
    Ok(stored)
}

async fn kept<C: Client>(host: &C::Host, held: &Held<C>) -> Result<String, Error> {
    let stored = stored::<C>(host, held).await?;
    Ok(stored.program(C::PROGRAM).to_owned())
}

impl<C: Client> Groups for Sealed<C> {
    fn shared(local: &Local) -> &devices_sealed::Local {
        &local.shared
    }

    async fn named(host: &C::Host, held: &Held<C>) -> Result<String, Error> {
        kept::<C>(host, held).await
    }

    async fn keep_devices(host: &C::Host, held: &Held<C>, signer: &[u8]) -> Result<Ended, Error> {
        let _alone = devices_sealed::alone::<Self>(held).await;
        let pass = async || {
            let ended = match devices_sealed::enroll_unseen::<Self>(host, held, signer).await? {
                Ended::Within => devices::<C>(host, held, false).await?,
                outside => outside,
            };
            if ended == Ended::Within {
                account::<C>(host, held).await?;
            }
            Ok(ended)
        };
        devices_sealed::turns::<Self, _>(host, held, pass).await
    }

    async fn group_elsewhere(host: &C::Host, account: u64) -> Result<Option<(u64, Group)>, Error> {
        let asked = conversations_contract::ask::DeviceGroup {
            program: C::PROGRAM.into(),
            account,
        };
        host.query(asked).await
    }

    async fn chain_elsewhere(
        host: &C::Host,
        account: u64,
        generation: u64,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let asked = conversations_contract::ask::ArchiveChain {
            program: C::PROGRAM.into(),
            account,
            generation,
            from,
            limit,
        };
        host.query(asked).await
    }
}

impl<C: Client> Program for Sealed<C> {
    const PROGRAM: &'static str = C::PROGRAM;
    type Local = Local;
    type Host = C::Host;
    type Kept = C::Kept;
    type Keys<'a>
        = C::Keys<'a>
    where
        Self: 'a;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        match place_of::<C>(place) {
            Place::Devices { .. } => conversations_contract::group_id(chain, place),
            Place::Room(_) => C::room_group_id(chain, place),
        }
    }

    async fn open(host: &C::Host, chain: Vec<u8>, account: u64) -> Result<C::Kept, Error> {
        C::open(host, chain, account).await
    }

    fn keys<'a>(host: &'a C::Host, kept: &'a C::Kept) -> C::Keys<'a> {
        C::keys(host, kept)
    }

    async fn group(host: &C::Host, place: &str) -> Result<Option<Group>, Error> {
        let (account, generation) = match place_of::<C>(place) {
            Place::Devices {
                account,
                generation,
            } => (account, generation),
            Place::Room(room) => return room.group(host).await,
        };
        let kept = Self::group_elsewhere(host, account).await?;
        match kept.filter(|(last, _)| generation <= *last) {
            Some((last, group)) => Ok((last == generation).then_some(group)),
            None => devices_sealed::group(host, place).await,
        }
    }

    async fn welcome(host: &C::Host, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        let (account, generation) = match place_of::<C>(place) {
            Place::Devices {
                account,
                generation,
            } => (account, generation),
            Place::Room(room) => return room.welcome(host, epoch).await,
        };
        match Self::kept_elsewhere(host, account, generation).await? {
            true => {
                let asked = conversations_contract::ask::DeviceWelcome {
                    program: C::PROGRAM.into(),
                    account,
                    generation,
                    epoch,
                };
                host.query(asked).await
            }
            false => devices_sealed::welcome(host, place, epoch).await,
        }
    }

    async fn commits(
        host: &C::Host,
        place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let (account, generation) = match place_of::<C>(place) {
            Place::Devices {
                account,
                generation,
            } => (account, generation),
            Place::Room(room) => return room.commits(host, from, limit).await,
        };
        match Self::kept_elsewhere(host, account, generation).await? {
            true => {
                let asked = conversations_contract::ask::DeviceCommits {
                    program: C::PROGRAM.into(),
                    account,
                    generation,
                    from,
                    limit,
                };
                host.query(asked).await
            }
            false => devices_sealed::commits(host, place, from, limit).await,
        }
    }

    async fn key_packages(host: &C::Host, devices: Vec<Vec<u8>>) -> Result<Vec<Add>, Error> {
        let asked = conversations_contract::ask::KeyPackages {
            program: C::PROGRAM.into(),
            devices,
        };
        let offered = host.query(asked).await?;
        Ok((offered.into_iter())
            .filter_map(|(device, package)| {
                Some(Add {
                    device,
                    key_package: package?,
                })
            })
            .collect())
    }

    async fn recover(
        host: &C::Host,
        held: &Held<C>,
        place: &str,
        group: &Group,
    ) -> Result<bool, Error> {
        let Place::Room(_) = place_of::<C>(place) else {
            return Ok(false);
        };
        let Some((index, ..)) = mls_view::my_leaf(host, held, group).await? else {
            return Ok(false);
        };
        let account =
            conversations_contract::account_device(&kept::<C>(host, held).await?, held.account);
        let seated = group.leaves.get(index as usize).and_then(Option::as_ref);
        if seated.is_some_and(|leaf| leaf.device == account) {
            return archive::adopt::<C>(host, held, place, group.epoch).await;
        }
        Ok(false)
    }

    async fn hold_added(host: &C::Host, held: &Held<C>, commit: &[u8]) -> Result<bool, Error> {
        let read = mls_check::commit(commit).map_err(fault)?;
        let own = conversations_contract::credential(&held.chain, held.account);
        let mine = (read.adds.into_iter()).filter(|add| add.key_package.leaf.identity == own);
        let mut holds = false;
        let mut archives = Archives::default();
        for add in mine {
            let left = archives
                .shared_secret::<Sealed<C>>(host, held, &add.key_package_bytes)
                .await?;
            let Shared::Opened(keys) = left else {
                continue;
            };
            match held.keys(host).hold_package(keys).await {
                Ok(()) => holds = true,
                Err(refusal) if mls_keys::is_unknown(&refusal) => return Ok(false),
                Err(refusal) => return Err(refusal),
            }
        }
        Ok(holds)
    }

    async fn publish_key_packages(
        host: &C::Host,
        key_packages: Vec<Vec<u8>>,
        last_resort: Vec<u8>,
    ) -> Result<(), Error> {
        let op = Op::PublishKeyPackages {
            program: C::PROGRAM.into(),
            key_packages,
            last_resort: Some(last_resort),
        };
        C::submit(host, op).await.taken()
    }

    async fn entered(host: &C::Host, held: &Held<C>, place: &str) -> Result<(), Error> {
        match place_of::<C>(place) {
            Place::Room(_) => archive::keep::<C>(host, held, place).await,
            Place::Devices { .. } => Ok(()),
        }
    }
}

async fn offer_to_rooms<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    signer: &[u8],
) -> Result<(), Error> {
    if mls_view::offers_key_packages(host, held, signer).await? || !held.local.may_write() {
        return Ok(());
    }
    mls_view::offer_key_packages(host, held, signer).await
}

pub async fn keep_account<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    signer: &[u8],
    pressed: bool,
) -> Result<Ended, Error> {
    let entered = || pressed && emulation::<C>(held).is_some();
    if entered() {
        return Ok(Ended::Within);
    }
    let _alone = devices_sealed::alone::<Sealed<C>>(held).await;
    if entered() {
        return Ok(Ended::Within);
    }
    let pass = async || pass::<C>(host, held, signer, pressed).await;
    devices_sealed::turns::<Sealed<C>, _>(host, held, pass).await
}

async fn pass<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    signer: &[u8],
    pressed: bool,
) -> Result<Ended, Error> {
    let enrolled = devices_sealed::enroll::<Sealed<C>>(host, held, signer, pressed).await?;
    if enrolled != Ended::Within {
        *held.local.emulation.borrow_mut() = None;
        return Ok(enrolled);
    }
    if let Err(fault) = offer_to_rooms::<C>(host, held, signer).await {
        host.log(&format!("device entry: no KeyPackage offered: {fault:?}"));
    }
    let ended = devices::<C>(host, held, pressed).await;
    send_archives::<C>(host, held).await;
    let ended = ended?;
    if ended != Ended::Within {
        return Ok(ended);
    }
    if let Some(account) = account::<C>(host, held).await? {
        offer_account::<C>(host, held, account).await?;
    }
    move_seats::<C>(host, held).await?;
    send_archives::<C>(host, held).await;
    Ok(ended)
}

/// Brings this device into its account's group and leaves the account's recovery keys what they
/// open. Out of the group, it posts as no account.
async fn devices<C: Client>(host: &C::Host, held: &Held<C>, pressed: bool) -> Result<Ended, Error> {
    let ended = devices_sealed::devices::<Sealed<C>>(host, held, pressed).await;
    devices_sealed::keep_recovery::<Sealed<C>>(host, held).await;
    if matches!(ended, Ok(Ended::Waits | Ended::Taken)) {
        *held.local.emulation.borrow_mut() = None;
    }
    ended
}

pub async fn kept_by<C: Client>(host: &C::Host, held: &Held<C>) -> Result<KeptBy, Error> {
    devices_sealed::kept_by::<Sealed<C>>(host, held).await
}

pub fn emulation<C: Client>(held: &Held<C>) -> Option<Vec<u8>> {
    held.local.emulation.borrow().clone()
}

pub struct RoomPlan {
    pub plan: mls_view::Plan,
    pub live: bool,
    pub owed: bool,
    pub rotate: Option<[u8; KEY]>,
}

pub(crate) async fn unbound<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let shared = keys.shared(place.to_owned()).await?;
    Ok(shared && !keys.bound(place.to_owned()).await?)
}

async fn leaf_keys<C: Client>(
    host: &C::Host,
    accounts: Vec<u64>,
) -> Result<BTreeMap<u64, [u8; KEY]>, Error> {
    let asked = conversations_contract::ask::LeafKeys {
        program: C::PROGRAM.into(),
        accounts: accounts.clone(),
    };
    let answered = host.query(asked).await?;
    let standing = accounts.into_iter().zip(answered);
    Ok(standing
        .filter_map(|(account, key)| Some((account, key?)))
        .collect())
}

pub async fn room_plan<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
    accounts: &[u64],
) -> Result<RoomPlan, Error> {
    let mut targets = mls_view::targets_of::<Sealed<C>>(host, accounts, &PEOPLE).await?;
    mls_view::keep_seat(host, held, place, group, &mut targets).await?;
    let keys = held.keys(host);
    let own = keys.leaf(place.to_owned()).await?;
    let shared = keys.shared(place.to_owned()).await?;
    let mut wanted = Vec::new();
    let mut live = false;
    let mut own_key = None;
    let kept = kept::<C>(host, held).await?;
    let standing = leaf_keys::<C>(host, targets.keys().copied().collect()).await?;
    let device_key = keys.signature_key().await?;
    for (account, devices) in targets {
        let mine = account == held.account;
        let key = standing.get(&account).copied();
        let moved = moved::<C>(host, &kept, group, account, key, mine && shared).await?;
        if mine {
            live = match (shared, &moved) {
                (false, _) => holds_any(&keys, &devices).await?,
                (true, Some(leaf)) => keys.holds_key(leaf.mls_signature_key).await?,
                (true, None) => false,
            };
            own_key = moved.as_ref().map(|leaf| leaf.mls_signature_key);
        }
        let devices = match &moved {
            Some(_) => seats_kept(group, devices, mine && shared, device_key),
            None => devices,
        };
        wanted.extend(devices.into_iter().map(|target| mls_member::Target {
            device: target.device,
            mls_signature_key: target.mls_signature_key,
        }));
        wanted.extend(moved);
    }
    let (mut removes, mut leafless) = mls_member::changes(group, &wanted);
    removes.retain(|index| Some(*index) != own);
    let seated = (own.and_then(|index| group.leaves.get(index as usize))).and_then(Option::as_ref);
    let rotate = match (seated, own_key) {
        (Some(leaf), Some(key)) if shared && leaf.mls_signature_key != key => Some(key),
        _ => None,
    };
    if let Some(leaf) = seated.filter(|_| rotate.is_some()) {
        leafless.retain(|device| *device != leaf.device);
    }
    let adds = match leafless.is_empty() {
        true => Vec::new(),
        false => <Sealed<C> as Program>::key_packages(host, leafless).await?,
    };
    let plan = mls_view::Plan { adds, removes };
    let owed = !plan.is_empty() || rotate.is_some() || unbound::<C>(host, held, place).await?;
    Ok(RoomPlan {
        plan,
        live,
        owed,
        rotate,
    })
}

/// Why nobody is left who could let this device into the group of a place it is not in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// No seat in it stands, so whoever finds it so starts the next.
    NoSeat,
    /// The account's own seat stands in it, on a key this device holds, and the account has no other
    /// device: an app on a copy of this computer may read by it. Nothing tells that from a device that
    /// was restored ([`Ended::Taken`]), so its person's press starts the next, and nothing else does.
    OwnSeat,
}

/// Whether nobody is left who could let this device, which is not in it, into the group. Where its
/// account has a seat there, no reader adds the account again: only another of its devices hands on
/// the state to read by. Where it has none, whoever holds a seat on a key that stands adds it.
async fn lost<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
    accounts: &[u64],
) -> Result<Option<Lost>, Error> {
    let keys = held.keys(host);
    let another_window_read_past_it = keys.epoch(place.to_owned()).await? > Some(group.epoch);
    if another_window_read_past_it {
        return Ok(None);
    }
    let targets = mls_view::targets_of::<Sealed<C>>(host, accounts, &PEOPLE).await?;
    if let Some((_, _, false)) = mls_view::my_leaf(host, held, group).await? {
        let device_key = keys.signature_key().await?;
        let mut mine = targets.get(&held.account).into_iter().flatten();
        let is_alone = mine.all(|device| device.mls_signature_key == device_key);
        return Ok(is_alone.then_some(Lost::OwnSeat));
    }
    let standing = leaf_keys::<C>(host, targets.keys().copied().collect()).await?;
    let has_a_seat_that_stands = (group.leaves.iter().flatten())
        .any(|leaf| standing.get(&leaf.account) == Some(&leaf.mls_signature_key));
    let has_no_seat = !has_a_seat_that_stands && !mls_view::still_open(group, &targets);
    Ok(has_no_seat.then_some(Lost::NoSeat))
}

fn seats_kept(
    group: &Group,
    devices: Vec<Target>,
    by_account_leaf: bool,
    device_key: [u8; 32],
) -> Vec<Target> {
    let seated =
        |target: &Target| (group.leaves.iter().flatten()).any(|leaf| leaf.device == target.device);
    let own = |target: &Target| by_account_leaf && target.mls_signature_key == device_key;
    let kept = devices.into_iter();
    kept.filter(|target| seated(target) && !own(target))
        .collect()
}

async fn holds_any<K: Keys>(keys: &K, devices: &[Target]) -> Result<bool, Error> {
    for target in devices {
        if keys.holds_key(target.mls_signature_key).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn moved<C: Client>(
    host: &C::Host,
    kept: &str,
    group: &Group,
    account: u64,
    key: Option<[u8; KEY]>,
    in_place: bool,
) -> Result<Option<mls_member::Target>, Error> {
    let Some(mls_signature_key) = key else {
        return Ok(None);
    };
    let leaf = mls_member::Target {
        device: conversations_contract::account_device(kept, account),
        mls_signature_key,
    };
    let seated = (group.leaves.iter().flatten()).any(|seated| {
        seated.device == leaf.device && seated.mls_signature_key == leaf.mls_signature_key
    });
    if in_place || seated {
        return Ok(Some(leaf));
    }
    let offered = <Sealed<C> as Program>::key_packages(host, vec![leaf.device.clone()]).await?;
    Ok((!offered.is_empty()).then_some(leaf))
}

pub fn upload_label(devices: &str, epoch: u64) -> String {
    format!("account upload {devices} {epoch}")
}

/// The account's group as this device stands in it, and the account's key where it holds it.
struct Emulated {
    devices: String,
    generation: u64,
    emulation: Vec<u8>,
    key: Option<[u8; KEY]>,
}

async fn account<C: Client>(host: &C::Host, held: &Held<C>) -> Result<Option<Emulated>, Error> {
    let Some((devices, generation)) = held.local.shared.standing() else {
        return Ok(None);
    };
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let emulated = keys.emulate(devices.clone()).await;
    turn.end().await?;
    let emulation = emulated?;
    let key = devices_sealed::account_key::<Sealed<C>>(host, held, &devices, generation).await?;
    *held.local.emulation.borrow_mut() = key.map(|_| emulation.clone());
    share::<C>(host, held, &devices, generation).await?;
    devices_sealed::share_archives::<Sealed<C>>(host, held, &devices, generation).await?;
    Ok(Some(Emulated {
        devices,
        generation,
        emulation,
        key,
    }))
}

async fn offer_account<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    account: Emulated,
) -> Result<(), Error> {
    retain_uploads::<C>(host, held).await?;
    let Some(key) = account.key else {
        return Ok(());
    };
    let at = (account.devices.as_str(), account.generation);
    publish_account_packages::<C>(host, held, at, &key, &account.emulation).await
}

async fn secret_kept_before_identity<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    archives: &mut Archives,
    key: &[u8; KEY],
) -> Result<Option<Vec<u8>>, Error> {
    let asked = conversations_contract::ask::AccountKey {
        program: C::PROGRAM.into(),
        account: held.account,
    };
    let Some(row) = (host.query(asked).await?).filter(|row| row.mls_signature_key == *key) else {
        return Ok(None);
    };
    let Some((_, _, generation)) = devices_of(&row.devices) else {
        return Ok(None);
    };
    let label = account_key_label(&row.devices, row.epoch);
    archives
        .opened_form::<Sealed<C>>(host, held, (generation, row.epoch), &label, &row.sealed)
        .await
}

async fn hold_seat_key<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    archives: &mut Archives,
    key: &[u8; KEY],
) -> Result<bool, Error> {
    let keys = held.keys(host);
    if keys.holds_key(*key).await? {
        return Ok(true);
    }
    let secret = match archives.shared_secret::<Sealed<C>>(host, held, key).await? {
        Shared::Opened(secret) => Some(secret),
        Shared::Unkept | Shared::Unopenable => {
            secret_kept_before_identity::<C>(host, held, archives, key).await?
        }
    };
    match secret {
        Some(secret) => Ok(hold_account_key(&keys, secret).await? == *key),
        None => Ok(false),
    }
}

async fn move_seats<C: Client>(host: &C::Host, held: &Held<C>) -> Result<(), Error> {
    let mut after = None;
    loop {
        let asked = conversations_contract::ask::OldSeats {
            program: C::PROGRAM.into(),
            after,
            limit: PAGE,
        };
        let (seats, next) = host.query(asked).await?;
        let mut archives = Archives::default();
        let mut held_keys = BTreeMap::new();
        for seat in &seats {
            if let Entry::Vacant(slot) = held_keys.entry(seat.mls_signature_key) {
                slot.insert(
                    hold_seat_key::<C>(host, held, &mut archives, &seat.mls_signature_key).await?,
                );
            }
        }
        let movable = |seat: &&AccountSeat| held_keys[&seat.mls_signature_key];
        if seats.iter().any(|seat| movable(&seat)) && !held.local.may_write() {
            return Ok(());
        }
        let moves = seats.iter().filter(movable).map(|seat| async move {
            let place = C::place(&seat.resource);
            if let Err(fault) = commit::<C>(host, held, &place).await {
                let room = seat.resource.key();
                host.log(&format!("account leaf: {room} is not moved: {fault:?}"));
            }
        });
        futures::future::join_all(moves).await;
        match next {
            Some(_) => after = next,
            None => return Ok(()),
        }
    }
}

fn share_cursor(name: &[u8; KEY]) -> String {
    format!("share/{}", hex(name))
}

async fn share<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    devices: &str,
    generation: u64,
) -> Result<(), Error> {
    let keys = held.keys(host);
    for emulation in keys.emulations().await? {
        let name = mls_member::share_name(&emulation).map_err(refused)?;
        let cursor = share_cursor(&name);
        if keys.cursor(cursor.clone()).await? != 0 {
            continue;
        }
        if !held.local.may_write() {
            return Ok(());
        }
        let state = keys.share(emulation.clone()).await?;
        share_secret::<Sealed<C>>(host, held, (devices, generation), &emulation, &state).await?;
        let turn = keys.turn().await?;
        let marked = keys.read_to(cursor, 1).await;
        turn.end().await?;
        marked?;
    }
    Ok(())
}

async fn shared_state<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    archives: &mut Archives,
    emulation: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    match archives
        .shared_secret::<Sealed<C>>(host, held, emulation)
        .await?
    {
        Shared::Opened(state) => Ok(Some(state)),
        Shared::Unopenable => Ok(None),
        Shared::Unkept => Ok(held.keys(host).share(emulation.to_vec()).await.ok()),
    }
}

fn uploads_cursor(kept: &str) -> String {
    format!("pool uploads/{kept}")
}

async fn retain_uploads<C: Client>(host: &C::Host, held: &Held<C>) -> Result<(), Error> {
    let kept = kept::<C>(host, held).await?;
    let keys = held.keys(host);
    let cursor = uploads_cursor(&kept);
    let asked = conversations_contract::ask::PoolUploads {
        program: C::PROGRAM.into(),
        account: held.account,
        from: keys.cursor(cursor.clone()).await?,
        limit: PAGE,
    };
    let mut archives = Archives::default();
    let mut uploads = Vec::new();
    for (n, upload) in host.query(asked).await? {
        let devices = devices_place(&kept, held.account, upload.generation);
        let label = upload_label(&devices, upload.epoch);
        let at = (upload.generation, upload.epoch);
        let plain = archives
            .opened::<Sealed<C>>(host, held, at, &label, &upload.sealed)
            .await?;
        uploads.push((n, devices, plain));
    }
    retain::<C>(host, held, &cursor, uploads).await?;
    let Some((generation, _)) = Sealed::<C>::group_elsewhere(host, held.account).await? else {
        return Ok(());
    };
    let devices = devices_place(&kept, held.account, generation);
    let cursor = format!("account uploads/{kept}");
    let asked = conversations_contract::ask::AccountUploads {
        program: C::PROGRAM.into(),
        account: held.account,
        from: keys.cursor(cursor.clone()).await?,
        limit: PAGE,
    };
    let mut archives = Archives::default();
    let mut uploads = Vec::new();
    for (n, epoch, sealed) in host.query(asked).await? {
        let label = upload_label(&devices, epoch);
        let plain = archives
            .opened::<Sealed<C>>(host, held, (generation, epoch), &label, &sealed)
            .await?;
        uploads.push((n, devices.clone(), plain));
    }
    retain::<C>(host, held, &cursor, uploads).await
}

async fn retain<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    cursor: &str,
    uploads: Vec<(u64, String, Option<Vec<u8>>)>,
) -> Result<(), Error> {
    if uploads.is_empty() {
        return Ok(());
    }
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let retained = async {
        let read = keys.cursor(cursor.to_owned()).await?;
        let unread = uploads.into_iter().filter(|(n, ..)| *n >= read);
        let mut one_waits_for_an_update = false;
        for (n, devices, upload) in unread {
            let retained = match upload {
                Some(upload) => keys.retain(devices, upload).await,
                None => Ok(()),
            };
            if let Err(refusal) = retained {
                host.log(&format!("{cursor}: {n} is not taken: {refusal:?}"));
                one_waits_for_an_update |= mls_keys::is_of_a_later_form(&refusal);
            }
            if !one_waits_for_an_update {
                keys.read_to(cursor.to_owned(), n + 1).await?;
            }
        }
        Ok::<_, Error>(())
    }
    .await;
    turn.end().await?;
    retained
}

async fn publish_account_packages<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    (devices, generation): (&str, u64),
    key: &[u8; KEY],
    emulation: &[u8],
) -> Result<(), Error> {
    let keys = held.keys(host);
    let epoch = (keys.epoch(devices.to_owned()).await?)
        .ok_or_else(|| fault(format!("this device holds no group of {devices}")))?;
    let asked = conversations_contract::ask::AccountPool {
        program: C::PROGRAM.into(),
        account: held.account,
    };
    let pool = host.query(asked).await?;
    let tagged = pool.is_some_and(|pool| pool.generation == generation && pool.epoch == epoch);
    let device =
        conversations_contract::account_device(&kept::<C>(host, held).await?, held.account);
    let offered = <Sealed<C> as Program>::key_packages(host, vec![device]).await?;
    let one_time = match offered.into_iter().next() {
        Some(offer) => keys.last_resort(offer.key_package).await? == Some(false),
        None => false,
    };
    let asked = conversations_contract::ask::LastResort {
        program: C::PROGRAM.into(),
        account: held.account,
    };
    let reusable = host.query(asked).await?.is_some();
    let offers = tagged && one_time;
    let has_nothing_to_publish = (offers && reusable) || !held.local.may_write();
    if has_nothing_to_publish {
        return Ok(());
    }
    let turn = keys.turn().await?;
    let made = async {
        let count = mls_view::KEY_PACKAGES as u32;
        let (key, emulation) = (*key, emulation.to_vec());
        let made = match keys.account_packages(key, emulation.clone(), count).await {
            Ok(made) => {
                let reusable = (made.last_resort, made.last_resort_keys);
                (made.one_time, Some(reusable), made.upload)
            }
            Err(refusal) if !mls_keys::is_unknown(&refusal) => return Err(refusal),
            Err(_) if offers => return Ok(None),
            Err(_) => {
                let (one_time, upload) = keys.account_key_packages(key, emulation, count).await?;
                (one_time, None, upload)
            }
        };
        let (key_packages, reusable, upload) = made;
        let archive = archive_key(&keys, devices).await?;
        let upload = seal(&archive, &upload_label(devices, epoch), &upload)?;
        Ok(Some((key_packages, reusable, upload)))
    }
    .await;
    turn.end().await?;
    let Some((key_packages, reusable, upload)) = made? else {
        return Ok(());
    };
    if let Some((package, keys)) = &reusable {
        share_secret::<Sealed<C>>(host, held, (devices, generation), package, keys).await?;
    }
    let op = Op::PublishAccountKeyPackages {
        program: C::PROGRAM.into(),
        key_packages,
        last_resort: reusable.map(|(package, _)| package),
        upload,
    };
    C::submit(host, op).await.taken()
}
