//! The device side of a program's MLS groups (J-997): this device's member kept sealed by its host,
//! its device entry and KeyPackages published, and each place's group founded, joined and followed
//! commit by commit, the same for every program that keeps groups by mls-groups, in a view or a node.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use error::Error;
use futures::lock::Mutex;
use mls_groups::Group;
use mls_member::{Heard, Member, Refused};

pub use mls_member;

#[cfg(feature = "view")]
mod in_view;
#[cfg(test)]
mod tests;

const PAGE: u32 = 200;
pub const KEY_PACKAGES: usize = 8;
const NONCE: usize = 24;

pub struct Status {
    pub time: u64,
    pub chain_id: String,
}

pub trait Device {
    const KIND: identity::DeviceKind;
    type Turn;

    fn status(&self) -> impl Future<Output = Result<Status, Error>>;
    fn random32(&self) -> impl Future<Output = Result<[u8; 32], Error>>;
    fn secret(&self, name: &str) -> impl Future<Output = Result<[u8; 32], Error>>;
    fn kept(&self, name: &str) -> impl Future<Output = Result<Option<Vec<u8>>, Error>>;
    fn keep(&self, name: &str, value: Vec<u8>) -> impl Future<Output = Result<(), Error>>;
    fn shares_turns(&self) -> impl Future<Output = bool>;
    fn turn(&self, name: &str) -> impl Future<Output = Result<Self::Turn, Error>>;
    fn sign(&self, purpose: &str, message: Vec<u8>)
    -> impl Future<Output = Result<Vec<u8>, Error>>;
    fn submit(&self, op: identity::Op) -> impl Future<Output = Result<(), Error>>;
    fn query<A: program::Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<A::Reply, Error>>;
    fn log(&self, line: &str);
}

pub trait Program: 'static {
    const PROGRAM: &'static str;
    const DEVICE_SECRET: &'static str;
    const STATE_KEY: &'static str;
    const STATE: &'static str;
    type Local: Default;
    type Host: Device;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8>;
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
    fn rejoin(host: &Self::Host, place: &str) -> impl Future<Output = Result<(), Error>>;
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Agreement {
    pub secret: [u8; 32],
    pub public: [u8; 32],
}

impl Agreement {
    pub fn of(secret: [u8; 32]) -> Self {
        Agreement {
            secret,
            public: seal::device_public(&secret),
        }
    }
}

pub struct Held<G: Program> {
    pub chain: Vec<u8>,
    pub account: u64,
    pub agreement: Agreement,
    pub member: RefCell<Member>,
    pub local: G::Local,
    key: [u8; 32],
    kept: RefCell<Option<Vec<u8>>>,
    shares: bool,
    alone: Mutex<()>,
}

pub enum Turn<'a, T> {
    Device(T),
    Alone(futures::lock::MutexGuard<'a, ()>),
}

impl<G: Program> std::fmt::Debug for Held<G> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Held({})", self.account)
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

impl<G: Program> Held<G> {
    pub async fn turn(&self, host: &G::Host) -> Result<Turn<'_, <G::Host as Device>::Turn>, Error> {
        if !self.shares {
            return Ok(Turn::Alone(self.alone.lock().await));
        }
        let device = host.turn(G::STATE).await?;
        self.reload(host).await?;
        Ok(Turn::Device(device))
    }

    async fn reload(&self, host: &G::Host) -> Result<(), Error> {
        let kept = host.kept(G::STATE).await?;
        let unmoved = *self.kept.borrow() == kept;
        if unmoved {
            return Ok(());
        }
        let Some(sealed) = kept.as_deref() else {
            return Ok(());
        };
        let bytes = mls_member::kept::open(&self.key, G::STATE, sealed).ok_or_else(|| {
            fault("the MLS state another instance kept does not open under this device's key")
        })?;
        let member = Member::load(&self.chain, self.account, G::group_id, &bytes);
        *self.member.borrow_mut() = member.map_err(refused)?;
        *self.kept.borrow_mut() = kept;
        Ok(())
    }

    pub fn signature_key(&self) -> [u8; 32] {
        self.member.borrow().signature_key()
    }

    pub fn sealed(&self, label: &str, plain: &[u8]) -> Result<Vec<u8>, Error> {
        let nonce =
            mls_member::random::bytes::<NONCE>().ok_or_else(|| fault("no randomness seeded"))?;
        mls_member::kept::seal(&self.key, nonce, label, plain)
            .ok_or_else(|| fault("could not seal"))
    }

    pub fn opened(&self, label: &str, kept: &[u8]) -> Option<Vec<u8>> {
        mls_member::kept::open(&self.key, label, kept)
    }

    pub async fn keep(&self, host: &G::Host) -> Result<(), Error> {
        let bytes = self.member.borrow().kept();
        let sealed = self.sealed(G::STATE, &bytes)?;
        host.keep(G::STATE, sealed.clone()).await?;
        *self.kept.borrow_mut() = Some(sealed);
        Ok(())
    }
}

