//! A client's side of conversations' sealed conversations over mls-view: each room's group as its
//! people use it (`room`), both groups of one between two networks (`across`), the account's device
//! group and one leaf in each room, the `archive` its devices open rooms from, and `recovery`.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::marker::PhantomData;
use std::rc::Rc;

use conversations_contract::view::Stored;
use conversations_contract::{AccountSeat, Group, Leaf, MlsRow, Op, Resource, generation_of};
use error::Error;
use mls_keys::{Ending, Keys, Store};
use mls_member::form;
use mls_view::{Add, Device, Program, Target, fault, refused};

mod across;
mod archive;
mod holder;
#[cfg(feature = "view")]
mod in_view;
mod recovery;
mod room;

#[cfg(test)]
mod tests;

pub use across::{Afar, Crossing, PeerKeys, group_there, peer, reach};
pub use archive::{History, row_label, send_archives};
pub use holder::Holder;
#[cfg(feature = "view")]
pub use in_view::{Entering, landed, submit};
pub use room::{
    Opened, Post, Posted, Readers, Standing, Words, commit, group, kept_posts, named, open_posts,
    post, read, read_on, restart, seal as seal_room,
};

pub const ARCHIVE_LABEL: &str = "conversations archive";
const KEY: usize = 32;
const NONCE: usize = 24;
const PAGE: u32 = 200;
const CARRIED: usize = 8 + 8 + KEY;
const PASS: &str = "account/pass";

type Targets = BTreeMap<u64, Vec<Target>>;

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
    fn landed<T>(
        host: &Self::Host,
        op: Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> impl Future<Output = Result<Option<T>, Error>>;
}

#[derive(Default)]
pub struct Local {
    devices: RefCell<Option<(String, u64)>>,
    stored: RefCell<Option<Rc<Stored>>>,
    emulation: RefCell<Option<Vec<u8>>>,
    turns: room::Turns,
    afar: RefCell<BTreeMap<String, Vec<u8>>>,
    sending: futures::lock::Mutex<()>,
    recovered: RefCell<Option<Vec<mls_view::recovery::Opened>>>,
    pass: futures::lock::Mutex<()>,
    enrolled: RefCell<Option<Vec<u8>>>,
    writes: Cell<bool>,
    owes: Cell<bool>,
    lent: RefCell<BTreeMap<String, u64>>,
}

impl Local {
    pub(crate) fn may_write(&self) -> bool {
        let may = self.writes.get();
        if !may {
            self.owes.set(true);
        }
        may
    }
}

pub struct Sealed<C>(PhantomData<C>);

pub type Held<C> = mls_view::Held<Sealed<C>>;

pub fn devices_place(program: &str, account: u64, generation: u64) -> String {
    format!("devices/{program}/{account}/{generation}")
}

enum Place {
    Devices {
        program: String,
        account: u64,
        generation: u64,
    },
    Room(across::Kept),
}

fn devices_of(place: &str) -> Option<(String, u64, u64)> {
    let (rest, generation) = place.strip_prefix("devices/")?.rsplit_once('/')?;
    let (program, account) = rest.rsplit_once('/')?;
    let (account, generation) = (account.parse().ok()?, generation.parse().ok()?);
    let named = devices_place(program, account, generation) == place;
    named.then(|| (program.to_owned(), account, generation))
}

