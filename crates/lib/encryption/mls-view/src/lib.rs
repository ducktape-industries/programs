//! The device side of a program's MLS groups: this device's member behind mls-keys' `Keys`,
//! its device entry and KeyPackages published, and each place's group founded, joined and followed
//! commit by commit, the same for every program that keeps groups by mls-groups, in a view or a node.
use std::collections::BTreeMap;
use std::rc::Rc;

use error::Error;
use futures::lock::Mutex;
pub use mls_groups::{Group, Leaf};
use mls_keys::{Ending, Heard, Keys};
use mls_member::Refused;
use validators_role::{PageRequest, WhichComputers};

pub use mls_keys::{self, Agreement, Store, mls_member, network, recovery};

#[cfg(feature = "view")]
mod in_view;
#[cfg(test)]
mod tests;

const PAGE: u32 = 200;
pub const KEY_PACKAGES: usize = 8;

pub trait Device: Store {
    const KIND: identity_contract::DeviceKind;

    fn chain_id(&self) -> impl Future<Output = Result<String, Error>>;
    fn submit(&self, op: identity_contract::Op) -> impl Future<Output = Result<(), Error>>;
    fn query<A: program::Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<A::Reply, Error>>;
    fn recovered(&self) -> impl Future<Output = Result<Vec<recovery::Opened>, Error>> {
        futures::future::ready(Ok(Vec::new()))
    }
    fn seals_to_recovery_keys(&self) -> impl Future<Output = bool> {
        futures::future::ready(false)
    }
    /// The computers whose signatures the blocks of this epoch carry, by key: what a device leaves beside
    /// what recovery words open.
    fn computers(&self) -> impl Future<Output = Result<Vec<Vec<u8>>, Error>> {
        signing(self)
    }
}

/// `Device::computers`, as the program that keeps the validators answers it.
pub async fn signing<D: Device + ?Sized>(host: &D) -> Result<Vec<Vec<u8>>, Error> {
    let mut keys = Vec::new();
    let mut after = None;
    loop {
        let asked = validators_role::ask::Computers {
            of: WhichComputers::Epoch,
            page: PageRequest::resume(after, PAGE.into()),
        };
        let page = host.query(asked).await?;
        for computer in page.items {
            let unread = || fault("a computer of the network does not read");
            keys.push(computer.read().ok_or_else(unread)?.key);
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(keys),
        }
    }
}

pub trait Program: 'static {
    const PROGRAM: &'static str;
    type Local: Default;
    type Host: Device;
    type Kept;
    type Keys<'a>: Keys
    where
        Self: 'a;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8>;
    fn open(
        host: &Self::Host,
        chain: Vec<u8>,
        account: u64,
    ) -> impl Future<Output = Result<Self::Kept, Error>>;
    fn keys<'a>(host: &'a Self::Host, kept: &'a Self::Kept) -> Self::Keys<'a>;
    fn group(host: &Self::Host, place: &str) -> impl Future<Output = Result<Option<Group>, Error>>;
    fn welcome(
        host: &Self::Host,
        place: &str,
        epoch: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, Error>>;
    fn commits(
        host: &Self::Host,
        place: &str,
        from: u64,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<(u64, Vec<u8>)>, Error>>;
    fn key_packages(
        host: &Self::Host,
        devices: Vec<Vec<u8>>,
    ) -> impl Future<Output = Result<Vec<Add>, Error>>;
    fn recover(
        host: &Self::Host,
        held: &Held<Self>,
        place: &str,
        group: &Group,
    ) -> impl Future<Output = Result<bool, Error>>
    where
        Self: Sized;
    fn publish_key_packages(
        host: &Self::Host,
        key_packages: Vec<Vec<u8>>,
        last_resort: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>>;
    fn hold_added(
        _host: &Self::Host,
        _held: &Held<Self>,
        _commit: &[u8],
    ) -> impl Future<Output = Result<bool, Error>>
    where
        Self: Sized,
    {
        async { Ok(false) }
    }
    fn entered(
        _host: &Self::Host,
        _held: &Held<Self>,
        _place: &str,
    ) -> impl Future<Output = Result<(), Error>>
    where
        Self: Sized,
    {
        async { Ok(()) }
    }
}

pub struct Held<G: Program> {
    pub chain: Vec<u8>,
    pub account: u64,
    pub kept: G::Kept,
    pub local: G::Local,
}

impl<G: Program> std::fmt::Debug for Held<G> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Held({})", self.account)
    }
}