pub async fn ready<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
) -> Result<Rc<Held<G>>, Error> {
    let status = host.status().await?;
    mls_member::set_time(status.time);
    if !mls_member::random::seeded() {
        mls_member::random::seed(host.random32().await?);
    }
    let chain = network(&status.chain_id).into_bytes();
    let mut made = slot.lock().await;
    let here = (made.clone()).filter(|held| held.chain == chain && held.account == me);
    if let Some(held) = here {
        return Ok(held);
    }
    let shares = host.shares_turns().await;
    let _device = match shares {
        true => Some(host.turn(G::STATE).await?),
        false => None,
    };
    let agreement = Agreement::of(host.secret(G::DEVICE_SECRET).await?);
    let key = host.secret(G::STATE_KEY).await?;
    let kept = host.kept(G::STATE).await?;
    let opened = (kept.as_deref()).and_then(|kept| mls_member::kept::open(&key, G::STATE, kept));
    if kept.is_some() && opened.is_none() {
        host.log("sealing: the kept MLS state does not open under this device's key, so this device starts a new member");
    }
    let member = match &opened {
        Some(bytes) => Member::load(&chain, me, G::group_id, bytes),
        None => Member::new(&chain, me, G::group_id),
    };
    let held = Rc::new(Held {
        chain,
        account: me,
        agreement,
        member: RefCell::new(member.map_err(refused)?),
        local: G::Local::default(),
        key,
        kept: RefCell::new(kept.filter(|_| opened.is_some())),
        shares,
        alone: Mutex::default(),
    });
    if opened.is_none() {
        held.keep(host).await?;
    }
    *made = Some(held.clone());
    Ok(held)
}

pub async fn ready_shared<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
) -> Result<Option<Rc<Held<G>>>, Error> {
    let held_shares = slot.lock().await.as_ref().map(|held| held.shares);
    let shared_across_instances = match held_shares {
        Some(shares) => shares,
        None => host.shares_turns().await,
    };
    if !shared_across_instances {
        return Ok(None);
    }
    ready(host, slot, me).await.map(Some)
}

pub async fn agreement<G: Program>(host: &G::Host, slot: &Slot<G>) -> Result<Agreement, Error> {
    if let Some(held) = slot.lock().await.as_ref() {
        return Ok(held.agreement);
    }
    Ok(Agreement::of(host.secret(G::DEVICE_SECRET).await?))
}

pub async fn publish<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
    signer: &[u8],
) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    let mls_signature_key = held.signature_key();
    let agreement_key = held.agreement.public;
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
    let _turn = held.turn(host).await?;
    let (key_packages, last_resort) = {
        let member = held.member.borrow();
        let one_time: Result<Vec<Vec<u8>>, Refused> = (0..KEY_PACKAGES)
            .map(|_| member.key_package(false))
            .collect();
        (
            one_time.map_err(refused)?,
            member.key_package(true).map_err(refused)?,
        )
    };
    held.keep(host).await?;
    G::publish_key_packages(host, key_packages, last_resort).await
}