fn place_of<C: Client>(place: &str) -> Place {
    match devices_of(place) {
        Some((program, account, generation)) => Place::Devices {
            program,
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

async fn kept_group<C: Client>(
    host: &C::Host,
    account: u64,
) -> Result<Option<(u64, Group)>, Error> {
    let asked = conversations_contract::ask::DeviceGroup {
        program: C::PROGRAM.into(),
        account,
    };
    host.query(asked).await
}

async fn is_kept<C: Client>(host: &C::Host, account: u64, generation: u64) -> Result<bool, Error> {
    let kept = kept_group::<C>(host, account).await?;
    Ok(kept.is_some_and(|(last, _)| generation <= last))
}

async fn device_group<H: Device>(
    host: &H,
    program: &str,
    account: u64,
) -> Result<Option<identity_contract::DeviceGroup>, Error> {
    let asked = identity_contract::ask::DeviceGroup {
        program: program.into(),
        account,
    };
    host.query(asked).await
}

fn as_group(account: u64, group: identity_contract::DeviceGroup) -> Group {
    let leaves = (group.leaves.into_iter())
        .map(|leaf| {
            leaf.map(|leaf| Leaf {
                device: leaf.key,
                account,
                mls_signature_key: leaf.mls_signature_key,
                added: leaf.added,
                rejoining: false,
            })
        })
        .collect();
    Group {
        group_id: group.group_id,
        epoch: group.epoch,
        leaves,
        behind: group.behind,
        seated: vec![account],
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
        let (program, account, generation) = match place_of::<C>(place) {
            Place::Devices {
                program,
                account,
                generation,
            } => (program, account, generation),
            Place::Room(room) => return room.group(host).await,
        };
        if is_kept::<C>(host, account, generation).await? {
            let kept = kept_group::<C>(host, account).await?;
            return Ok(kept
                .filter(|(last, _)| *last == generation)
                .map(|(_, group)| group));
        }
        let now = device_group(host, &program, account).await?;
        Ok(now
            .filter(|group| group.generation == generation)
            .map(|group| as_group(account, group)))
    }

    async fn welcome(host: &C::Host, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        let (program, account, generation) = match place_of::<C>(place) {
            Place::Devices {
                program,
                account,
                generation,
            } => (program, account, generation),
            Place::Room(room) => return room.welcome(host, epoch).await,
        };
        match is_kept::<C>(host, account, generation).await? {
            true => {
                let asked = conversations_contract::ask::DeviceWelcome {
                    program: C::PROGRAM.into(),
                    account,
                    generation,
                    epoch,
                };
                host.query(asked).await
            }
            false => {
                let asked = identity_contract::ask::DeviceGroupWelcome {
                    program,
                    account,
                    generation,
                    epoch,
                };
                host.query(asked).await
            }
        }
    }

    async fn commits(
        host: &C::Host,
        place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let (program, account, generation) = match place_of::<C>(place) {
            Place::Devices {
                program,
                account,
                generation,
            } => (program, account, generation),
            Place::Room(room) => return room.commits(host, from, limit).await,
        };
        match is_kept::<C>(host, account, generation).await? {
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
            false => {
                let asked = identity_contract::ask::DeviceGroupCommits {
                    program,
                    account,
                    generation,
                    from,
                    limit,
                };
                host.query(asked).await
            }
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
        for add in mine {
            let left = shared_secret::<C>(host, held, &add.key_package_bytes).await?;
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

pub fn chain_label(devices: &str, epoch: u64) -> String {
    format!("archive chain {devices} {epoch}")
}

fn as_key(bytes: Vec<u8>) -> Result<[u8; KEY], Error> {
    bytes
        .try_into()
        .map_err(|_| fault("an archive key is not 32 bytes"))
}

pub async fn archive_key<K: Keys>(keys: &K, devices: &str) -> Result<[u8; KEY], Error> {
    let label = ARCHIVE_LABEL.to_owned();
    as_key(keys.export(devices.to_owned(), label, KEY as u32).await?)
}

pub async fn next_archive_key<K: Keys>(keys: &K, devices: &str) -> Result<[u8; KEY], Error> {
    let label = ARCHIVE_LABEL.to_owned();
    as_key(
        keys.export_pending(devices.to_owned(), label, KEY as u32)
            .await?,
    )
}

pub fn seal(key: &[u8; KEY], label: &str, plain: &[u8]) -> Result<Vec<u8>, Error> {
    let nonce =
        mls_member::random::bytes::<NONCE>().ok_or_else(|| fault("no randomness seeded"))?;
    mls_member::kept::seal(key, nonce, label, plain).ok_or_else(|| fault("could not seal"))
}

pub fn open(key: &[u8; KEY], label: &str, sealed: &[u8]) -> Option<Vec<u8>> {
    mls_member::kept::open(key, label, sealed)
}

pub fn walk(
    devices: &str,
    key: [u8; KEY],
    from: u64,
    to: u64,
    links: &BTreeMap<u64, Vec<u8>>,
) -> Option<[u8; KEY]> {
    let mut key = key;
    for epoch in ((to + 1)..=from).rev() {
        let opened = open(&key, &chain_label(devices, epoch), links.get(&epoch)?)?;
        key = opened.try_into().ok()?;
    }
    Some(key)
}

pub fn carried(generation: u64, epoch: u64, key: &[u8; KEY]) -> Vec<u8> {
    [
        generation.to_le_bytes().as_slice(),
        &epoch.to_le_bytes(),
        key,
    ]
    .concat()
}

fn uncarried(bytes: &[u8]) -> Option<(u64, u64, [u8; KEY])> {
    if bytes.len() != CARRIED {
        return None;
    }
    let (generation, rest) = bytes.split_at(8);
    let (epoch, key) = rest.split_at(8);
    let generation = u64::from_le_bytes(generation.try_into().ok()?);
    let epoch = u64::from_le_bytes(epoch.try_into().ok()?);
    Some((generation, epoch, key.try_into().ok()?))
}

pub fn carry_open(
    first: &[u8; KEY],
    devices: &str,
    sealed: &[u8],
) -> Option<(u64, u64, [u8; KEY])> {
    uncarried(&open(first, &chain_label(devices, 0), sealed)?)
}

async fn found<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    generation: u64,
) -> Result<bool, Error> {
    if !held.local.may_write() {
        return Ok(false);
    }
    let place = devices_place(kept, held.account, generation);
    let keys = held.keys(host);
    let earlier = newest_held::<C>(host, held, kept, generation).await?;
    let turn = keys.turn().await?;
    let made = founded(&keys, &place, earlier).await;
    turn.end().await?;
    let chain = made?;
    let op = identity_contract::Op::FoundDeviceGroup {
        program: kept.into(),
        generation,
        chain,
    };
    if let Err(refusal) = host.submit(op).await {
        let now = device_group(host, kept, held.account).await?;
        let there = now.filter(|now| now.generation >= generation);
        let taken = there.is_some();
        let here = match there.filter(|now| now.generation == generation) {
            Some(now) => {
                let group = as_group(held.account, now);
                (mls_view::my_leaf(host, held, &group).await?).is_some()
            }
            None => false,
        };
        if !here {
            let turn = keys.turn().await?;
            let forgot = keys.forget(place).await;
            turn.end().await?;
            forgot?;
            return match taken {
                true => Ok(false),
                false => Err(refusal),
            };
        }
    }
    *held.local.devices.borrow_mut() = Some((place, generation));
    Ok(true)
}

async fn newest_held<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    before: u64,
) -> Result<Option<(u64, Archive)>, Error> {
    for generation in (0..before).rev() {
        if let Some(archive) = held_archive::<C>(host, held, kept, generation).await? {
            return Ok(Some((generation, archive)));
        }
    }
    Ok(None)
}

async fn founded<K: Keys>(
    keys: &K,
    place: &str,
    earlier: Option<(u64, Archive)>,
) -> Result<Vec<u8>, Error> {
    if keys.epoch(place.to_owned()).await?.is_none() {
        keys.found(place.to_owned()).await?;
    }
    let Some((generation, (epoch, key))) = earlier else {
        return Ok(Vec::new());
    };
    let first = archive_key(keys, place).await?;
    seal(
        &first,
        &chain_label(place, 0),
        &carried(generation, epoch, &key),
    )
}

fn others_live(group: &Group, mine: Option<u32>, targets: &Targets) -> bool {
    let (removes, _) = mls_view::changes(group, targets);
    (group.leaves.iter().enumerate()).any(|(index, leaf)| {
        let index = index as u32;
        leaf.is_some() && Some(index) != mine && !removes.contains(&index)
    })
}

async fn offer<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    targets: &Targets,
) -> Result<(), Error> {
    let keys = held.keys(host);
    let key = keys.signature_key().await?;
    let mut mine = targets.get(&held.account).into_iter().flatten();
    let Some(device) = mine.find(|target| target.mls_signature_key == key) else {
        return Ok(());
    };
    let asked = identity_contract::ask::DeviceKeyPackages {
        program: kept.into(),
        devices: vec![device.device.clone()],
    };
    let offered = (host.query(asked).await?.into_iter().next()).and_then(|(_, package)| package);
    let one_time = match offered {
        Some(package) => keys.last_resort(package).await? == Some(false),
        None => false,
    };
    if one_time || !held.local.may_write() {
        return Ok(());
    }
    let turn = keys.turn().await?;
    let made = keys.key_packages(mls_view::KEY_PACKAGES as u32).await;
    turn.end().await?;
    let (key_packages, last_resort) = made?;
    let op = identity_contract::Op::PublishDeviceKeyPackages {
        program: kept.into(),
        key_packages,
        last_resort: Some(last_resort),
    };
    host.submit(op).await
}

async fn device_packages<H: Device>(
    host: &H,
    kept: &str,
    devices: Vec<Vec<u8>>,
) -> Result<Vec<Vec<u8>>, Error> {
    if devices.is_empty() {
        return Ok(Vec::new());
    }
    let asked = identity_contract::ask::DeviceKeyPackages {
        program: kept.into(),
        devices,
    };
    let offered = host.query(asked).await?.into_iter();
    Ok(offered.filter_map(|(_, package)| package).collect())
}

async fn enroll<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    signer: &[u8],
    pressed: bool,
) -> Result<bool, Error> {
    if !mls_view::enrolled(host, held, signer).await? {
        let had_entered = held.local.enrolled.borrow().as_deref() == Some(signer);
        let another_app_took_the_entry = had_entered && !pressed;
        if another_app_took_the_entry {
            return Ok(false);
        }
        if !held.local.may_write() {
            return Ok(false);
        }
        mls_view::publish_entry(host, held).await?;
    }
    *held.local.enrolled.borrow_mut() = Some(signer.to_vec());
    if let Err(fault) = offer_to_rooms::<C>(host, held, signer).await {
        host.log(&format!("device entry: no KeyPackage offered: {fault:?}"));
    }
    Ok(true)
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
) -> Result<bool, Error> {
    let entered = || pressed && emulation::<C>(held).is_some();
    if entered() {
        return Ok(true);
    }
    let _pass = held.local.pass.lock().await;
    if entered() {
        return Ok(true);
    }
    let only_window = !host.shares_turns().await;
    let read = pass::<C>(host, held, signer, pressed, only_window).await;
    if !held.local.owes.get() {
        return read;
    }
    let turn = host.turn(PASS).await?;
    let kept = pass::<C>(host, held, signer, pressed, true).await;
    drop(turn);
    kept
}

async fn pass<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    signer: &[u8],
    pressed: bool,
    writes: bool,
) -> Result<bool, Error> {
    held.local.writes.set(writes);
    held.local.owes.set(false);
    if !enroll::<C>(host, held, signer, pressed).await? {
        *held.local.devices.borrow_mut() = None;
        *held.local.emulation.borrow_mut() = None;
        return Ok(false);
    }
    let within = devices::<C>(host, held, pressed).await;
    recovery::keep::<C>(host, held).await;
    send_archives::<C>(host, held).await;
    if !within? {
        return Ok(false);
    }
    account::<C>(host, held).await?;
    move_seats::<C>(host, held).await?;
    send_archives::<C>(host, held).await;
    Ok(true)
}

async fn devices<C: Client>(host: &C::Host, held: &Held<C>, pressed: bool) -> Result<bool, Error> {
    let kept = kept::<C>(host, held).await?;
    let kinds = [identity_contract::DeviceKind::Person];
    let targets = mls_view::targets_of::<Sealed<C>>(host, &[held.account], &kinds).await?;
    let within = match device_group(host, &kept, held.account).await? {
        Some(now) => keep::<C>(host, held, &kept, pressed, now, &targets).await?,
        None => migrate::<C>(host, held, &kept).await?,
    };
    if let Err(fault) = offer::<C>(host, held, &kept, &targets).await {
        host.log(&format!("device group: no KeyPackage offered: {fault:?}"));
    }
    Ok(within)
}

/// What [`devices`] keeps an account's device group by: while it stays as it was read, there is
/// nothing new to keep.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptBy {
    key: [u8; KEY],
    targets: Targets,
    group: Option<identity_contract::DeviceGroup>,
    before_identity: Option<(u64, u64)>,
    offered: Vec<Vec<u8>>,
}

pub async fn kept_by<C: Client>(host: &C::Host, held: &Held<C>) -> Result<KeptBy, Error> {
    let key = held.keys(host).signature_key().await?;
    let kept = kept::<C>(host, held).await?;
    let kinds = [identity_contract::DeviceKind::Person];
    let targets = mls_view::targets_of::<Sealed<C>>(host, &[held.account], &kinds).await?;
    let group = device_group(host, &kept, held.account).await?;
    let before_identity = match &group {
        Some(_) => None,
        None => kept_group::<C>(host, held.account)
            .await?
            .map(|(generation, group)| (generation, group.epoch)),
    };
    let devices = (targets.values().flatten())
        .map(|target| target.device.clone())
        .collect();
    Ok(KeptBy {
        key,
        offered: device_packages(host, &kept, devices).await?,
        targets,
        group,
        before_identity,
    })
}

async fn migrate<C: Client>(host: &C::Host, held: &Held<C>, kept: &str) -> Result<bool, Error> {
    let Some((generation, group)) = kept_group::<C>(host, held.account).await? else {
        return found::<C>(host, held, kept, 0).await;
    };
    let place = devices_place(kept, held.account, generation);
    if let Err(fault) = mls_view::follow(host, held, &place, &group).await {
        host.log(&format!(
            "device group: {place} is not followed to its end: {fault:?}"
        ));
    }
    found::<C>(host, held, kept, generation + 1).await
}

async fn keep<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    pressed: bool,
    mut now: identity_contract::DeviceGroup,
    targets: &Targets,
) -> Result<bool, Error> {
    let (place, generation, group) = loop {
        let read = (now.generation, now.epoch);
        let place = devices_place(kept, held.account, now.generation);
        let group = as_group(held.account, now);
        if mls_view::follow(host, held, &place, &group).await? {
            break (place, read.0, group);
        }
        let newest = device_group(host, kept, held.account).await?;
        now = newest.ok_or_else(|| fault("the account's device group is gone"))?;
        if (now.generation, now.epoch) != read {
            continue;
        }
        let mine = mls_view::my_leaf(host, held, &group).await?;
        if !pressed && others_live(&group, mine.map(|(index, ..)| index), targets) {
            *held.local.devices.borrow_mut() = None;
            *held.local.emulation.borrow_mut() = None;
            return Ok(false);
        }
        return found::<C>(host, held, kept, read.0 + 1).await;
    };
    *held.local.devices.borrow_mut() = Some((place.clone(), generation));
    let mut seats = targets.clone();
    mls_view::keep_seat(host, held, &place, &group, &mut seats).await?;
    let (removes, leafless) = mls_view::changes(&group, &seats);
    let adds = device_packages(host, kept, leafless).await?;
    let keys = held.keys(host);
    let unchanged = adds.is_empty() && removes.is_empty();
    let advertised = keys.advertises(place.clone()).await?;
    let settled = unchanged && advertised && !group.behind;
    if settled || !held.local.may_write() {
        return Ok(true);
    }
    let turn = keys.turn().await?;
    let proposed = async {
        let current = archive_key(&keys, &place).await?;
        let (commit, welcome) = match unchanged && !advertised {
            true => keys.advertise(place.clone()).await?,
            false => keys.propose(place.clone(), adds, removes).await?,
        };
        let next = next_archive_key(&keys, &place).await?;
        let chain = seal(&next, &chain_label(&place, group.epoch + 1), &current)?;
        Ok::<_, Error>((commit, welcome, chain))
    }
    .await;
    turn.end().await?;
    let (commit, welcome, chain) = proposed?;
    let op = identity_contract::Op::CommitDeviceGroup {
        program: kept.into(),
        commit,
        welcome,
        chain,
    };
    host.submit(op).await?;
    if let Some(now) = device_group(host, kept, held.account).await? {
        let group = as_group(held.account, now);
        mls_view::follow(host, held, &place, &group).await?;
    }
    Ok(true)
}