impl<G: Program> Held<G> {
    pub fn keys<'a>(&'a self, host: &'a G::Host) -> G::Keys<'a> {
        G::keys(host, &self.kept)
    }
}

pub type Slot<G> = Rc<Mutex<Option<Rc<Held<G>>>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub device: Vec<u8>,
    pub mls_signature_key: [u8; 32],
    pub agreement_key: [u8; 32],
}

#[derive(PartialEq, Eq)]
pub struct Add {
    pub device: Vec<u8>,
    pub key_package: Vec<u8>,
}

#[derive(PartialEq, Eq)]
pub struct Plan {
    pub adds: Vec<Add>,
    pub removes: Vec<u32>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.adds.is_empty() && self.removes.is_empty()
    }

    pub fn key_packages(&self) -> Vec<Vec<u8>> {
        (self.adds.iter())
            .map(|add| add.key_package.clone())
            .collect()
    }

    pub fn accounts(&self, targets: &BTreeMap<u64, Vec<Target>>) -> usize {
        let added = |target: &Target| self.adds.iter().any(|add| add.device == target.device);
        (targets.values())
            .filter(|held| held.iter().any(added))
            .count()
    }
}

pub fn fault(what: impl std::fmt::Display) -> Error {
    Error::new("wrong_state", format!("sealing: {what}"))
}

pub fn refused(refusal: Refused) -> Error {
    fault(refusal.0)
}

pub async fn ready<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
) -> Result<Rc<Held<G>>, Error> {
    let chain = network(&host.chain_id().await?).into_bytes();
    let mut made = slot.lock().await;
    let here = (made.clone()).filter(|held| held.chain == chain && held.account == me);
    if let Some(held) = here {
        return Ok(held);
    }
    let kept = G::open(host, chain.clone(), me).await?;
    let held = Rc::new(Held {
        chain,
        account: me,
        kept,
        local: G::Local::default(),
    });
    *made = Some(held.clone());
    Ok(held)
}

/// Whose the entry is that a signing key has for a program: apps that share the key share the entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Unkept,
    Mine,
    AnotherApps,
}

pub async fn enrolled<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    signer: &[u8],
) -> Result<bool, Error> {
    Ok(entry(host, held, signer).await? == Entry::Mine)
}

pub async fn entry<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    signer: &[u8],
) -> Result<Entry, Error> {
    let keys = held.keys(host);
    let (key, agreement) = (keys.signature_key().await?, keys.agreement().await?);
    let asked = identity_contract::ask::DeviceEntry {
        key: signer.to_vec(),
        program: G::PROGRAM.into(),
    };
    let record = host.query(asked).await?;
    let Some(entry) = record.as_ref().and_then(|record| record.entries.first()) else {
        return Ok(Entry::Unkept);
    };
    let is_mine = entry.mls_signature_key == key && entry.agreement_key == agreement;
    Ok(match is_mine {
        true => Entry::Mine,
        false => Entry::AnotherApps,
    })
}

pub async fn publish_entry<G: Program>(host: &G::Host, held: &Held<G>) -> Result<(), Error> {
    let keys = held.keys(host);
    let op = identity_contract::Op::PublishDeviceEntry {
        kind: <G::Host as Device>::KIND,
        program: G::PROGRAM.into(),
        agreement_key: keys.agreement().await?,
        mls_signature_key: keys.signature_key().await?,
        signature: Vec::new(),
    };
    host.submit(op).await
}

