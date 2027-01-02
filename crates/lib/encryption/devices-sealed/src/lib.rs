//! What an account's devices share for one program: the MLS group identity keeps of them (founded,
//! joined and committed by this device), the archive key of each of its epochs, which a device let in
//! later reaches back by, and under those the account's key and the secrets shared by name. A
//! program's sealed conversations and its people's own keys stand on it alike.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use error::{Error, code};
use identity_contract::SharedSecret;
use mls_keys::{Ending as _, Keys, Store as _};
use mls_member::form;
use mls_view::{Device, Group, Leaf, Program, Target, fault, refused};

mod entering;
mod recovery;

#[cfg(feature = "view")]
mod in_view;
#[cfg(test)]
mod tests;

pub use entering::{KeptBy, alone, devices, enroll, enroll_unseen, kept_by, turns};
#[cfg(feature = "view")]
pub use in_view::{Devices, Entering, Press};
pub use mls_keys::share_label;
pub use recovery::keep as keep_recovery;

pub const ARCHIVE_LABEL: &str = "conversations archive";
pub const KEY: usize = 32;
pub const NONCE: usize = 24;
const PAGE: u32 = 200;
const CARRIED: usize = 8 + 8 + KEY;

type Targets = BTreeMap<u64, Vec<Target>>;

/// What a client remembers of its account's device group between passes.
#[derive(Default)]
pub struct Local {
    devices: RefCell<Option<(String, u64)>>,
    recovered: RefCell<Option<Vec<mls_view::recovery::Opened>>>,
    /// The newest archive key found of each generation. A way to one asks for every generation since.
    reached: RefCell<BTreeMap<u64, Archive>>,
    pass: futures::lock::Mutex<()>,
    enrolled: RefCell<Option<Vec<u8>>>,
    writes: Cell<bool>,
    owes: Cell<bool>,
}

impl Local {
    /// Whether this pass may send ops. One that may not notes that something is owed.
    pub fn may_write(&self) -> bool {
        let may = self.writes.get();
        if !may {
            self.owes.set(true);
        }
        may
    }

    fn reached(&self, generation: u64, epoch: u64) -> Option<Archive> {
        let archive = self.reached.borrow().get(&generation).copied();
        archive.filter(|(at, _)| epoch <= *at)
    }

    fn reach(&self, generation: u64, archive: Archive) {
        let mut reached = self.reached.borrow_mut();
        let newest = reached.entry(generation).or_insert(archive);
        *newest = archive.max(*newest);
    }

    /// The place and generation of the group this device stands in, once a pass found it there.
    pub fn standing(&self) -> Option<(String, u64)> {
        self.devices.borrow().clone()
    }
}

/// Where a pass leaves this device: in its account's group, or outside it, and who lets it in.
///
/// A leaf under this device's own key, whose state it does not have, is no proof that this device
/// stands there. Another app holds the same key where a computer was copied and the first one is still
/// on; and this device held that state itself where it was restored from a backup. Nothing the network
/// keeps tells the two apart, and no other device adds one again whose leaf stands. So nobody but the
/// person at it can say which it is, and with nobody looking it starts no group over that leaf: two
/// copies that did would put each other out without end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Within,
    /// Another device of the account has to let it in, or its person's press.
    Waits,
    /// Its own place in the group, or its entry, is another app's on the same key, or was its own
    /// before it was restored: its person's press takes it, and nothing else does.
    Taken,
}

/// A program whose people's devices share keys through identity.
pub trait Groups: Program {
    fn shared(local: &Self::Local) -> &Local;

    /// The name identity keeps this program's device groups under.
    fn named(host: &Self::Host, held: &Held<Self>) -> impl Future<Output = Result<String, Error>>
    where
        Self: Sized;

    /// The part of this device's pass that is between the account's own devices, whose every op is
    /// identity's: it stands in the group, lets the others in and hands them the keys it holds. It
    /// founds no group over a live leaf, and answers as [`devices`].
    fn keep_devices(
        host: &Self::Host,
        held: &Held<Self>,
        signer: &[u8],
    ) -> impl Future<Output = Result<Ended, Error>>
    where
        Self: Sized;

