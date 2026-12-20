//! The device side of a program's MLS groups (J-997): this device's member behind mls-keys' `Keys`,
//! its device entry and KeyPackages published, and each place's group founded, joined by a Welcome or
//! entered through the group's door, and followed commit by commit, in a view or a node.
use std::collections::BTreeMap;
use std::rc::Rc;

use error::Error;
use futures::lock::Mutex;
pub use mls_groups::Group;
use mls_keys::{Ending, Heard, Keys};
use mls_member::Refused;

pub use mls_keys::{self, Agreement, Store, mls_member};

#[cfg(feature = "view")]
mod in_view;
#[cfg(test)]
mod tests;

const PAGE: u32 = 200;
pub const KEY_PACKAGES: usize = 8;

pub struct Status {
    pub time: u64,
    pub chain_id: String,
}

pub trait Device: Store {
    const KIND: identity::DeviceKind;

    fn status(&self) -> impl Future<Output = Result<Status, Error>>;
    fn sign(&self, purpose: &str, message: Vec<u8>)
    -> impl Future<Output = Result<Vec<u8>, Error>>;
    fn submit(&self, op: identity::Op) -> impl Future<Output = Result<(), Error>>;
    fn query<A: program::Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<A::Reply, Error>>;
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
    fn entered(
        _host: &Self::Host,
        _held: &Held<Self>,
        _place: &str,
        _epoch: u64,
    ) -> impl Future<Output = Result<(), Error>>
    where
        Self: Sized,
    {
        async { Ok(()) }
    }
    fn door(
        _host: &Self::Host,
        _place: &str,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, Error>> {
        async { Ok(None) }
    }
    fn open_door(
        _host: &Self::Host,
        _place: &str,
        _door: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> {
        async { Ok(()) }
    }
    fn enter(
        _host: &Self::Host,
        _place: &str,
        _commit: Vec<u8>,
    ) -> impl Future<Output = Result<Entry, Error>> {
        async { Ok(Entry::Refused) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Taken,
    Refused,
    InDoubt,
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

pub struct Add {
    pub device: Vec<u8>,
    pub key_package: Vec<u8>,
}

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

pub fn network(chain_id: &str) -> String {
    chain_id
        .parse::<ducklink::ChainId>()
        .map_or_else(|_| chain_id.to_owned(), |chain| chain.label)
}

pub async fn ready<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
) -> Result<Rc<Held<G>>, Error> {
    let status = host.status().await?;
    let chain = network(&status.chain_id).into_bytes();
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

pub async fn ready_shared<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
) -> Result<Option<Rc<Held<G>>>, Error> {
    if !host.shares_turns().await {
        return Ok(None);
    }
    ready(host, slot, me).await.map(Some)
}

pub async fn publish<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
    signer: &[u8],
) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    let keys = held.keys(host);
    let mls_signature_key = keys.signature_key().await?;
    let agreement_key = keys.agreement().await?;
    let message =
        identity::device_entry_message(&held.chain, me, signer, &agreement_key, &mls_signature_key);
    let signature = host.sign(identity::DEVICE_ENTRY_PURPOSE, message).await?;
    let op = identity::Op::PublishDeviceEntry {
        kind: <G::Host as Device>::KIND,
        program: G::PROGRAM.into(),
        agreement_key,
        mls_signature_key,
        signature,
    };
    host.submit(op).await?;
    publish_key_packages(host, &held).await
}

async fn publish_key_packages<G: Program>(host: &G::Host, held: &Held<G>) -> Result<(), Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let made = keys.key_packages(KEY_PACKAGES as u32).await;
    turn.end().await?;
    let (key_packages, last_resort) = made?;
    G::publish_key_packages(host, key_packages, last_resort).await
}

pub async fn is_live<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
    signer: &[u8],
) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    let keys = held.keys(host);
    let asked = identity::ask::DeviceEntry {
        key: signer.to_vec(),
        program: G::PROGRAM.into(),
    };
    let Some(record) = host.query(asked).await? else {
        return Ok(false);
    };
    let (key, agreement) = (keys.signature_key().await?, keys.agreement().await?);
    let entry = record.entries.first();
    let live = entry
        .is_some_and(|entry| entry.mls_signature_key == key && entry.agreement_key == agreement);
    if live {
        let offered = G::key_packages(host, vec![signer.to_vec()]).await?;
        let one_time = match offered.into_iter().next() {
            Some(add) => keys.last_resort(add.key_package).await? == Some(false),
            None => false,
        };
        if !one_time {
            publish_key_packages(host, &held).await?;
        }
    }
    Ok(live)
}

pub async fn targets_of<G: Program>(
    host: &G::Host,
    accounts: &[u64],
    kinds: &[identity::DeviceKind],
) -> Result<BTreeMap<u64, Vec<Target>>, Error> {
    let mut targets = BTreeMap::new();
    for &account in accounts {
        let mut held = Vec::new();
        let mut page = identity::PageRequest::first(u64::from(PAGE));
        loop {
            let asked = identity::ask::DeviceEntries {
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
                Some(next) => page = identity::PageRequest::resume(Some(next), u64::from(PAGE)),
                None => break,
            }
        }
        targets.insert(account, held);
    }
    Ok(targets)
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
    let mut mine = Vec::new();
    for (index, leaf) in group.leaves.iter().enumerate() {
        let Some(leaf) = leaf else {
            continue;
        };
        if keys.holds_key(leaf.mls_signature_key).await? {
            mine.push((index, leaf));
        }
    }
    let nearest = (mine.into_iter()).min_by_key(|(_, leaf)| leaf.mls_signature_key == device);
    Ok(nearest.map(|(index, leaf)| (index as u32, leaf.added, leaf.rejoining)))
}