pub async fn offers_key_packages<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    signer: &[u8],
) -> Result<bool, Error> {
    let offered = G::key_packages(host, vec![signer.to_vec()]).await?;
    match offered.into_iter().next() {
        Some(add) => Ok(held.keys(host).last_resort(add.key_package).await? == Some(false)),
        None => Ok(false),
    }
}

pub async fn offer_key_packages<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    signer: &[u8],
) -> Result<(), Error> {
    let keys = held.keys(host);
    if offers_key_packages(host, held, signer).await? {
        return Ok(());
    }
    let turn = keys.turn().await?;
    let made = keys.key_packages(KEY_PACKAGES as u32).await;
    turn.end().await?;
    let (key_packages, last_resort) = made?;
    G::publish_key_packages(host, key_packages, last_resort).await
}

pub async fn enroll<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    signer: &[u8],
) -> Result<(), Error> {
    if !enrolled(host, held, signer).await? {
        publish_entry(host, held).await?;
    }
    offer_key_packages(host, held, signer).await
}

pub async fn targets_of<G: Program>(
    host: &G::Host,
    accounts: &[u64],
    kinds: &[identity_contract::DeviceKind],
) -> Result<BTreeMap<u64, Vec<Target>>, Error> {
    let held = accounts
        .iter()
        .map(|account| devices_of::<G>(host, *account, kinds));
    let held = futures::future::try_join_all(held).await?;
    Ok(accounts.iter().copied().zip(held).collect())
}

async fn devices_of<G: Program>(
    host: &G::Host,
    account: u64,
    kinds: &[identity_contract::DeviceKind],
) -> Result<Vec<Target>, Error> {
    let mut held = Vec::new();
    let mut page = identity_contract::PageRequest::first(u64::from(PAGE));
    loop {
        let asked = identity_contract::ask::DeviceEntries {
            account,
            program: G::PROGRAM.into(),
            page: page.clone(),
        };
        let answered = host.query(asked).await?;
        for device in answered.items {
            let wanted = kinds.contains(&device.kind);
            let entry = device.entries.first();
            if let Some(entry) = entry.filter(|_| wanted) {
                held.push(Target {
                    device: device.key.clone(),
                    mls_signature_key: entry.mls_signature_key,
                    agreement_key: entry.agreement_key,
                });
            }
        }
        match answered.next {
            Some(next) => {
                page = identity_contract::PageRequest::resume(Some(next), u64::from(PAGE))
            }
            None => return Ok(held),
        }
    }
}

pub async fn mine_live<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    targets: &BTreeMap<u64, Vec<Target>>,
) -> Result<bool, Error> {
    let key = held.keys(host).signature_key().await?;
    let mut mine = targets.get(&held.account).into_iter().flatten();
    Ok(mine.any(|target| target.mls_signature_key == key))
}

pub async fn keep_seat<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
    targets: &mut BTreeMap<u64, Vec<Target>>,
) -> Result<(), Error> {
    let own = held.keys(host).leaf(place.to_owned()).await?;
    let own = own.and_then(|index| group.leaves.get(index as usize));
    let Some(leaf) = own.and_then(Option::as_ref) else {
        return Ok(());
    };
    let mine = targets.get_mut(&leaf.account).into_iter().flatten();
    for device in mine.filter(|device| device.mls_signature_key == leaf.mls_signature_key) {
        device.device.clone_from(&leaf.device);
    }
    Ok(())
}

pub fn still_open(group: &Group, targets: &BTreeMap<u64, Vec<Target>>) -> bool {
    (group.leaves.iter().flatten()).any(|leaf| {
        let mut keys = targets.get(&leaf.account).into_iter().flatten();
        !leaf.rejoining && keys.any(|key| key.mls_signature_key == leaf.mls_signature_key)
    })
}

pub fn changes(group: &Group, targets: &BTreeMap<u64, Vec<Target>>) -> (Vec<u32>, Vec<Vec<u8>>) {
    let wanted: Vec<mls_member::Target> = (targets.values().flatten())
        .map(|target| mls_member::Target {
            device: target.device.clone(),
            mls_signature_key: target.mls_signature_key,
        })
        .collect();
    mls_member::changes(group, &wanted)
}