    /// The newest group kept somewhere else, from before identity kept them, with its generation.
    fn group_elsewhere(
        _host: &Self::Host,
        _account: u64,
    ) -> impl Future<Output = Result<Option<(u64, Group)>, Error>> {
        async { Ok(None) }
    }

    fn kept_elsewhere(
        host: &Self::Host,
        account: u64,
        generation: u64,
    ) -> impl Future<Output = Result<bool, Error>> {
        async move {
            let last = Self::group_elsewhere(host, account).await?;
            Ok(last.is_some_and(|(last, _)| generation <= last))
        }
    }

    fn chain_elsewhere(
        _host: &Self::Host,
        _account: u64,
        _generation: u64,
        _from: u64,
        _limit: u32,
    ) -> impl Future<Output = Result<Vec<(u64, Vec<u8>)>, Error>> {
        async { Ok(Vec::new()) }
    }
}

pub type Held<P> = mls_view::Held<P>;

pub fn devices_place(program: &str, account: u64, generation: u64) -> String {
    format!("devices/{program}/{account}/{generation}")
}

pub fn devices_of(place: &str) -> Option<(String, u64, u64)> {
    let (rest, generation) = place.strip_prefix("devices/")?.rsplit_once('/')?;
    let (program, account) = rest.rsplit_once('/')?;
    let (account, generation) = (account.parse().ok()?, generation.parse().ok()?);
    let named = devices_place(program, account, generation) == place;
    named.then(|| (program.to_owned(), account, generation))
}

pub async fn device_group<H: Device>(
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

pub fn as_group(account: u64, group: identity_contract::DeviceGroup) -> Group {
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

pub async fn welcome<H: Device>(
    host: &H,
    place: &str,
    epoch: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let Some((program, account, generation)) = devices_of(place) else {
        return Ok(None);
    };
    let asked = identity_contract::ask::DeviceGroupWelcome {
        program,
        account,
        generation,
        epoch,
    };
    host.query(asked).await
}

pub async fn commits<H: Device>(
    host: &H,
    place: &str,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let Some((program, account, generation)) = devices_of(place) else {
        return Ok(Vec::new());
    };
    let asked = identity_contract::ask::DeviceGroupCommits {
        program,
        account,
        generation,
        from,
        limit,
    };
    host.query(asked).await
}

/// The group standing at a device group's place, or none once a later generation took over.
pub async fn group<H: Device>(host: &H, place: &str) -> Result<Option<Group>, Error> {
    let Some((program, account, generation)) = devices_of(place) else {
        return Ok(None);
    };
    let now = device_group(host, &program, account).await?;
    Ok(now
        .filter(|group| group.generation == generation)
        .map(|group| as_group(account, group)))
}

pub fn chain_label(devices: &str, epoch: u64) -> String {
    format!("archive chain {devices} {epoch}")
}

pub fn as_key(bytes: Vec<u8>) -> Result<[u8; KEY], Error> {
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

pub async fn found<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    generation: u64,
    targets: &Targets,
) -> Result<Ended, Error> {
    if !P::shared(&held.local).may_write() {
        return Ok(Ended::Waits);
    }
    let place = devices_place(kept, held.account, generation);
    let keys = held.keys(host);
    let earlier = newest_held::<P>(host, held, kept, generation).await?;
    let turn = keys.turn().await?;
    let made = founded(&keys, &place, earlier).await;
    turn.end().await?;
    let (first, link) = made?;
    let op = identity_contract::Op::FoundDeviceGroup {
        program: kept.into(),
        generation,
        chain: link,
    };
    if let Err(refusal) = host.submit(op).await {
        let links = chain::<P>(host, held, kept, generation, 0, 0).await?;
        let stands = links.get(&0);
        let label = chain_label(&place, 0);
        let has_landed = stands.is_some_and(|link| open(&first, &label, link).is_some());
        if !has_landed {
            let now = device_group(host, kept, held.account).await?;
            let Some(now) = now.filter(|now| now.generation >= generation) else {
                return Err(refusal);
            };
            let turn = keys.turn().await?;
            let forgot = keys.forget(place).await;
            turn.end().await?;
            forgot?;
            let ended = outside(host, held, &as_group(held.account, now), targets).await?;
            return ended.ok_or(refusal);
        }
    }
    *P::shared(&held.local).devices.borrow_mut() = Some((place, generation));
    Ok(Ended::Within)
}

async fn newest_held<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    before: u64,
) -> Result<Option<(u64, Archive)>, Error> {
    for generation in (0..before).rev() {
        if let Some(archive) = held_archive::<P>(host, held, kept, generation).await? {
            return Ok(Some((generation, archive)));
        }
    }
    Ok(None)
}

/// Makes the group here and answers its first archive key, and the link sealed under it. Every group
/// founded has that link, empty where the device holds no earlier key: only the group made here opens
/// it, so a device whose op got no answer tells by it whether its own group landed or another's did.
async fn founded<K: Keys>(
    keys: &K,
    place: &str,
    earlier: Option<(u64, Archive)>,
) -> Result<([u8; KEY], Vec<u8>), Error> {
    if keys.epoch(place.to_owned()).await?.is_none() {
        keys.found(place.to_owned()).await?;
    }
    let first = archive_key(keys, place).await?;
    let earlier = earlier.map_or_else(Vec::new, |(generation, (epoch, key))| {
        carried(generation, epoch, &key)
    });
    let link = seal(&first, &chain_label(place, 0), &earlier)?;
    Ok((first, link))
}

/// How a pass ends for a device that is not in the group, or none where no live device is in it, so
/// that this one may start the next.
async fn outside<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    group: &Group,
    targets: &Targets,
) -> Result<Option<Ended>, Error> {
    let own = held.keys(host).signature_key().await?;
    let (removes, _) = mls_view::changes(group, targets);
    let leaves = (0..).zip(&group.leaves);
    let live = leaves.filter(|(index, _)| !removes.contains(index));
    let mut live = live.filter_map(|(_, leaf)| leaf.as_ref()).peekable();
    if live.peek().is_none() {
        return Ok(None);
    }
    Ok(Some(match live.any(|leaf| leaf.mls_signature_key == own) {
        true => Ended::Taken,
        false => Ended::Waits,
    }))
}