pub async fn join<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let Some((leaf, added, false)) = my_leaf(host, held, group).await? else {
        keys.forget(place.to_owned()).await?;
        return enter(host, held, place, group).await;
    };
    let local = keys.epoch(place.to_owned()).await?;
    let stale = keys.leaf(place.to_owned()).await? != Some(leaf);
    let entered_already = local.is_some_and(|epoch| epoch >= added) && !stale;
    if entered_already {
        return Ok(true);
    }
    let welcomed = match G::welcome(host, place, added).await? {
        Some(welcome) => {
            keys.join(place.to_owned(), welcome).await.is_ok()
                || G::recover(host, held, place, group).await?
        }
        None => false,
    };
    if !welcomed {
        return enter(host, held, place, group).await;
    }
    if let Some(epoch) = keys.epoch(place.to_owned()).await? {
        G::entered(host, held, place, epoch).await?;
    }
    Ok(true)
}

async fn own_leaf<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    group: &Group,
) -> Result<Option<u32>, Error> {
    let key = held.keys(host).signature_key().await?;
    let leaves = group.leaves.iter().enumerate();
    let mine: Vec<(u32, &mls_groups::Leaf)> = leaves
        .filter_map(|(index, leaf)| Some((index as u32, leaf.as_ref()?)))
        .filter(|(_, leaf)| leaf.account == held.account)
        .collect();
    if let Some((index, _)) = mine.iter().find(|(_, leaf)| leaf.mls_signature_key == key) {
        return Ok(Some(*index));
    }
    if mine.is_empty() {
        return Ok(None);
    }
    let kinds = [<G::Host as Device>::KIND];
    let targets = targets_of::<G>(host, &[held.account], &kinds).await?;
    let mut devices = targets.get(&held.account).into_iter().flatten();
    let Some(device) = devices.find(|target| target.mls_signature_key == key) else {
        return Ok(None);
    };
    let seat = mine.iter().find(|(_, leaf)| leaf.device == device.device);
    Ok(seat.map(|(index, _)| *index))
}

async fn enter<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    let Some(door) = G::door(host, place).await? else {
        return Ok(false);
    };
    let own = own_leaf(host, held, group).await?;
    let keys = held.keys(host);
    let commit = match keys.enter(place.to_owned(), door, own).await {
        Err(fault) if fault.code == mls_keys::UNKNOWN_CALL => return Ok(false),
        entering => entering?,
    };
    match G::enter(host, place, commit).await? {
        Entry::Taken => {
            keys.settle(place.to_owned(), true).await?;
            if let Some(epoch) = keys.epoch(place.to_owned()).await? {
                G::entered(host, held, place, epoch).await?;
            }
            Ok(true)
        }
        Entry::Refused => {
            keys.forget(place.to_owned()).await?;
            Ok(false)
        }
        Entry::InDoubt => Ok(false),
    }
}

pub async fn keep_door<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
) -> Result<(), Error> {
    let keys = held.keys(host);
    if keys.epoch(place.to_owned()).await? != Some(group.epoch) {
        return Ok(());
    }
    if G::door(host, place).await?.is_some() {
        return Ok(());
    }
    let door = match keys.door(place.to_owned()).await {
        Err(fault) if fault.code == mls_keys::UNKNOWN_CALL => return Ok(()),
        door => door?,
    };
    G::open_door(host, place, door).await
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
                    if let Some(resumed) = recovered(host, held, place, at).await? {
                        at = resumed;
                        G::entered(host, held, place, at).await?;
                        break;
                    }
                    return match fault {
                        Some(fault) => Err(fault),
                        None => match G::group(host, place).await? {
                            Some(group) => enter(host, held, place, &group).await,
                            None => Ok(false),
                        },
                    };
                }
            };
            if matches!(heard, Heard::Removed) {
                return Ok(false);
            }
            at += 1;
            G::entered(host, held, place, at).await?;
        }
    }
    Ok(true)
}

async fn heard<K: Keys>(keys: &K, place: &str, commit: Vec<u8>) -> Result<Heard, Error> {
    if let Some(own) = keys.pending(place.to_owned()).await? {
        let landed = own == commit;
        keys.settle(place.to_owned(), landed).await?;
        if landed {
            return Ok(Heard::Moved);
        }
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
    let keys = held.keys(host);
    let reached = match keys.epoch(place.to_owned()).await? {
        Some(mine) if mine < group.epoch => apply(host, held, place, mine, group.epoch).await?,
        Some(_) => true,
        None => false,
    };
    Ok(reached && keys.epoch(place.to_owned()).await? == Some(group.epoch))
}

pub async fn seal<G: Program, T>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    land: impl Future<Output = Result<T, Error>>,
) -> Result<Option<T>, Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let founded = keys.found(place.to_owned()).await;
    turn.end().await?;
    founded?;
    let refusal = match land.await {
        Ok(landed) => return Ok(Some(landed)),
        Err(refusal) => refusal,
    };
    match G::group(host, place).await? {
        Some(group) => {
            follow(host, held, place, &group).await?;
            Ok(None)
        }
        None => {
            let turn = keys.turn().await?;
            let forgot = keys.forget(place.to_owned()).await;
            turn.end().await?;
            forgot?;
            Err(refusal)
        }
    }
}