pub async fn plan<G: Program>(
    host: &G::Host,
    group: &Group,
    targets: &BTreeMap<u64, Vec<Target>>,
) -> Result<Plan, Error> {
    let (removes, leafless) = changes(group, targets);
    let adds = match leafless.is_empty() {
        true => Vec::new(),
        false => G::key_packages(host, leafless).await?,
    };
    Ok(Plan { adds, removes })
}

pub async fn my_leaf<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    group: &Group,
) -> Result<Option<(u32, u64, bool)>, Error> {
    let keys = held.keys(host);
    let device = keys.signature_key().await?;
    let mine = my_leaves(&keys, group).await?;
    let nearest = (mine.into_iter()).min_by_key(|(_, leaf)| leaf.mls_signature_key == device);
    Ok(nearest.map(|(index, leaf)| (index, leaf.added, leaf.rejoining)))
}

async fn my_leaves<'a, K: Keys>(keys: &K, group: &'a Group) -> Result<Vec<(u32, &'a Leaf)>, Error> {
    let mut mine = Vec::new();
    for (index, leaf) in (0..).zip(&group.leaves) {
        let Some(leaf) = leaf else {
            continue;
        };
        if keys.holds_key(leaf.mls_signature_key).await? {
            mine.push((index, leaf));
        }
    }
    Ok(mine)
}

async fn named<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group_id: &[u8],
) -> Result<(), Error> {
    let derived = G::group_id(&held.chain, place) == group_id;
    match derived {
        true => Ok(()),
        false => {
            let (place, group_id) = (place.to_owned(), group_id.to_vec());
            held.keys(host).name_group(place, group_id).await
        }
    }
}

pub async fn name<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group_id: &[u8],
) -> Result<(), Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let named = named(host, held, place, group_id).await;
    turn.end().await?;
    named
}

async fn welcomed<K: Keys>(
    keys: &K,
    place: &str,
    welcome: &[u8],
    commit: Option<&[u8]>,
) -> Result<(), Error> {
    let (place, welcome) = (place.to_owned(), welcome.to_vec());
    let Some(commit) = commit else {
        return keys.join(place, welcome).await;
    };
    match (keys.join_added(place.clone(), welcome.clone(), commit.to_vec())).await {
        Err(refusal) if mls_keys::is_unknown(&refusal) => keys.join(place, welcome).await,
        joined => joined,
    }
}

async fn welcomed_by_keys_left<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    welcome: &[u8],
    commit: Option<&[u8]>,
) -> Result<bool, Error> {
    let holds = match commit {
        Some(commit) => G::hold_added(host, held, commit).await?,
        None => false,
    };
    Ok(holds
        && welcomed(&held.keys(host), place, welcome, commit)
            .await
            .is_ok())
}

/// Where this device is in a group, on a leaf whose key it holds, so it signs there too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    pub leaf: u32,
    pub epoch: u64,
}

pub async fn stand<K: Keys>(keys: &K, place: &str, group: &Group) -> Result<Option<Stand>, Error> {
    let leaf = keys.leaf(place.to_owned()).await?;
    let Some((leaf, epoch)) = leaf.zip(keys.epoch(place.to_owned()).await?) else {
        return Ok(None);
    };
    let seated = group.leaves.get(leaf as usize).and_then(Option::as_ref);
    let Some(seat) = seated.filter(|seat| !seat.rejoining && epoch >= seat.added) else {
        return Ok(None);
    };
    let holds_its_key = keys.holds_key(seat.mls_signature_key).await?;
    Ok(holds_its_key.then_some(Stand { leaf, epoch }))
}

async fn commit_at<G: Program>(
    host: &G::Host,
    place: &str,
    epoch: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let commits = G::commits(host, place, epoch, 1).await?;
    let commit = commits.into_iter().find(|(at, _)| *at == epoch);
    Ok(commit.map(|(_, commit)| commit))
}