pub async fn is_live<G: Program>(
    host: &G::Host,
    slot: &Slot<G>,
    me: u64,
    signer: &[u8],
) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    let asked = identity::ask::Device {
        key: signer.to_vec(),
    };
    let Some(record) = host.query(asked).await? else {
        return Ok(false);
    };
    let key = held.signature_key();
    let entry = record
        .entries
        .iter()
        .find(|entry| entry.program == G::PROGRAM);
    let live = entry.is_some_and(|entry| {
        entry.mls_signature_key == key && entry.agreement_key == held.agreement.public
    });
    if live {
        let offered = G::key_packages(host, vec![signer.to_vec()]).await?;
        let one_time = (offered.first())
            .and_then(|add| held.member.borrow().last_resort(&add.key_package))
            == Some(false);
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
            let asked = identity::ask::Devices {
                account,
                page: page.clone(),
            };
            let answered = host.query(asked).await?;
            for device in answered.items {
                let wanted = kinds.contains(&device.kind);
                let entry = device
                    .entries
                    .iter()
                    .find(|entry| entry.program == G::PROGRAM);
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

pub fn mine_live<G: Program>(held: &Held<G>, targets: &BTreeMap<u64, Vec<Target>>) -> bool {
    let key = held.signature_key();
    (targets.get(&held.account).into_iter().flatten()).any(|target| target.mls_signature_key == key)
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

pub fn my_leaf<G: Program>(held: &Held<G>, group: &Group) -> Option<(u32, u64, bool)> {
    let member = held.member.borrow();
    let device = held.signature_key();
    let mine = (group.leaves.iter().enumerate())
        .filter_map(|(index, leaf)| Some((index, leaf.as_ref()?)))
        .filter(|(_, leaf)| member.holds_key(&leaf.mls_signature_key));
    let (index, leaf) = mine.min_by_key(|(_, leaf)| leaf.mls_signature_key == device)?;
    Some((index as u32, leaf.added, leaf.rejoining))
}

pub async fn join<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    let Some((leaf, added, false)) = my_leaf(held, group) else {
        held.member.borrow_mut().forget(place);
        held.keep(host).await?;
        return Ok(false);
    };
    let local = held.member.borrow().epoch(place);
    let stale = held.member.borrow().leaf(place) != Some(leaf);
    if local.is_some_and(|epoch| epoch >= added) && !stale {
        return Ok(true);
    }
    let Some(welcome) = G::welcome(host, place, added).await? else {
        return Ok(false);
    };
    let joined = held.member.borrow_mut().join(place, &welcome);
    held.keep(host).await?;
    if joined.is_err() {
        G::rejoin(host, place).await?;
        return Ok(false);
    }
    let entered = held.member.borrow().epoch(place);
    if let Some(epoch) = entered {
        G::entered(host, held, place, epoch).await?;
    }
    Ok(true)
}

pub async fn apply<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    from: u64,
    to: u64,
) -> Result<bool, Error> {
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
            let heard = {
                let mut member = held.member.borrow_mut();
                match member.pending(place) {
                    Some(own) => {
                        let landed = own == commit.as_slice();
                        member.settle(place, landed).map_err(refused)?;
                        match landed {
                            true => Heard::Moved,
                            false => member.hear(place, &commit).map_err(refused)?,
                        }
                    }
                    None => member.hear(place, &commit).map_err(refused)?,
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

pub async fn follow<G: Program>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    let _turn = held.turn(host).await?;
    if !join(host, held, place, group).await? {
        return Ok(false);
    }
    let mine = held.member.borrow().epoch(place);
    let reached = match mine {
        Some(mine) if mine < group.epoch => apply(host, held, place, mine, group.epoch).await,
        Some(_) => Ok(true),
        None => Ok(false),
    };
    held.keep(host).await?;
    Ok(reached? && held.member.borrow().epoch(place) == Some(group.epoch))
}

pub async fn seal<G: Program, T>(
    host: &G::Host,
    held: &Held<G>,
    place: &str,
    land: impl Future<Output = Result<T, Error>>,
) -> Result<Option<T>, Error> {
    {
        let _turn = held.turn(host).await?;
        held.member.borrow_mut().found(place).map_err(refused)?;
        held.keep(host).await?;
    }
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
            let _turn = held.turn(host).await?;
            held.member.borrow_mut().forget(place);
            held.keep(host).await?;
            Err(refusal)
        }
    }
}