async fn chain<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    generation: u64,
    from: u64,
    to: u64,
) -> Result<BTreeMap<u64, Vec<u8>>, Error> {
    let kept_here = is_kept::<C>(host, held.account, generation).await?;
    let mut links = BTreeMap::new();
    let mut next = from;
    while next <= to {
        let limit = PAGE.min(u32::try_from(to - next + 1).unwrap_or(PAGE));
        let page = match kept_here {
            true => {
                let asked = conversations_contract::ask::ArchiveChain {
                    program: C::PROGRAM.into(),
                    account: held.account,
                    generation,
                    from: next,
                    limit,
                };
                host.query(asked).await?
            }
            false => {
                let asked = identity_contract::ask::DeviceGroupChain {
                    program: kept.into(),
                    account: held.account,
                    generation,
                    from: next,
                    limit,
                };
                host.query(asked).await?
            }
        };
        let Some(&(last, _)) = page.last() else {
            break;
        };
        links.extend(page);
        next = last + 1;
    }
    Ok(links)
}

async fn descend<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    generation: u64,
    top: [u8; KEY],
    from: u64,
    to: u64,
) -> Result<Option<[u8; KEY]>, Error> {
    let links = chain::<C>(host, held, kept, generation, to + 1, from).await?;
    let devices = devices_place(kept, held.account, generation);
    let reached = walk(&devices, top, from, to, &links);
    if reached.is_none() {
        host.log(&format!(
            "device group: {devices}'s archive chain does not open from epoch {from} to {to}"
        ));
    }
    Ok(reached)
}

