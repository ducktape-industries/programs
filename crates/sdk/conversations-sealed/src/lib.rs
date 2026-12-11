//! A client's side of conversations' sealed conversations over mls-view: each place's group, the
//! account's device group, and the archive its devices keep of each epoch they enter, from which
//! another device of the account opens posts from before it joined.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::marker::PhantomData;

use conversations::{Group, MlsRow, Op, Resource};
use error::Error;
use mls_keys::{Ending, Keys, Store};
use mls_member::{Heard, Past};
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
    type Local: Default;
    type Host: Device;
    type Kept;
    type Keys<'a>: Keys
    where
        Self: 'a;

    fn open(
        host: &Self::Host,
        chain: Vec<u8>,
        account: u64,
    ) -> impl Future<Output = Result<Self::Kept, Error>>;
    fn keys<'a>(host: &'a Self::Host, kept: &'a Self::Kept) -> Self::Keys<'a>;
    fn resource(place: &str) -> Resource;
    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8>;
    fn submit(host: &Self::Host, op: Op) -> impl Future<Output = Sent>;
}

#[derive(Default)]
pub struct Local<L> {
    pub client: L,
    devices: RefCell<Option<(String, u64)>>,
    kept: RefCell<Option<String>>,
    emulation: RefCell<Option<Vec<u8>>>,
    archives: RefCell<Vec<Op>>,
}

pub struct Sealed<C>(PhantomData<C>);

pub type Held<C> = mls_view::Held<Sealed<C>>;

pub fn devices_place(program: &str, account: u64, generation: u64) -> String {
    format!("devices/{program}/{account}/{generation}")
}

enum Place {
    Devices { account: u64, generation: u64 },
    Room(Resource),
}

fn devices_of(place: &str) -> Option<(u64, u64)> {
    let (rest, generation) = place.strip_prefix("devices/")?.rsplit_once('/')?;
    let (program, account) = rest.rsplit_once('/')?;
    let (account, generation) = (account.parse().ok()?, generation.parse().ok()?);
    (devices_place(program, account, generation) == place).then_some((account, generation))
}

fn place_of<C: Client>(place: &str) -> Place {
    match devices_of(place) {
        Some((account, generation)) => Place::Devices {
            account,
            generation,
        },
        None => Place::Room(C::resource(place)),
    }
}