async fn settled<K: Keys>(keys: &K, place: &str, commit: &[u8]) -> Result<bool, Error> {
    let Some(own) = keys.pending(place.to_owned()).await? else {
        return Ok(false);
    };
    let landed = own == commit;
    keys.settle(place.to_owned(), landed).await?;
    Ok(landed)
}

async fn reaches_or_stays_as_it_stood<K: Keys>(
    (keys, place, leaf): (&K, &str, u32),
    stood: Option<&[u8]>,
    tried: impl Future<Output = Result<bool, Error>>,
) -> Result<bool, Error> {
    let entered = tried.await;
    let Some(stood) = stood else {
        return entered;
    };
    let reached = matches!(entered, Ok(true)) && keys.leaf(place.to_owned()).await? == Some(leaf);
    if !reached {
        keys.adopt(place.to_owned(), stood.to_vec()).await?;
    }
    entered.map(|_| reached)
}

/// Brings this device to the epoch the leaf it moves to was added at, by the leaf it had before that
/// one. A device may have two in a group, its own and later its account's, and what was sealed between
/// opens by the first alone.
async fn goes_by_the_leaf_before<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
    (on, added): (Option<Stand>, u64),
) -> Result<Option<Stand>, Error> {
    let keys = held.keys(host);
    if on.is_none() {
        let mine = my_leaves(&keys, group).await?.into_iter();
        let before = (mine.map(|(_, leaf)| leaf))
            .filter(|leaf| leaf.added < added && !leaf.rejoining)
            .min_by_key(|leaf| leaf.added);
        let Some(first) = before else {
            return Ok(None);
        };
        let Some(welcome) = G::welcome(host, place, first.added).await? else {
            return Ok(None);
        };
        let commit = commit_at::<G>(host, place, first.added).await?;
        let entered = welcomed(&keys, place, &welcome, commit.as_deref()).await;
        if entered.is_err() {
            return Ok(None);
        }
        G::entered(host, held, place).await?;
    }
    if let Err(fault) = reached(host, held, place, added).await {
        host.log(&format!(
            "{place} is not followed to epoch {added}: {fault:?}"
        ));
    }
    stand(&keys, place, group).await
}

pub async fn join<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    named(host, held, place, &group.group_id).await?;
    let mut on = stand(&keys, place, group).await?;
    let Some((leaf, added, false)) = my_leaf(host, held, group).await? else {
        if on.is_none() {
            keys.forget(place.to_owned()).await?;
        }
        return Ok(on.is_some());
    };
    let has_nothing_to_move_to = |on: Stand| on.leaf == leaf || on.epoch >= group.epoch;
    if !on.is_some_and(has_nothing_to_move_to) {
        let goes = goes_by_the_leaf_before(host, held, place, group, (on, added));
        on = Box::pin(goes).await?;
    }
    if on.is_some_and(has_nothing_to_move_to) {
        return Ok(true);
    }
    let Some(welcome) = G::welcome(host, place, added).await? else {
        return Ok(on.is_some());
    };
    let commit = commit_at::<G>(host, place, added).await?;
    let commit = commit.as_deref();
    let stood = match on {
        Some(on) => {
            if let Some(next) = commit_at::<G>(host, place, on.epoch).await? {
                settled(&keys, place, &next).await?;
            }
            Some(keys.snapshot(place.to_owned()).await?)
        }
        None => None,
    };
    let (to, stood) = ((&keys, place, leaf), stood.as_deref());
    let by_welcome = async { Ok(welcomed(&keys, place, &welcome, commit).await.is_ok()) };
    let by_archive = G::recover(host, held, place, group);
    let by_keys_left = welcomed_by_keys_left(host, held, place, &welcome, commit);
    let entered = reaches_or_stays_as_it_stood(to, stood, by_welcome).await?
        || reaches_or_stays_as_it_stood(to, stood, by_archive).await?
        || reaches_or_stays_as_it_stood(to, stood, by_keys_left).await?;
    let is_in = entered || stood.is_some();
    if is_in {
        G::entered(host, held, place).await?;
    }
    Ok(is_in)
}