type Archive = (u64, [u8; KEY]);

async fn held_archive<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    generation: u64,
) -> Result<Option<Archive>, Error> {
    let keys = held.keys(host);
    let place = devices_place(kept, held.account, generation);
    let own = match keys.epoch(place.clone()).await? {
        Some(epoch) => Some((epoch, archive_key(&keys, &place).await?)),
        None => None,
    };
    Ok(own.max(recovery::opened::<C>(host, held, generation).await?))
}

async fn shared_archive<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    generation: u64,
    reached: &BTreeMap<u64, Archive>,
) -> Result<Option<Archive>, Error> {
    let place = devices_place(kept, held.account, generation);
    let Some((name, secret)) = share_row::<C>(host, held, kept, place.as_bytes()).await? else {
        return Ok(None);
    };
    let under = reached.get(&secret.generation).copied();
    let Some((at, top)) = under.filter(|(at, _)| secret.epoch <= *at) else {
        return Ok(None);
    };
    let from = secret.generation;
    let Some(key) = descend::<C>(host, held, kept, from, top, at, secret.epoch).await? else {
        return Ok(None);
    };
    let devices = devices_place(kept, held.account, from);
    let label = share_label(&devices, secret.epoch, &name);
    let Some(plain) = open(&key, &label, &secret.sealed) else {
        return Ok(None);
    };
    let of = uncarried(form::read(&plain).map_err(refused)?).filter(|(of, ..)| *of == generation);
    Ok(of.map(|(_, epoch, key)| (epoch, key)))
}