async fn offer<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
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
    if one_time || !P::shared(&held.local).may_write() {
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

pub async fn device_packages<H: Device>(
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

pub async fn keep<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    pressed: bool,
    mut now: identity_contract::DeviceGroup,
    targets: &Targets,
) -> Result<Ended, Error> {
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
        let is_live = outside(host, held, &group, targets).await?;
        if let Some(ended) = is_live.filter(|_| !pressed) {
            *P::shared(&held.local).devices.borrow_mut() = None;
            return Ok(ended);
        }
        return found::<P>(host, held, kept, read.0 + 1, targets).await;
    };
    *P::shared(&held.local).devices.borrow_mut() = Some((place.clone(), generation));
    let mut seats = targets.clone();
    mls_view::keep_seat(host, held, &place, &group, &mut seats).await?;
    let (removes, leafless) = mls_view::changes(&group, &seats);
    let adds = device_packages(host, kept, leafless).await?;
    let keys = held.keys(host);
    let unchanged = adds.is_empty() && removes.is_empty();
    let advertised = keys.advertises(place.clone()).await?;
    let settled = unchanged && advertised && !group.behind;
    if settled || !P::shared(&held.local).may_write() {
        return Ok(Ended::Within);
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
    mls_view::reach(host, held, &place, group.epoch + 1).await?;
    Ok(Ended::Within)
}

async fn chain<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    generation: u64,
    from: u64,
    to: u64,
) -> Result<BTreeMap<u64, Vec<u8>>, Error> {
    let elsewhere = P::kept_elsewhere(host, held.account, generation).await?;
    let mut links = BTreeMap::new();
    let mut next = from;
    while next <= to {
        let limit = PAGE.min(u32::try_from(to - next + 1).unwrap_or(PAGE));
        let page = match elsewhere {
            true => P::chain_elsewhere(host, held.account, generation, next, limit).await?,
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

async fn descend<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    generation: u64,
    top: [u8; KEY],
    from: u64,
    to: u64,
) -> Result<Option<[u8; KEY]>, Error> {
    if from == to {
        return Ok(Some(top));
    }
    let links = chain::<P>(host, held, kept, generation, to + 1, from).await?;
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

async fn held_archive<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    generation: u64,
) -> Result<Option<Archive>, Error> {
    let keys = held.keys(host);
    let place = devices_place(kept, held.account, generation);
    let own = match keys.epoch(place.clone()).await? {
        Some(epoch) => Some((epoch, archive_key(&keys, &place).await?)),
        None => None,
    };
    Ok(own.max(recovery::opened::<P>(host, held, generation).await?))
}

async fn shared_archive<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    generation: u64,
    secret: &SharedSecret,
) -> Result<Option<Archive>, Error> {
    let name = archive_name(kept, held.account, generation)?;
    let from = secret.generation;
    let Some((at, top)) = P::shared(&held.local).reached(from, secret.epoch) else {
        return Ok(None);
    };
    let Some(key) = descend::<P>(host, held, kept, from, top, at, secret.epoch).await? else {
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

async fn carry<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    from: u64,
    (at, top): Archive,
) -> Result<Option<(u64, Archive)>, Error> {
    let links = chain::<P>(host, held, kept, from, 0, 0).await?;
    let Some(sealed) = links.get(&0) else {
        return Ok(None);
    };
    let Some(first) = descend::<P>(host, held, kept, from, top, at, 0).await? else {
        return Ok(None);
    };
    let devices = devices_place(kept, held.account, from);
    let carried = carry_open(&first, &devices, sealed);
    let earlier = carried.filter(|(earlier, ..)| *earlier < from);
    Ok(earlier.map(|(earlier, epoch, key)| (earlier, (epoch, key))))
}

pub async fn key_at<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    generation: u64,
    epoch: u64,
) -> Result<Option<[u8; KEY]>, Error> {
    Archives::default()
        .key_at::<P>(host, held, generation, epoch)
        .await
}

/// The search for archive keys during one reading on one device of one account.
#[derive(Default)]
pub struct Archives {
    earlier: Option<Vec<Option<SharedSecret>>>,
}

impl Archives {
    pub async fn key_at<P: Groups>(
        &mut self,
        host: &P::Host,
        held: &Held<P>,
        generation: u64,
        epoch: u64,
    ) -> Result<Option<[u8; KEY]>, Error> {
        let kept = P::named(host, held).await?;
        let known = P::shared(&held.local);
        if let Some(own) = held_archive::<P>(host, held, &kept, generation).await? {
            known.reach(generation, own);
        }
        if known.reached(generation, epoch).is_none() {
            self.walk_back::<P>(host, held, &kept, generation).await?;
        }
        let Some((at, top)) = known.reached(generation, epoch) else {
            return Ok(None);
        };
        descend::<P>(host, held, &kept, generation, top, at, epoch).await
    }

    async fn walk_back<P: Groups>(
        &mut self,
        host: &P::Host,
        held: &Held<P>,
        kept: &str,
        generation: u64,
    ) -> Result<(), Error> {
        let known = P::shared(&held.local);
        let mut earlier = match self.earlier.take() {
            Some(earlier) => earlier,
            None => {
                let Some(now) = device_group(host, kept, held.account).await? else {
                    self.earlier = Some(Vec::new());
                    return Ok(());
                };
                if let Some(own) = held_archive::<P>(host, held, kept, now.generation).await? {
                    known.reach(now.generation, own);
                }
                archives_shared::<P>(host, held, kept, now.generation).await?
            }
        };
        for to in (generation..earlier.len() as u64).rev() {
            let from = to + 1;
            let carried = match known.reached(from, 0) {
                Some(here) => carry::<P>(host, held, kept, from, here).await?,
                None => None,
            };
            if let Some((of, archive)) = carried {
                known.reach(of, archive);
            }
            let own = held_archive::<P>(host, held, kept, to).await?;
            let shared = match earlier.pop().flatten() {
                Some(secret) => shared_archive::<P>(host, held, kept, to, &secret).await?,
                None => None,
            };
            for found in own.into_iter().chain(shared) {
                known.reach(to, found);
            }
        }
        self.earlier = Some(earlier);
        Ok(())
    }

    pub async fn opened<P: Groups>(
        &mut self,
        host: &P::Host,
        held: &Held<P>,
        (generation, epoch): (u64, u64),
        label: &str,
        sealed: &[u8],
    ) -> Result<Option<Vec<u8>>, Error> {
        let key = self.key_at::<P>(host, held, generation, epoch).await?;
        let plain = key.and_then(|key| open(&key, label, sealed));
        Ok(plain)
    }

    pub async fn opened_form<P: Groups>(
        &mut self,
        host: &P::Host,
        held: &Held<P>,
        at: (u64, u64),
        label: &str,
        sealed: &[u8],
    ) -> Result<Option<Vec<u8>>, Error> {
        let plain = self.opened::<P>(host, held, at, label, sealed).await?;
        let read = plain.map(|plain| form::read(&plain).map(<[u8]>::to_vec));
        read.transpose().map_err(refused)
    }

    pub async fn shared_secret<P: Groups>(
        &mut self,
        host: &P::Host,
        held: &Held<P>,
        of: &[u8],
    ) -> Result<Shared, Error> {
        let kept = P::named(host, held).await?;
        let Some((name, secret)) = share_row::<P>(host, held, &kept, of).await? else {
            return Ok(Shared::Unkept);
        };
        let devices = devices_place(&kept, held.account, secret.generation);
        let label = share_label(&devices, secret.epoch, &name);
        let at = (secret.generation, secret.epoch);
        let opened = self
            .opened_form::<P>(host, held, at, &label, &secret.sealed)
            .await?;
        Ok(opened.map_or(Shared::Unopenable, Shared::Opened))
    }
}

pub async fn opened<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    at: (u64, u64),
    label: &str,
    sealed: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    Archives::default()
        .opened::<P>(host, held, at, label, sealed)
        .await
}

