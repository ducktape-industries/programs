//! A client's side of conversations' sealed conversations over mls-view: each place's group, the
//! account's device group, and the archive its devices keep of each epoch they enter, from which
//! another device of the account opens posts from before it joined.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::marker::PhantomData;

use conversations::{Group, MlsRow, Op, Resource};
use error::Error;
use mls_member::{Heard, Member, Past};
use mls_view::{Add, Device, Program, fault, refused};

#[cfg(test)]
mod tests;

pub const ARCHIVE_LABEL: &str = "conversations archive";
const KEY: usize = 32;
const NONCE: usize = 24;
const PAGE: u32 = 200;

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
    const DEVICE_SECRET: &'static str;
    const STATE_KEY: &'static str;
    const STATE: &'static str;
    type Local: Default;
    type Host: Device;

    fn resource(place: &str) -> Resource;
    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8>;
    fn submit(host: &Self::Host, op: Op) -> impl Future<Output = Sent>;
}

#[derive(Default)]
pub struct Local<L> {
    pub client: L,
    devices: RefCell<Option<(String, u64)>>,
    archives: RefCell<Vec<Op>>,
}

pub struct Sealed<C>(PhantomData<C>);

pub type Held<C> = mls_view::Held<Sealed<C>>;

pub fn devices_place<C: Client>(account: u64, generation: u64) -> String {
    format!("devices/{}/{account}/{generation}", C::PROGRAM)
}

enum Place {
    Devices { account: u64, generation: u64 },
    Room(Resource),
}

fn place_of<C: Client>(place: &str) -> Place {
    let prefix = format!("devices/{}/", C::PROGRAM);
    let parsed = (place.strip_prefix(&prefix))
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(account, generation)| Some((account.parse().ok()?, generation.parse().ok()?)));
    match parsed {
        Some((account, generation)) => Place::Devices {
            account,
            generation,
        },
        None => Place::Room(C::resource(place)),
    }
}

async fn device_group<C: Client>(
    host: &C::Host,
    account: u64,
) -> Result<Option<(u64, Group)>, Error> {
    let asked = conversations::ask::DeviceGroup {
        program: C::PROGRAM.into(),
        account,
    };
    host.query(asked).await
}