async fn carry<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    from: u64,
    (at, top): Archive,
) -> Result<Option<(u64, Archive)>, Error> {
    let links = chain::<C>(host, held, kept, from, 0, 0).await?;
    let Some(sealed) = links.get(&0) else {
        return Ok(None);
    };
    let Some(first) = descend::<C>(host, held, kept, from, top, at, 0).await? else {
        return Ok(None);
    };
    let devices = devices_place(kept, held.account, from);
    let carried = carry_open(&first, &devices, sealed);
    let earlier = carried.filter(|(earlier, ..)| *earlier < from);
    Ok(earlier.map(|(earlier, epoch, key)| (earlier, (epoch, key))))
}

async fn key_at<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    generation: u64,
    epoch: u64,
) -> Result<Option<[u8; KEY]>, Error> {
    let kept = kept::<C>(host, held).await?;
    let own = held_archive::<C>(host, held, &kept, generation).await?;
    if let Some((at, top)) = own.filter(|(at, _)| epoch <= *at) {
        return descend::<C>(host, held, &kept, generation, top, at, epoch).await;
    }
    let Some(now) = device_group(host, &kept, held.account).await? else {
        return Ok(None);
    };
    let mut reached: BTreeMap<u64, Archive> = BTreeMap::new();
    for from in (generation..=now.generation).rev() {
        let own = held_archive::<C>(host, held, &kept, from).await?;
        let shared = shared_archive::<C>(host, held, &kept, from, &reached).await?;
        let Some(here) = own.max(shared).max(reached.get(&from).copied()) else {
            continue;
        };
        reached.insert(from, here);
        if from > generation
            && let Some((earlier, archive)) = carry::<C>(host, held, &kept, from, here).await?
        {
            let newest = reached.entry(earlier).or_insert(archive);
            *newest = archive.max(*newest);
        }
    }
    let Some((at, top)) = (reached.get(&generation).copied()).filter(|(at, _)| epoch <= *at) else {
        return Ok(None);
    };
    descend::<C>(host, held, &kept, generation, top, at, epoch).await
}