pub async fn opened_form<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    at: (u64, u64),
    label: &str,
    sealed: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    Archives::default()
        .opened_form::<P>(host, held, at, label, sealed)
        .await
}

pub fn account_key_label(devices: &str, epoch: u64) -> String {
    format!("account key {devices} {epoch}")
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub async fn hold_account_key<K: Keys>(keys: &K, held: Vec<u8>) -> Result<[u8; KEY], Error> {
    let turn = keys.turn().await?;
    let public = keys.hold_account_key(held).await;
    turn.end().await?;
    public
}

pub async fn account_key<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    devices: &str,
    generation: u64,
) -> Result<Option<[u8; KEY]>, Error> {
    let kept = P::named(host, held).await?;
    let keys = held.keys(host);
    let at = (devices, generation);
    let now = device_group(host, &kept, held.account).await?;
    let row = now.and_then(|group| group.account_key);
    if let Some(row) = &row {
        share_key::<P>(host, held, &kept, at, row).await?;
    }
    if let Some(row) = row.filter(|row| !row.retired) {
        if keys.holds_key(row.mls_signature_key).await? {
            return Ok(Some(row.mls_signature_key));
        }
        if let Some(secret) = key_secret::<P>(host, held, &kept, &row).await? {
            return hold_account_key(&keys, secret).await.map(Some);
        }
    }
    if !keys.all_vc(devices.to_owned()).await? || !P::shared(&held.local).may_write() {
        return Ok(None);
    }
    let (public, secret) = keys.account_key().await?;
    share_secret::<P>(host, held, at, &public, &secret).await?;
    let (epoch, archive) = sealing_at::<P>(host, held, devices).await?;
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

/// Leaves the secret of the account's key where the next key does not take its place: a device that
/// starts the group anew sets one without having read the one that stood, and every seat of the
/// account stands on that one until a device holding it moves the seat. A key is shared before it is
/// set, so this finds only those an earlier build set.
async fn share_key<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    at: (&str, u64),
    row: &identity_contract::AccountMlsKey,
) -> Result<(), Error> {
    let key = &row.mls_signature_key;
    if share_row::<P>(host, held, kept, key).await?.is_some() {
        return Ok(());
    }
    match key_secret::<P>(host, held, kept, row).await? {
        Some(secret) if P::shared(&held.local).may_write() => {
            share_secret::<P>(host, held, at, key, &secret).await
        }
        _ => Ok(()),
    }
}