impl<C: Client> Program for Sealed<C> {
    const PROGRAM: &'static str = C::PROGRAM;
    const DEVICE_SECRET: &'static str = C::DEVICE_SECRET;
    const STATE_KEY: &'static str = C::STATE_KEY;
    const STATE: &'static str = C::STATE;
    type Local = Local<C::Local>;
    type Host = C::Host;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        match place_of::<C>(place) {
            Place::Devices { .. } => conversations::group_id(chain, place),
            Place::Room(_) => C::room_group_id(chain, place),
        }
    }

    async fn group(host: &C::Host, place: &str) -> Result<Option<Group>, Error> {
        match place_of::<C>(place) {
            Place::Devices {
                account,
                generation,
            } => Ok(device_group::<C>(host, account)
                .await?
                .filter(|(current, _)| *current == generation)
                .map(|(_, group)| group)),
            Place::Room(resource) => host.query(conversations::ask::Group { resource }).await,
        }
    }

    async fn welcome(host: &C::Host, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        match place_of::<C>(place) {
            Place::Devices {
                account,
                generation,
            } => {
                let asked = conversations::ask::DeviceWelcome {
                    program: C::PROGRAM.into(),
                    account,
                    generation,
                    epoch,
                };
                host.query(asked).await
            }
            Place::Room(resource) => {
                let asked = conversations::ask::Welcome { resource, epoch };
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
        match place_of::<C>(place) {
            Place::Devices {
                account,
                generation,
            } => {
                let asked = conversations::ask::DeviceCommits {
                    program: C::PROGRAM.into(),
                    account,
                    generation,
                    from,
                    limit,
                };
                host.query(asked).await
            }
            Place::Room(resource) => {
                let asked = conversations::ask::Commits {
                    resource,
                    from,
                    limit,
                };
                host.query(asked).await
            }
        }
    }

    async fn key_packages(host: &C::Host, devices: Vec<Vec<u8>>) -> Result<Vec<Add>, Error> {
        let asked = conversations::ask::KeyPackages {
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

    async fn rejoin(host: &C::Host, place: &str) -> Result<(), Error> {
        match place_of::<C>(place) {
            Place::Devices { .. } => Err(fault(
                "a device group takes no rejoin: a live device of the account adds this one again, or with none this one starts the next generation",
            )),
            Place::Room(resource) => C::submit(host, Op::Rejoin { resource }).await.taken(),
        }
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

    async fn entered(host: &C::Host, held: &Held<C>, place: &str, epoch: u64) -> Result<(), Error> {
        if let Place::Room(resource) = place_of::<C>(place)
            && let Err(fault) = keep_archive(held, resource, place, epoch)
        {
            host.log(&format!(
                "archive: {place} at epoch {epoch} is not kept: {fault:?}"
            ));
        }
        Ok(())
    }
}

pub fn row_label(resource: &Resource, account: u64, epoch: u64) -> String {
    format!("archive {} {account} {epoch}", resource.key())
}

pub fn chain_label(devices: &str, epoch: u64) -> String {
    format!("archive chain {devices} {epoch}")
}

fn as_key(bytes: Vec<u8>) -> Result<[u8; KEY], Error> {
    bytes
        .try_into()
        .map_err(|_| fault("an archive key is not 32 bytes"))
}

pub fn archive_key(member: &Member, devices: &str) -> Result<[u8; KEY], Error> {
    as_key(
        member
            .export(devices, ARCHIVE_LABEL, KEY)
            .map_err(refused)?,
    )
}

pub fn next_archive_key(member: &Member, devices: &str) -> Result<[u8; KEY], Error> {
    as_key(
        member
            .export_pending(devices, ARCHIVE_LABEL, KEY)
            .map_err(refused)?,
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
) -> Result<[u8; KEY], Error> {
    let mut key = key;
    for epoch in ((to + 1)..=from).rev() {
        let Some(sealed) = links.get(&epoch) else {
            return Err(fault(format!(
                "{devices} keeps no archive chain at epoch {epoch}"
            )));
        };
        let opened = open(&key, &chain_label(devices, epoch), sealed)
            .ok_or_else(|| fault(format!("{devices}'s chain at epoch {epoch} does not open")))?;
        key = as_key(opened)?;
    }
    Ok(key)
}

fn keep_archive<C: Client>(
    held: &Held<C>,
    resource: Resource,
    place: &str,
    epoch: u64,
) -> Result<(), Error> {
    let Some((devices, generation)) = held.local.devices.borrow().clone() else {
        return Ok(());
    };
    let (devices_epoch, key, snapshot) = {
        let member = held.member.borrow();
        let Some(devices_epoch) = member.epoch(&devices) else {
            return Ok(());
        };
        let key = archive_key(&member, &devices)?;
        (devices_epoch, key, member.snapshot(place).map_err(refused)?)
    };
    let sealed = seal(&key, &row_label(&resource, held.account, epoch), &snapshot)?;
    let op = Op::Archive {
        resource,
        epoch,
        generation,
        devices_epoch,
        sealed,
    };
    held.local.archives.borrow_mut().push(op);
    Ok(())
}

pub async fn send_archives<C: Client>(host: &C::Host, held: &Held<C>) {
    let queued = std::mem::take(&mut *held.local.archives.borrow_mut());
    for op in queued {
        match C::submit(host, op.clone()).await {
            Sent::Taken => {}
            Sent::Refused(refusal) => host.log(&format!("archive: refused: {refusal:?}")),
            Sent::Unknown(_) => held.local.archives.borrow_mut().push(op),
        }
    }
}

async fn found<C: Client>(host: &C::Host, held: &Held<C>, generation: u64) -> Result<bool, Error> {
    let place = devices_place::<C>(held.account, generation);
    let op = Op::SealDevices {
        program: C::PROGRAM.into(),
        generation,
    };
    let land = async { C::submit(host, op).await.taken() };
    let founded = mls_view::seal(host, held, &place, land).await?.is_some();
    if founded {
        *held.local.devices.borrow_mut() = Some((place, generation));
    }
    Ok(founded)
}

pub async fn devices<C: Client>(host: &C::Host, held: &Held<C>) -> Result<bool, Error> {
    let Some((generation, group)) = device_group::<C>(host, held.account).await? else {
        return found::<C>(host, held, 0).await;
    };
    let place = devices_place::<C>(held.account, generation);
    let kinds = [identity::DeviceKind::Person];
    let targets = mls_view::targets_of::<Sealed<C>>(host, &[held.account], &kinds).await?;
    if !mls_view::follow(host, held, &place, &group).await? {
        let mine = mls_view::my_leaf(held, &group).map(|(index, ..)| index);
        let (removes, _) = mls_view::changes(&group, &targets);
        let live = (group.leaves.iter().enumerate()).any(|(index, leaf)| {
            let index = index as u32;
            leaf.is_some() && Some(index) != mine && !removes.contains(&index)
        });
        return match live {
            true => Ok(false),
            false => found::<C>(host, held, generation + 1).await,
        };
    }
    *held.local.devices.borrow_mut() = Some((place.clone(), generation));
    let plan = mls_view::plan::<Sealed<C>>(host, &group, &targets).await?;
    if plan.is_empty() {
        return Ok(true);
    }
    let (commit, welcome, chain) = {
        let _turn = held.turn(host).await?;
        let proposed = {
            let mut member = held.member.borrow_mut();
            let current = archive_key(&member, &place)?;
            let (commit, welcome) =
                (member.propose(&place, &plan.key_packages(), &plan.removes)).map_err(refused)?;
            let next = next_archive_key(&member, &place)?;
            let chain = seal(&next, &chain_label(&place, group.epoch + 1), &current)?;
            (commit, welcome, chain)
        };
        held.keep(host).await?;
        proposed
    };
    let op = Op::CommitDevices {
        program: C::PROGRAM.into(),
        commit,
        welcome,
        chain,
    };
    C::submit(host, op).await.taken().map(|()| true)
}

#[derive(Default)]
pub struct History {
    pasts: BTreeMap<u64, Option<Past>>,
}

impl History {
    pub async fn open<C: Client>(
        &mut self,
        host: &C::Host,
        held: &Held<C>,
        place: &str,
        row: &MlsRow,
    ) -> Result<Option<(Vec<u8>, Vec<u8>)>, Error> {
        let past = match self.pasts.entry(row.epoch) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(slot) => slot.insert(past::<C>(host, held, place, row.epoch).await?),
        };
        let Some(past) = past else {
            return Ok(None);
        };
        match past.hear(&row.message) {
            Ok(Heard::Said(plain, sender)) => Ok(Some((plain, sender))),
            _ => Ok(None),
        }
    }
}

async fn past<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    epoch: u64,
) -> Result<Option<Past>, Error> {
    let resource = C::resource(place);
    let asked = conversations::ask::Archived {
        resource: resource.clone(),
        account: held.account,
        from: epoch,
        limit: 1,
    };
    let rows = host.query(asked).await?;
    let Some(row) = rows.into_iter().find(|row| row.epoch == epoch) else {
        return Ok(None);
    };
    let devices = devices_place::<C>(held.account, row.generation);
    let Some(at) = held.member.borrow().epoch(&devices) else {
        return Ok(None);
    };
    if row.devices_epoch > at {
        return Ok(None);
    }
    let mut links = BTreeMap::new();
    let mut from = row.devices_epoch + 1;
    while from <= at {
        let asked = conversations::ask::ArchiveChain {
            program: C::PROGRAM.into(),
            account: held.account,
            generation: row.generation,
            from,
            limit: PAGE,
        };
        let page = host.query(asked).await?;
        let Some(&(last, _)) = page.last() else {
            break;
        };
        links.extend(page);
        from = last + 1;
    }
    let top = archive_key(&held.member.borrow(), &devices)?;
    let key = walk(&devices, top, at, row.devices_epoch, &links)?;
    let label = row_label(&resource, held.account, epoch);
    let snapshot =
        open(&key, &label, &row.sealed).ok_or_else(|| fault("an archive row does not open"))?;
    Past::open(&snapshot).map(Some).map_err(refused)
}