async fn opened<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    (generation, epoch): (u64, u64),
    label: &str,
    sealed: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    let key = key_at::<C>(host, held, generation, epoch).await?;
    let plain = key.and_then(|key| open(&key, label, sealed));
    Ok(plain)
}

async fn opened_form<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    at: (u64, u64),
    label: &str,
    sealed: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    let plain = opened::<C>(host, held, at, label, sealed).await?;
    let read = plain.map(|plain| form::read(&plain).map(<[u8]>::to_vec));
    read.transpose().map_err(refused)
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
    let kinds = [identity_contract::DeviceKind::Person];
    let mut targets = mls_view::targets_of::<Sealed<C>>(host, accounts, &kinds).await?;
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

/// Whether nobody is left who could let this device, which is not in it, into the group. Where its
/// account has a seat there, no reader adds the account again: only another of its devices hands on
/// the state to read by. Where it has none, whoever holds a seat on a key that stands adds it.
async fn lost<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
    accounts: &[u64],
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let another_window_read_past_it = keys.epoch(place.to_owned()).await? > Some(group.epoch);
    if another_window_read_past_it {
        return Ok(false);
    }
    let kinds = [identity_contract::DeviceKind::Person];
    let targets = mls_view::targets_of::<Sealed<C>>(host, accounts, &kinds).await?;
    if let Some((_, _, false)) = mls_view::my_leaf(host, held, group).await? {
        let device_key = keys.signature_key().await?;
        let mut mine = targets.get(&held.account).into_iter().flatten();
        return Ok(mine.all(|device| device.mls_signature_key == device_key));
    }
    let standing = leaf_keys::<C>(host, targets.keys().copied().collect()).await?;
    let has_a_seat_that_stands = (group.leaves.iter().flatten())
        .any(|leaf| standing.get(&leaf.account) == Some(&leaf.mls_signature_key));
    Ok(!has_a_seat_that_stands && !mls_view::still_open(group, &targets))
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

pub fn account_key_label(devices: &str, epoch: u64) -> String {
    format!("account key {devices} {epoch}")
}

pub fn upload_label(devices: &str, epoch: u64) -> String {
    format!("account upload {devices} {epoch}")
}