pub async fn key_secret<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    row: &identity_contract::AccountMlsKey,
) -> Result<Option<Vec<u8>>, Error> {
    let devices = devices_place(kept, held.account, row.generation);
    let label = account_key_label(&devices, row.epoch);
    opened_form::<P>(host, held, (row.generation, row.epoch), &label, &row.sealed).await
}

pub async fn sealing_at<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    devices: &str,
) -> Result<(u64, [u8; KEY]), Error> {
    let keys = held.keys(host);
    let epoch = (keys.epoch(devices.to_owned()).await?)
        .ok_or_else(|| fault(format!("this device holds no group of {devices}")))?;
    Ok((epoch, archive_key(&keys, devices).await?))
}

pub async fn share_secret<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    (devices, generation): (&str, u64),
    of: &[u8],
    secret: &[u8],
) -> Result<(), Error> {
    let name = mls_member::share_name(of).map_err(refused)?;
    let (epoch, archive) = sealing_at::<P>(host, held, devices).await?;
    let label = share_label(devices, epoch, &name);
    let sealed = seal(&archive, &label, &form::write(secret))?;
    let op = identity_contract::Op::ShareSecret {
        program: P::named(host, held).await?,
        name,
        generation,
        epoch,
        sealed,
    };
    host.submit(op).await
}