async fn kept<C: Client>(host: &C::Host, held: &Held<C>) -> Result<String, Error> {
    if let Some(kept) = held.local.kept.borrow().clone() {
        return Ok(kept);
    }
    let stored = conversations::view::stored(|asked| host.query(asked)).await?;
    let kept = stored.program(C::PROGRAM).to_owned();
    *held.local.kept.borrow_mut() = Some(kept.clone());
    Ok(kept)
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
    type Local = Local<C::Local>;
    type Host = C::Host;
    type Kept = C::Kept;
    type Keys<'a>
        = C::Keys<'a>
    where
        Self: 'a;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        match place_of::<C>(place) {
            Place::Devices { .. } => conversations::group_id(chain, place),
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
        let Place::Room(resource) = place_of::<C>(place) else {
            return Ok(());
        };
        if let Err(fault) = keep_archive(host, held, resource, place, epoch).await {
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

async fn keep_archive<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    resource: Resource,
    place: &str,
    epoch: u64,
) -> Result<(), Error> {
    let Some((devices, generation)) = held.local.devices.borrow().clone() else {
        return Ok(());
    };
    let keys = held.keys(host);
    let Some(devices_epoch) = keys.epoch(devices.clone()).await? else {
        return Ok(());
    };
    let key = archive_key(&keys, &devices).await?;
    let snapshot = keys.snapshot(place.to_owned()).await?;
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

async fn found<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    kept: &str,
    generation: u64,
) -> Result<bool, Error> {
    let place = devices_place(kept, held.account, generation);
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
    let kept = kept::<C>(host, held).await?;
    let Some((generation, group)) = device_group::<C>(host, held.account).await? else {
        return found::<C>(host, held, &kept, 0).await;
    };
    let place = devices_place(&kept, held.account, generation);
    let kinds = [identity::DeviceKind::Person];
    let targets = mls_view::targets_of::<Sealed<C>>(host, &[held.account], &kinds).await?;
    if !mls_view::follow(host, held, &place, &group).await? {
        let mine = mls_view::my_leaf(host, held, &group).await?;
        let mine = mine.map(|(index, ..)| index);
        let (removes, _) = mls_view::changes(&group, &targets);
        let live = (group.leaves.iter().enumerate()).any(|(index, leaf)| {
            let index = index as u32;
            leaf.is_some() && Some(index) != mine && !removes.contains(&index)
        });
        return match live {
            true => Ok(false),
            false => found::<C>(host, held, &kept, generation + 1).await,
        };
    }
    *held.local.devices.borrow_mut() = Some((place.clone(), generation));
    let plan = mls_view::plan::<Sealed<C>>(host, &group, &targets).await?;
    let keys = held.keys(host);
    let nothing_to_commit = plan.is_empty() && keys.advertises(place.clone()).await?;
    if nothing_to_commit {
        return Ok(true);
    }
    let turn = keys.turn().await?;
    let proposed = async {
        let current = archive_key(&keys, &place).await?;
        let (commit, welcome) = match plan.is_empty() {
            true => keys.advertise(place.clone()).await?,
            false => {
                let (adds, removes) = (plan.key_packages(), plan.removes.clone());
                keys.propose(place.clone(), adds, removes).await?
            }
        };
        let next = next_archive_key(&keys, &place).await?;
        let chain = seal(&next, &chain_label(&place, group.epoch + 1), &current)?;
        Ok::<_, Error>((commit, welcome, chain))
    }
    .await;
    turn.end().await?;
    let (commit, welcome, chain) = proposed?;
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

async fn key_at<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    generation: u64,
    devices_epoch: u64,
) -> Result<Option<[u8; KEY]>, Error> {
    let devices = devices_place(&kept::<C>(host, held).await?, held.account, generation);
    let keys = held.keys(host);
    let Some(at) = keys.epoch(devices.clone()).await? else {
        return Ok(None);
    };
    if devices_epoch > at {
        return Ok(None);
    }
    let mut links = BTreeMap::new();
    let mut from = devices_epoch + 1;
    while from <= at {
        let asked = conversations::ask::ArchiveChain {
            program: C::PROGRAM.into(),
            account: held.account,
            generation,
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
    let top = archive_key(&keys, &devices).await?;
    walk(&devices, top, at, devices_epoch, &links).map(Some)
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

pub async fn unbound<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let shared = keys.shared(place.to_owned()).await?;
    Ok(shared && !keys.bound(place.to_owned()).await?)
}

pub async fn room_plan<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
    accounts: &[u64],
) -> Result<RoomPlan, Error> {
    let kinds = [identity::DeviceKind::Person];
    let targets = mls_view::targets_of::<Sealed<C>>(host, accounts, &kinds).await?;
    let keys = held.keys(host);
    let own = keys.leaf(place.to_owned()).await?;
    let shared = keys.shared(place.to_owned()).await?;
    let mut wanted = Vec::new();
    let mut live = false;
    let mut own_key = None;
    let kept = kept::<C>(host, held).await?;
    for (account, devices) in targets {
        let mine = account == held.account;
        let moved = moved::<C>(host, &kept, group, account, mine && shared).await?;
        if mine {
            live = match &moved {
                Some(leaf) => keys.holds_key(leaf.mls_signature_key).await?,
                None => !shared && holds_any(&keys, &devices).await?,
            };
            own_key = moved.as_ref().map(|leaf| leaf.mls_signature_key);
        }
        match moved {
            Some(leaf) => wanted.push(leaf),
            None => wanted.extend(devices.into_iter().map(|target| mls_member::Target {
                device: target.device,
                mls_signature_key: target.mls_signature_key,
            })),
        }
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

async fn holds_any<K: Keys>(keys: &K, devices: &[mls_view::Target]) -> Result<bool, Error> {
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
    in_place: bool,
) -> Result<Option<mls_member::Target>, Error> {
    let asked = conversations::ask::AccountKey {
        program: C::PROGRAM.into(),
        account,
    };
    let Some(row) = host.query(asked).await?.filter(|row| !row.retired) else {
        return Ok(None);
    };
    let leaf = mls_member::Target {
        device: conversations::account_device(kept, account),
        mls_signature_key: row.mls_signature_key,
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

fn uploads_cursor(kept: &str) -> String {
    format!("account uploads/{kept}")
}

pub async fn account<C: Client>(host: &C::Host, held: &Held<C>) -> Result<(), Error> {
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
    retain_uploads::<C>(host, held, &devices, generation).await?;
    match key {
        Some(key) => publish_account_packages::<C>(host, held, &devices, &key, &emulation).await,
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
    let asked = conversations::ask::AccountKey {
        program: C::PROGRAM.into(),
        account: held.account,
    };
    let keys = held.keys(host);
    let row = host.query(asked).await?;
    let ours = row.filter(|row| row.devices == devices && !row.retired);
    if let Some(row) = ours {
        if keys.holds_key(row.mls_signature_key).await? {
            return Ok(Some(row.mls_signature_key));
        }
        let Some(key) = key_at::<C>(host, held, generation, row.epoch).await? else {
            return Ok(None);
        };
        let label = account_key_label(devices, row.epoch);
        let opened = open(&key, &label, &row.sealed)
            .ok_or_else(|| fault("the account key does not open"))?;
        let public = hold_account_key(&keys, opened).await?;
        return match public == row.mls_signature_key {
            true => Ok(Some(public)),
            false => Err(fault("the sealed account key is not the one its row names")),
        };
    }
    if !keys.all_vc(devices.to_owned()).await? {
        return Ok(None);
    }
    let epoch = (keys.epoch(devices.to_owned()).await?)
        .ok_or_else(|| fault(format!("this device holds no group of {devices}")))?;
    let (public, kept) = keys.account_key().await?;
    let key = archive_key(&keys, devices).await?;
    let sealed = seal(&key, &account_key_label(devices, epoch), &kept)?;
    let op = Op::AccountKey {
        program: C::PROGRAM.into(),
        generation,
        epoch,
        mls_signature_key: public,
        sealed,
    };
    C::submit(host, op).await.taken()?;
    hold_account_key(&keys, kept).await?;
    Ok(Some(public))
}

async fn retain_uploads<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    devices: &str,
    generation: u64,
) -> Result<(), Error> {
    let cursor = uploads_cursor(&kept::<C>(host, held).await?);
    let keys = held.keys(host);
    let from = keys.cursor(cursor.clone()).await?;
    let asked = conversations::ask::AccountUploads {
        program: C::PROGRAM.into(),
        account: held.account,
        from,
        limit: PAGE,
    };
    let rows = host.query(asked).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut opened = Vec::new();
    for (n, epoch, sealed) in rows {
        let upload = match key_at::<C>(host, held, generation, epoch).await? {
            Some(key) => open(&key, &upload_label(devices, epoch), &sealed),
            None => None,
        };
        opened.push((n, upload));
    }
    let turn = keys.turn().await?;
    let retained = async {
        for (n, upload) in opened {
            if let Some(upload) = upload {
                keys.retain(devices.to_owned(), upload).await?;
            }
            keys.read_to(cursor.clone(), n + 1).await?;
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
    devices: &str,
    key: &[u8; KEY],
    emulation: &[u8],
) -> Result<(), Error> {
    let device = conversations::account_device(&kept::<C>(host, held).await?, held.account);
    if !<Sealed<C> as Program>::key_packages(host, vec![device])
        .await?
        .is_empty()
    {
        return Ok(());
    }
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let made = async {
        let count = mls_view::KEY_PACKAGES as u32;
        let (key_packages, upload) =
            (keys.account_key_packages(*key, emulation.to_vec(), count)).await?;
        let epoch = (keys.epoch(devices.to_owned()).await?)
            .ok_or_else(|| fault(format!("this device holds no group of {devices}")))?;
        let archive = archive_key(&keys, devices).await?;
        let sealed = seal(&archive, &upload_label(devices, epoch), &upload)?;
        Ok::<_, Error>(Op::PublishAccountKeyPackages {
            program: C::PROGRAM.into(),
            key_packages,
            last_resort: None,
            upload: sealed,
        })
    }
    .await;
    turn.end().await?;
    C::submit(host, made?).await.taken()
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
    let Some(key) = key_at::<C>(host, held, row.generation, row.devices_epoch).await? else {
        return Ok(None);
    };
    let label = row_label(&resource, held.account, epoch);
    let snapshot =
        open(&key, &label, &row.sealed).ok_or_else(|| fault("an archive row does not open"))?;
    Past::open(&snapshot).map(Some).map_err(refused)
}