pub fn share_label(devices: &str, epoch: u64, name: &[u8; KEY]) -> String {
    format!("shared secret {devices} {epoch} {}", hex(name))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn account<C: Client>(host: &C::Host, held: &Held<C>) -> Result<(), Error> {
    let Some((devices, generation)) = held.local.devices.borrow().clone() else {
        return Ok(());
    };
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let emulated = keys.emulate(devices.clone()).await;
    turn.end().await?;
    let emulation = emulated?;
    let key = account_key::<C>(host, held, &devices, generation).await?;
    *held.local.emulation.borrow_mut() = key.map(|_| emulation.clone());
    share::<C>(host, held, &devices, generation).await?;
    share_archives::<C>(host, held, &devices, generation).await?;
    retain_uploads::<C>(host, held).await?;
    match key {
        Some(key) => {
            let at = (devices.as_str(), generation);
            publish_account_packages::<C>(host, held, at, &key, &emulation).await
        }
        None => Ok(()),
    }
}

async fn hold_account_key<K: Keys>(keys: &K, held: Vec<u8>) -> Result<[u8; KEY], Error> {
    let turn = keys.turn().await?;
    let public = keys.hold_account_key(held).await;
    turn.end().await?;
    public
}

async fn account_key<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    devices: &str,
    generation: u64,
) -> Result<Option<[u8; KEY]>, Error> {
    let kept = kept::<C>(host, held).await?;
    let keys = held.keys(host);
    let now = device_group(host, &kept, held.account).await?;
    let row = now.and_then(|group| group.account_key);
    let live = (row.as_ref()).filter(|row| !row.retired);
    if let Some(row) = live
        && keys.holds_key(row.mls_signature_key).await?
    {
        return Ok(Some(row.mls_signature_key));
    }
    let secret = match &row {
        Some(row) => key_secret::<C>(host, held, &kept, row).await?,
        None => None,
    };
    if let (Some(_), Some(secret)) = (live, &secret) {
        return hold_account_key(&keys, secret.clone()).await.map(Some);
    }
    if !keys.all_vc(devices.to_owned()).await? || !held.local.may_write() {
        return Ok(None);
    }
    let at = (devices, generation);
    if let Some((replaced, secret)) = row.as_ref().zip(secret) {
        share_secret::<C>(host, held, at, &replaced.mls_signature_key, &secret).await?;
    }
    let (public, secret) = keys.account_key().await?;
    let (epoch, archive) = sealing_at::<C>(host, held, devices).await?;
    let label = account_key_label(devices, epoch);
    let sealed = seal(&archive, &label, &form::write(&secret))?;
    hold_account_key(&keys, secret).await?;
    let op = identity_contract::Op::SetAccountMlsKey {
        program: kept,
        generation,
        epoch,
        mls_signature_key: public,
        sealed,
    };
    host.submit(op).await?;
    Ok(Some(public))
}

async fn key_secret<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    row: &identity_contract::AccountMlsKey,
) -> Result<Option<Vec<u8>>, Error> {
    let devices = devices_place(kept, held.account, row.generation);
    let label = account_key_label(&devices, row.epoch);
    opened_form::<C>(host, held, (row.generation, row.epoch), &label, &row.sealed).await
}

async fn secret_kept_before_identity<C: Client>(
    host: &C::Host,
    held: &Held<C>,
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
    opened_form::<C>(host, held, (generation, row.epoch), &label, &row.sealed).await
}

async fn hold_seat_key<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    key: &[u8; KEY],
) -> Result<bool, Error> {
    let keys = held.keys(host);
    if keys.holds_key(*key).await? {
        return Ok(true);
    }
    let secret = match shared_secret::<C>(host, held, key).await? {
        Shared::Opened(secret) => Some(secret),
        Shared::Unkept | Shared::Unopenable => {
            secret_kept_before_identity::<C>(host, held, key).await?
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
        let mut held_keys = BTreeMap::new();
        for seat in &seats {
            if let Entry::Vacant(slot) = held_keys.entry(seat.mls_signature_key) {
                slot.insert(hold_seat_key::<C>(host, held, &seat.mls_signature_key).await?);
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

async fn sealing_at<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    devices: &str,
) -> Result<(u64, [u8; KEY]), Error> {
    let keys = held.keys(host);
    let epoch = (keys.epoch(devices.to_owned()).await?)
        .ok_or_else(|| fault(format!("this device holds no group of {devices}")))?;
    Ok((epoch, archive_key(&keys, devices).await?))
}

async fn share_secret<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    (devices, generation): (&str, u64),
    of: &[u8],
    secret: &[u8],
) -> Result<(), Error> {
    let name = mls_member::share_name(of).map_err(refused)?;
    let (epoch, archive) = sealing_at::<C>(host, held, devices).await?;
    let label = share_label(devices, epoch, &name);
    let sealed = seal(&archive, &label, &form::write(secret))?;
    let op = identity_contract::Op::ShareSecret {
        program: kept::<C>(host, held).await?,
        name,
        generation,
        epoch,
        sealed,
    };
    host.submit(op).await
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
        share_secret::<C>(host, held, (devices, generation), &emulation, &state).await?;
        let turn = keys.turn().await?;
        let marked = keys.read_to(cursor, 1).await;
        turn.end().await?;
        marked?;
    }
    Ok(())
}

async fn share_archives<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    devices: &str,
    generation: u64,
) -> Result<(), Error> {
    let kept = kept::<C>(host, held).await?;
    let keys = held.keys(host);
    let cursor = format!("archives shared/{kept}");
    let from = keys.cursor(cursor.clone()).await?;
    if from < generation && !held.local.may_write() {
        return Ok(());
    }
    for earlier in from..generation {
        let Some((epoch, key)) = held_archive::<C>(host, held, &kept, earlier).await? else {
            continue;
        };
        let after = chain::<C>(host, held, &kept, earlier, epoch + 1, epoch + 1).await?;
        if after.is_empty() {
            let place = devices_place(&kept, held.account, earlier);
            let secret = carried(earlier, epoch, &key);
            let at = (devices, generation);
            share_secret::<C>(host, held, at, place.as_bytes(), &secret).await?;
        }
    }
    if from < generation {
        let turn = keys.turn().await?;
        let marked = keys.read_to(cursor, generation).await;
        turn.end().await?;
        marked?;
    }
    Ok(())
}

enum Shared {
    Unkept,
    Unopenable,
    Opened(Vec<u8>),
}

async fn share_row<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    of: &[u8],
) -> Result<Option<([u8; KEY], identity_contract::SharedSecret)>, Error> {
    let name = mls_member::share_name(of).map_err(refused)?;
    let asked = identity_contract::ask::SharedSecret {
        program: kept.into(),
        account: held.account,
        name,
    };
    let secret = host.query(asked).await?;
    Ok(secret.map(|secret| (name, secret)))
}