pub async fn share_archives<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    devices: &str,
    generation: u64,
) -> Result<(), Error> {
    let kept = P::named(host, held).await?;
    let keys = held.keys(host);
    let cursor = format!("archives shared/{kept}");
    let from = keys.cursor(cursor.clone()).await?;
    if from < generation && !P::shared(&held.local).may_write() {
        return Ok(());
    }
    for earlier in from..generation {
        let Some((epoch, key)) = held_archive::<P>(host, held, &kept, earlier).await? else {
            continue;
        };
        let after = chain::<P>(host, held, &kept, earlier, epoch + 1, epoch + 1).await?;
        if after.is_empty() {
            let place = devices_place(&kept, held.account, earlier);
            let secret = carried(earlier, epoch, &key);
            let at = (devices, generation);
            share_secret::<P>(host, held, at, place.as_bytes(), &secret).await?;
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

/// What the account's devices kept under a name.
pub enum Shared {
    Unkept,
    Unopenable,
    Opened(Vec<u8>),
}

pub async fn share_row<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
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

fn archive_name(kept: &str, account: u64, generation: u64) -> Result<[u8; KEY], Error> {
    let place = devices_place(kept, account, generation);
    mls_member::share_name(place.as_bytes()).map_err(refused)
}

async fn archives_shared<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    generation: u64,
) -> Result<Vec<Option<SharedSecret>>, Error> {
    if generation == 0 {
        return Ok(Vec::new());
    }
    let names = (0..generation).map(|of| archive_name(kept, held.account, of));
    let names = names.collect::<Result<Vec<_>, _>>()?;
    let asked = identity_contract::ask::SharedSecrets {
        program: kept.into(),
        account: held.account,
        names: names.clone(),
    };
    let secrets = match host.query(asked).await {
        // An identity from before it had this question reads none of it, and is asked each name.
        Err(refused) if refused.code == code::INVALID_INPUT => {
            let mut secrets = Vec::new();
            for name in names {
                let asked = identity_contract::ask::SharedSecret {
                    program: kept.into(),
                    account: held.account,
                    name,
                };
                secrets.push(host.query(asked).await?);
            }
            secrets
        }
        answered => answered?,
    };
    if secrets.len() as u64 != generation {
        return Err(fault("device group: expected one answer per archive share"));
    }
    Ok(secrets)
}

pub async fn shared_secret<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    of: &[u8],
) -> Result<Shared, Error> {
    Archives::default().shared_secret::<P>(host, held, of).await
}