pub async fn apply<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    from: u64,
    to: u64,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let mut at = from;
    while at < to {
        let commits = G::commits(host, place, at, PAGE.min((to - at) as u32)).await?;
        if commits.is_empty() {
            return Err(fault(format!("{place} holds no commit at epoch {at}")));
        }
        for (epoch, commit) in commits {
            if epoch != at {
                return Err(fault(format!(
                    "{place}'s commit at {epoch} is not the one at {at}"
                )));
            }
            let heard = match heard(&keys, place, commit).await {
                Ok(Heard::Unheard) => Err(None),
                Ok(heard) => Ok(heard),
                Err(fault) => Err(Some(fault)),
            };
            let heard = match heard {
                Ok(heard) => heard,
                Err(fault) => {
                    let Some(resumed) = recovered(host, held, place, at).await? else {
                        return fault.map_or(Ok(false), Err);
                    };
                    at = resumed;
                    G::entered(host, held, place).await?;
                    break;
                }
            };
            if matches!(heard, Heard::Removed) {
                return Ok(false);
            }
            at += 1;
            G::entered(host, held, place).await?;
        }
    }
    Ok(true)
}

async fn heard<K: Keys>(keys: &K, place: &str, commit: Vec<u8>) -> Result<Heard, Error> {
    if settled(keys, place, &commit).await? {
        return Ok(Heard::Moved);
    }
    keys.hear(place.to_owned(), commit).await
}

async fn recovered<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    at: u64,
) -> Result<Option<u64>, Error> {
    let Some(group) = G::group(host, place).await? else {
        return Ok(None);
    };
    if !G::recover(host, held, place, &group).await? {
        return Ok(None);
    }
    let resumed = held.keys(host).epoch(place.to_owned()).await?;
    Ok(resumed.filter(|resumed| *resumed > at))
}

pub async fn follow<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let followed = followed(host, held, place, group).await;
    turn.end().await?;
    followed
}

async fn followed<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    if !join(host, held, place, group).await? {
        return Ok(false);
    }
    let reached = reached(host, held, place, group.epoch).await?;
    let epoch = held.keys(host).epoch(place.to_owned()).await?;
    Ok(reached && epoch == Some(group.epoch))
}

/// Brings this device's state of the group at a place up to an epoch, by the commits that made it. A
/// commit of this device's own stands there whatever took the group's place since.
pub async fn reach<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    epoch: u64,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let reached = reached(host, held, place, epoch).await;
    turn.end().await?;
    reached
}

async fn reached<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    epoch: u64,
) -> Result<bool, Error> {
    match held.keys(host).epoch(place.to_owned()).await? {
        Some(mine) if mine < epoch => apply(host, held, place, mine, epoch).await,
        Some(_) => Ok(true),
        None => Ok(false),
    }
}

pub async fn seal<G: Program, T>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    land: impl Future<Output = Result<T, Error>>,
) -> Result<Option<T>, Error> {
    found(host, held, place).await?;
    let refusal = match land.await {
        Ok(landed) => return Ok(Some(landed)),
        Err(refusal) => refusal,
    };
    match follow_what_stands(host, held, place).await? {
        true => Ok(None),
        false => Err(refusal),
    }
}

/// Founds the group of a place where none stands yet, unless this device has founded it already: the op
/// that was sent for that one may land still, and the network's group is then the one it was sent for.
pub async fn found<G: Program>(host: &G::Host, held: &Held<G>, place: &str) -> Result<(), Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let founded = match keys.epoch(place.to_owned()).await {
        Ok(None) => keys.found(place.to_owned()).await,
        founded => founded.map(drop),
    };
    turn.end().await?;
    founded
}

/// Follows the group that stands at a place this device founded one for, its own or another's, and
/// answers whether one does. Where none does, what was founded here is kept.
pub async fn follow_what_stands<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
) -> Result<bool, Error> {
    let Some(group) = G::group(host, place).await? else {
        return Ok(false);
    };
    follow(host, held, place, &group).await?;
    Ok(true)
}