async fn shared_secret<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    of: &[u8],
) -> Result<Shared, Error> {
    let kept = kept::<C>(host, held).await?;
    let Some((name, secret)) = share_row::<C>(host, held, &kept, of).await? else {
        return Ok(Shared::Unkept);
    };
    let devices = devices_place(&kept, held.account, secret.generation);
    let label = share_label(&devices, secret.epoch, &name);
    let at = (secret.generation, secret.epoch);
    let opened = opened_form::<C>(host, held, at, &label, &secret.sealed).await?;
    Ok(opened.map_or(Shared::Unopenable, Shared::Opened))
}

async fn shared_state<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    emulation: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    match shared_secret::<C>(host, held, emulation).await? {
        Shared::Opened(state) => Ok(Some(state)),
        Shared::Unopenable => Ok(None),
        Shared::Unkept => Ok(held.keys(host).share(emulation.to_vec()).await.ok()),
    }
}

async fn retain_uploads<C: Client>(host: &C::Host, held: &Held<C>) -> Result<(), Error> {
    let kept = kept::<C>(host, held).await?;
    let keys = held.keys(host);
    let cursor = format!("pool uploads/{kept}");
    let asked = conversations_contract::ask::PoolUploads {
        program: C::PROGRAM.into(),
        account: held.account,
        from: keys.cursor(cursor.clone()).await?,
        limit: PAGE,
    };
    let mut uploads = Vec::new();
    for (n, upload) in host.query(asked).await? {
        let devices = devices_place(&kept, held.account, upload.generation);
        let label = upload_label(&devices, upload.epoch);
        let at = (upload.generation, upload.epoch);
        let plain = opened::<C>(host, held, at, &label, &upload.sealed).await?;
        uploads.push((n, devices, plain));
    }
    retain(&keys, &cursor, uploads).await?;
    let Some((generation, _)) = kept_group::<C>(host, held.account).await? else {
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
    let mut uploads = Vec::new();
    for (n, epoch, sealed) in host.query(asked).await? {
        let label = upload_label(&devices, epoch);
        let plain = opened::<C>(host, held, (generation, epoch), &label, &sealed).await?;
        uploads.push((n, devices.clone(), plain));
    }
    retain(&keys, &cursor, uploads).await
}

async fn retain<K: Keys>(
    keys: &K,
    cursor: &str,
    uploads: Vec<(u64, String, Option<Vec<u8>>)>,
) -> Result<(), Error> {
    if uploads.is_empty() {
        return Ok(());
    }
    let turn = keys.turn().await?;
    let retained = async {
        for (n, devices, upload) in uploads {
            if let Some(upload) = upload {
                keys.retain(devices, upload).await?;
            }
            keys.read_to(cursor.to_owned(), n + 1).await?;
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
        share_secret::<C>(host, held, (devices, generation), package, keys).await?;
    }
    let op = Op::PublishAccountKeyPackages {
        program: C::PROGRAM.into(),
        key_packages,
        last_resort: reusable.map(|(package, _)| package),
        upload,
    };
    C::submit(host, op).await.taken()
}
