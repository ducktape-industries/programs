//! Sealed rooms on this device, DMs and members-only groups: its device key, a sealed room's epoch
//! keys opened from their wraps, and each body sealed or opened under them with the seal crate.
//! Plaintext lives only here, in memory: chat holds ciphertext.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat::{
    Block, DeviceKey, DeviceWrap, EpochWrap, MsgRow, Op, Principal, SealedRow, WrapRow, ask,
};
use view::prelude::*;

use crate::state::Room;
use crate::words;
use crate::{Chat, Pane};

pub(crate) const DEVICE_SECRET: &str = "seal/device";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Device {
    pub(crate) secret: [u8; 32],
    pub(crate) public: [u8; 32],
}

impl Device {
    pub(crate) fn of(secret: [u8; 32]) -> Self {
        Device {
            secret,
            public: seal::device_public(&secret),
        }
    }
}

#[derive(Debug)]
pub(crate) struct RoomSeal {
    pub(crate) channel: String,
    pub(crate) readers: Vec<u64>,
    pub(crate) device: Device,
    pub(crate) epoch: u64,
    pub(crate) keys: BTreeMap<u64, [u8; 32]>,
    pub(crate) opened: crate::stamped::Stamped<BTreeMap<u64, Vec<Block>>>,
    pub(crate) asked: BTreeSet<u64>,
}

impl RoomSeal {
    pub(crate) fn waiting(&self) -> bool {
        !self.keys.contains_key(&self.epoch)
    }
}

pub(crate) type Shared = Rc<RefCell<RoomSeal>>;

#[derive(Default)]
pub(crate) struct Seals {
    pub(crate) rooms: BTreeMap<String, Shared>,
    pub(crate) tried: BTreeSet<String>,
    pub(crate) sealable: BTreeSet<String>,
    pub(crate) publication: Publication,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Publication {
    #[default]
    Reading,
    Unread,
    Missing(Device),
    Asking(Device),
    Live,
    Unsupported,
}

pub(crate) enum Read {
    Open { sealable: bool, peer_live: bool },
    Sealed(RoomSeal),
}

pub(crate) enum Unsealed {
    Held(&'static str),
    Said(String),
}

pub(crate) fn seal_moved(change: &Change, channel: &str, readers: &[u64]) -> bool {
    let epoch = chat::tables::ROOM_EPOCHS.key(&channel.to_owned());
    let wrap = chat::tables::WRAPS.key(&(channel.to_owned(), [0u8; 32], 0u64));
    let wraps = &wrap[..wrap.len() - 40];
    devices_moved(change, readers)
        || change
            .keys
            .iter()
            .any(|key| *key == epoch || key.starts_with(wraps))
}

pub(crate) fn devices_moved(change: &Change, readers: &[u64]) -> bool {
    let rows: Vec<Vec<u8>> = readers
        .iter()
        .map(|account| chat::tables::ACCOUNT_DEVICES.key(account))
        .collect();
    change
        .keys
        .iter()
        .any(|key| rows.iter().any(|row| key.starts_with(row)))
}

pub(crate) fn sealed_row(row: &MsgRow) -> bool {
    !row.deleted
        && matches!(row.blocks.as_slice(), [block] if *block == Block::paragraph(chat::SEALED))
}

pub(crate) fn keys_of(
    device: &Device,
    channel: &str,
    wraps: &[WrapRow],
) -> (BTreeMap<u64, [u8; 32]>, Vec<u64>) {
    let mut keys = BTreeMap::new();
    let mut unopenable = Vec::new();
    let mine = wraps
        .iter()
        .filter(|row| row.device == device.public && !row.unopenable);
    for row in mine {
        let at = seal::WrapContext {
            channel_id: channel,
            epoch: row.epoch,
        };
        match seal::unwrap(&device.secret, &row.wrapped, &at) {
            Ok(key) => {
                keys.insert(row.epoch, key);
            }
            Err(_) => unopenable.push(row.epoch),
        }
    }
    (keys, unopenable)
}

fn good(wraps: &[WrapRow], device: &[u8; 32], epoch: u64) -> bool {
    wraps
        .iter()
        .any(|row| row.device == *device && row.epoch == epoch && !row.unopenable)
}

pub(crate) fn wants(
    me: u64,
    live: &[DeviceKey],
    wraps: &[WrapRow],
    keys: &BTreeMap<u64, [u8; 32]>,
    current: u64,
) -> Vec<(u64, [u8; 32])> {
    let covered = |account: u64| {
        live.iter()
            .filter(|device| device.account == account)
            .any(|device| good(wraps, &device.key, current))
    };
    let mut wants = Vec::new();
    let owed = live
        .iter()
        .filter(|device| device.account == me || !covered(device.account));
    for device in owed {
        for epoch in keys.keys().filter(|epoch| **epoch <= current) {
            if !good(wraps, &device.key, *epoch) {
                wants.push((*epoch, device.key));
            }
        }
    }
    wants
}

pub(crate) fn holders(live: &[DeviceKey], wraps: &[WrapRow], current: u64) -> Vec<[u8; 32]> {
    live.iter()
        .map(|device| device.key)
        .filter(|key| {
            wraps
                .iter()
                .any(|row| row.device == *key && row.epoch == current)
        })
        .collect()
}

fn seed(bytes: &[u8]) -> Result<[u8; 32], seal::Refused> {
    bytes.try_into().map_err(|_| seal::Refused::TooLong)
}

pub(crate) fn wrap_each(
    channel: &str,
    keys: &BTreeMap<u64, [u8; 32]>,
    wants: &[(u64, [u8; 32])],
    seeds: &[u8],
) -> Result<Vec<EpochWrap>, seal::Refused> {
    if seeds.len() != 32 * wants.len() {
        return Err(seal::Refused::TooLong);
    }
    wants
        .iter()
        .zip(seeds.chunks_exact(32))
        .map(|((epoch, device), drawn)| {
            let key = keys.get(epoch).ok_or(seal::Refused::Unopenable)?;
            let at = seal::WrapContext {
                channel_id: channel,
                epoch: *epoch,
            };
            Ok(EpochWrap {
                epoch: *epoch,
                device: *device,
                wrapped: seal::wrap(device, key, &at, &seed(drawn)?)?,
            })
        })
        .collect()
}

pub(crate) fn wrap_all(
    channel: &str,
    epoch: u64,
    key: &[u8; 32],
    devices: &[[u8; 32]],
    seeds: &[u8],
) -> Result<Vec<DeviceWrap>, seal::Refused> {
    if seeds.len() != 32 * devices.len() {
        return Err(seal::Refused::TooLong);
    }
    let at = seal::WrapContext {
        channel_id: channel,
        epoch,
    };
    devices
        .iter()
        .zip(seeds.chunks_exact(32))
        .map(|(device, drawn)| {
            Ok(DeviceWrap {
                device: *device,
                wrapped: seal::wrap(device, key, &at, &seed(drawn)?)?,
            })
        })
        .collect()
}

fn body_at<'a>(
    channel: &'a str,
    message_id: &'a str,
    epoch: u64,
    author: u64,
) -> seal::BodyContext<'a> {
    seal::BodyContext {
        channel_id: channel,
        message_id,
        epoch,
        author,
    }
}

pub(crate) fn seal_post(
    key: &[u8; 32],
    nonce: &[u8; 24],
    channel: &str,
    message_id: &str,
    epoch: u64,
    author: u64,
    blocks: &[Block],
) -> Result<Vec<u8>, seal::Refused> {
    let plain = borsh::to_vec(blocks).map_err(|_| seal::Refused::TooLong)?;
    seal::seal_body(
        key,
        nonce,
        &body_at(channel, message_id, epoch, author),
        &plain,
    )
}

pub(crate) enum Opened {
    Blocks(Vec<Block>),
    NoKey,
    Unopenable,
}

pub(crate) fn open_row(keys: &BTreeMap<u64, [u8; 32]>, channel: &str, row: &SealedRow) -> Opened {
    let Principal::Account(author) = &row.author else {
        return Opened::Unopenable;
    };
    let Some(key) = keys.get(&row.epoch) else {
        return Opened::NoKey;
    };
    let at = body_at(channel, &row.message_id, row.epoch, *author);
    let blocks = seal::open_body(key, &row.nonce, &at, &row.ct)
        .ok()
        .and_then(|plain| borsh::from_slice::<Vec<Block>>(&plain).ok());
    match blocks {
        Some(blocks) => Opened::Blocks(blocks),
        None => Opened::Unopenable,
    }
}

fn refused(refusal: seal::Refused) -> Error {
    Error::new("invalid_input", format!("sealing refused: {refusal:?}"))
}

fn said(refusal: Error) -> Option<String> {
    design::failure(&Err(refusal))
}

pub(crate) async fn random(host: &Host, n: usize) -> Result<Vec<u8>, Error> {
    let drawn = host.ask::<HostRandom>(n as u32).await?;
    match drawn.len() == n {
        true => Ok(drawn),
        false => Err(Error::new(
            "host_fault",
            "host.random answered another length",
        )),
    }
}

async fn submit(host: &Host, op: Op) -> Result<(), Error> {
    match host.ask::<Submit<::chat::Chat>>(op).await? {
        Submitted::Applied { .. } => Ok(()),
        Submitted::Refused { refusal, .. } => Err(refusal),
        Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
    }
}

pub(crate) async fn device(host: &Host) -> Result<Device, Error> {
    if let Some(secret) = view::store::secret_get::<[u8; 32]>(host, DEVICE_SECRET).await? {
        return Ok(Device::of(secret));
    }
    let secret = seed(&random(host, 32).await?).map_err(refused)?;
    view::store::secret_set(host, DEVICE_SECRET, Some(&secret)).await?;
    Ok(Device::of(secret))
}

async fn is_live(host: &Host, device: &Device, me: u64) -> Result<bool, Error> {
    let mine = host.query(ask::DeviceKeys { accounts: vec![me] }).await?;
    Ok(mine.iter().any(|row| row.key == device.public))
}

pub(crate) fn network_of_chain(chain_id: &str) -> String {
    chain_id
        .parse::<ducklink::ChainId>()
        .map_or_else(|_| chain_id.to_owned(), |chain| chain.label)
}

async fn publish(host: &Host, device: &Device, me: u64, network: &str) -> Result<(), Error> {
    let signing = Signing {
        purpose: chat::DEVICE_PURPOSE.into(),
        message: chat::device_message(network.as_bytes(), me, &device.public),
    };
    let sig = host.ask::<KeySign>(signing).await?;
    submit(
        host,
        Op::PublishDeviceKey {
            key: device.public,
            sig,
        },
    )
    .await
}

pub(crate) async fn readers(host: &Host, channel: &str) -> Result<Option<Vec<u64>>, Error> {
    if let Some((a, b)) = chat::dm_peers(channel) {
        return Ok(Some(vec![a, b]));
    }
    let asked = ask::Channel {
        channel_id: channel.to_owned(),
    };
    let Some(info) = host.query(asked).await? else {
        return Ok(None);
    };
    if !info.channel.members_only() {
        return Ok(None);
    }
    let seated = crate::queries::members(host.clone(), channel.to_owned()).await?;
    let seats = seated.into_iter().map(|row| row.principal);
    let principals = std::iter::once(info.channel.owner).chain(seats);
    let mut readers = Vec::new();
    for principal in principals {
        let Principal::Account(account) = principal else {
            return Ok(None);
        };
        if !readers.contains(&account) {
            readers.push(account);
        }
    }
    Ok(Some(readers))
}

async fn people(host: &Host, readers: &[u64], known: Option<bool>) -> Result<bool, Error> {
    if let Some(people) = known {
        return Ok(people);
    }
    let names = crate::queries::roster(host.clone()).await?;
    let program = |account: &u64| {
        matches!(
            names.kind(&Principal::Account(*account)),
            Some(chat::Kind::Program { .. })
        )
    };
    Ok(!readers.iter().any(program))
}

fn others_live(live: &[DeviceKey], readers: &[u64], me: u64) -> bool {
    readers
        .iter()
        .filter(|account| **account != me)
        .all(|account| live.iter().any(|key| key.account == *account))
}

async fn read_room(
    host: &Host,
    channel: &str,
    me: u64,
    known_people: Option<bool>,
) -> Result<Read, Error> {
    let device = device(host).await?;
    let read = readers(host, channel).await?;
    let accounts = read.clone().unwrap_or_default();
    let sealing = host
        .query(ask::Sealing {
            channel_ids: vec![channel.to_owned()],
        })
        .await?;
    let live = host
        .query(ask::DeviceKeys {
            accounts: accounts.clone(),
        })
        .await?;
    let Some((_, epoch)) = sealing.into_iter().find(|(id, _)| id == channel) else {
        let peer_live = others_live(&live, &accounts, me);
        let direct = chat::dm_peers(channel).is_some();
        let mine_live = live.iter().any(|key| key.key == device.public);
        let reads = accounts.contains(&me);
        let all_people = match read {
            Some(readers) => people(host, &readers, known_people).await?,
            None => false,
        };
        let others_ready = peer_live || !direct;
        let sealable = all_people && reads && mine_live && others_ready;
        return Ok(Read::Open {
            sealable,
            peer_live,
        });
    };
    let mut devices: Vec<[u8; 32]> = live.iter().map(|key| key.key).collect();
    if !devices.contains(&device.public) {
        devices.push(device.public);
    }
    let wraps = host
        .query(ask::Wraps {
            channel_id: channel.to_owned(),
            devices,
        })
        .await?;
    let (keys, unopenable) = keys_of(&device, channel, &wraps);
    for epoch in unopenable {
        let mark = Op::Unopenable {
            channel_id: channel.to_owned(),
            epoch,
            device: device.public,
        };
        let _ = submit(host, mark).await;
    }
    let owed = wants(me, &live, &wraps, &keys, epoch);
    if !owed.is_empty() {
        let seeds = random(host, 32 * owed.len()).await?;
        let wraps = wrap_each(channel, &keys, &owed, &seeds).map_err(refused)?;
        let wrap = Op::Wrap {
            channel_id: channel.to_owned(),
            wraps,
        };
        let _ = submit(host, wrap).await;
    }
    Ok(Read::Sealed(RoomSeal {
        channel: channel.to_owned(),
        readers: accounts,
        device,
        epoch,
        keys,
        opened: BTreeMap::new().into(),
        asked: BTreeSet::new(),
    }))
}

async fn seal_room(host: &Host, channel: &str, me: u64) -> Result<(), Error> {
    let device = device(host).await?;
    let accounts = readers(host, channel).await?.unwrap_or_default();
    let live = host
        .query(ask::DeviceKeys {
            accounts: accounts.clone(),
        })
        .await?;
    let direct = chat::dm_peers(channel).is_some();
    let peer_cant_seal = direct && !others_live(&live, &accounts, me);
    if peer_cant_seal {
        return Err(Error::new("wrong_state", words::PEER_CANT_SEAL));
    }
    if !live.iter().any(|key| key.key == device.public) {
        return Err(Error::new("wrong_state", words::DEVICE_NOT_LIVE));
    }
    let devices: Vec<[u8; 32]> = live.iter().map(|key| key.key).collect();
    let drawn = random(host, 32 * (devices.len() + 1)).await?;
    let (key, seeds) = drawn.split_at(32);
    let key = seed(key).map_err(refused)?;
    let wraps = wrap_all(channel, 0, &key, &devices, seeds).map_err(refused)?;
    let op = Op::Seal {
        channel_id: channel.to_owned(),
        wraps,
    };
    submit(host, op).await
}

async fn rekey(host: &Host, seal: &Shared) -> Result<(), Error> {
    let (channel, current) = {
        let seal = seal.borrow();
        (seal.channel.clone(), seal.epoch)
    };
    let accounts = readers(host, &channel).await?.unwrap_or_default();
    seal.borrow_mut().readers = accounts.clone();
    let live = host.query(ask::DeviceKeys { accounts }).await?;
    let devices: Vec<[u8; 32]> = live.iter().map(|key| key.key).collect();
    let wraps = host
        .query(ask::Wraps {
            channel_id: channel.clone(),
            devices,
        })
        .await?;
    let holding = holders(&live, &wraps, current);
    let drawn = random(host, 32 * (holding.len() + 1)).await?;
    let (key, seeds) = drawn.split_at(32);
    let key = seed(key).map_err(refused)?;
    let next = current + 1;
    let wraps = wrap_all(&channel, next, &key, &holding, seeds).map_err(refused)?;
    let op = Op::Rekey {
        channel_id: channel.clone(),
        epoch: next,
        wraps,
    };
    let rekeyed = submit(host, op).await;
    if rekeyed.is_ok() {
        let mut seal = seal.borrow_mut();
        seal.epoch = next;
        seal.keys.insert(next, key);
        return Ok(());
    }
    match catch_up(host, seal).await? {
        true => Ok(()),
        false => rekeyed,
    }
}

async fn catch_up(host: &Host, seal: &Shared) -> Result<bool, Error> {
    let (channel, device) = {
        let seal = seal.borrow();
        (seal.channel.clone(), seal.device)
    };
    let sealing = host
        .query(ask::Sealing {
            channel_ids: vec![channel.clone()],
        })
        .await?;
    let Some((_, epoch)) = sealing.into_iter().find(|(id, _)| *id == channel) else {
        return Ok(false);
    };
    let mine = host
        .query(ask::Wraps {
            channel_id: channel.clone(),
            devices: vec![device.public],
        })
        .await?;
    let (keys, _) = keys_of(&device, &channel, &mine);
    let mut seal = seal.borrow_mut();
    seal.epoch = epoch;
    seal.keys.extend(keys);
    Ok(seal.keys.contains_key(&epoch))
}

pub(crate) async fn person(host: &Host, peer: u64, known: Option<bool>) -> Result<bool, Error> {
    if let Some(person) = known {
        return Ok(person);
    }
    let names = crate::queries::roster(host.clone()).await?;
    Ok(!matches!(
        names.kind(&Principal::Account(peer)),
        Some(chat::Kind::Program { .. })
    ))
}

async fn is_sealed(host: &Host, channel: &str) -> Result<bool, Error> {
    let sealing = host
        .query(ask::Sealing {
            channel_ids: vec![channel.to_owned()],
        })
        .await?;
    Ok(sealing.iter().any(|(id, _)| id == channel))
}

pub(crate) async fn sealed_for_post(
    host: &Host,
    channel: &str,
    me: u64,
) -> Result<Shared, Unsealed> {
    let said = |refusal: Error| Unsealed::Said(said(refusal).unwrap_or_default());
    let sealed = match read_room(host, channel, me, Some(true)).await {
        Ok(Read::Sealed(seal)) => return Ok(Rc::new(RefCell::new(seal))),
        Ok(Read::Open {
            peer_live: false, ..
        }) => return Err(Unsealed::Held(words::PEER_CANT_SEAL)),
        Ok(Read::Open {
            sealable: false, ..
        }) => return Err(Unsealed::Held(words::DEVICE_NOT_LIVE)),
        Ok(Read::Open { .. }) => seal_room(host, channel, me).await,
        Err(refusal) => return Err(said(refusal)),
    };
    match read_room(host, channel, me, Some(true)).await {
        Ok(Read::Sealed(seal)) => Ok(Rc::new(RefCell::new(seal))),
        Ok(Read::Open { .. }) => Err(match sealed {
            Err(refusal) if refusal.code == view::methods::refusal::UNKNOWN_REQUEST => {
                Unsealed::Said(words::CANT_SEAL_YET.to_owned())
            }
            Err(refusal) => said(refusal),
            Ok(()) => Unsealed::Said(words::SEAL_PENDING.to_owned()),
        }),
        Err(refusal) => Err(said(refusal)),
    }
}

async fn post_once(
    host: &Host,
    seal: &Shared,
    me: u64,
    post: &(String, String, Vec<Block>, Option<u64>, bool),
) -> Result<Submitted, Error> {
    let (channel, message_id, blocks, thread, in_channel) = post;
    let (epoch, key) = {
        let seal = seal.borrow();
        (seal.epoch, seal.keys.get(&seal.epoch).copied())
    };
    let key = key.ok_or_else(|| Error::new("wrong_state", words::SEAL_WAITING))?;
    let nonce: [u8; 24] = random(host, 24)
        .await?
        .try_into()
        .map_err(|_| Error::new("host_fault", "host.random answered another length"))?;
    let ct = seal_post(&key, &nonce, channel, message_id, epoch, me, blocks).map_err(refused)?;
    let op = match (*in_channel, *thread) {
        (true, Some(root)) => Op::PostSealedAlsoInChannel {
            channel_id: channel.clone(),
            message_id: message_id.clone(),
            thread: root,
            epoch,
            nonce,
            ct,
        },
        _ => Op::PostSealed {
            channel_id: channel.clone(),
            message_id: message_id.clone(),
            thread: *thread,
            epoch,
            nonce,
            ct,
        },
    };
    host.ask::<Submit<::chat::Chat>>(op).await
}

pub(crate) async fn post(host: &Host, seal: Shared, me: u64, op: Op) -> Option<String> {
    let (channel_id, message_id, blocks, thread, in_channel) = match op {
        Op::PostMessage {
            channel_id,
            message_id,
            blocks,
            thread,
        } => (channel_id, message_id, blocks, thread, false),
        Op::PostAlsoInChannel {
            channel_id,
            message_id,
            blocks,
            thread,
        } => (channel_id, message_id, blocks, Some(thread), true),
        op => return design::failure(&host.ask::<Submit<::chat::Chat>>(op).await),
    };
    if blocks
        .iter()
        .any(|block| matches!(block, Block::Attachment(_)))
    {
        return Some(words::SEALED_NO_FILES.to_owned());
    }
    let post = (channel_id, message_id, blocks, thread, in_channel);
    let first = post_once(host, &seal, me, &post).await;
    let said = match &first {
        Ok(Submitted::Refused { refusal, .. }) => refusal.message.clone(),
        _ => return design::failure(&first),
    };
    let caught = match said.as_str() {
        said if said.contains("rekey first") => rekey(host, &seal).await.is_ok(),
        said if said.contains("seal at the current epoch") => {
            catch_up(host, &seal).await.unwrap_or(false)
        }
        _ => false,
    };
    match caught {
        true => design::failure(&post_once(host, &seal, me, &post).await),
        false => design::failure(&first),
    }
}

pub(crate) fn header_line(chat: &Chat) -> Option<String> {
    let room = chat.room.as_ref()?;
    if let Some(seal) = chat.seals.rooms.get(&room.id) {
        return Some(match seal.borrow().waiting() {
            true => words::SEAL_WAITING.to_owned(),
            false => words::SEALED_LOCK.to_owned(),
        });
    }
    let me = chat.my_account()?;
    let peer = crate::names::dm_peer_of(me, &room.id)?;
    let names = chat.names.ready()?;
    let peer = Principal::Account(peer);
    let program = matches!(names.kind(&peer), Some(chat::Kind::Program { .. }));
    Some(match program {
        true => words::not_sealed(&names.member(&peer)),
        false => words::SEAL_PENDING.to_owned(),
    })
}

impl Chat {
    pub(crate) fn sealer(&self, channel: &str) -> Option<(Shared, u64)> {
        let seal = self.seals.rooms.get(channel)?.clone();
        let me = self.my_account()?;
        Some((seal, me))
    }

    pub(crate) fn known_readers(&self, channel: &str) -> Vec<u64> {
        if let Some((a, b)) = chat::dm_peers(channel) {
            return vec![a, b];
        }
        if let Some(seal) = self.seals.rooms.get(channel) {
            return seal.borrow().readers.clone();
        }
        let room = self.room.as_ref().filter(|room| room.id == channel);
        let seated = room
            .and_then(|room| room.members.ready())
            .into_iter()
            .flatten();
        let owner = self.room_info().map(|info| info.channel.owner.clone());
        let mut readers = Vec::new();
        for principal in owner
            .into_iter()
            .chain(seated.map(|row| row.principal.clone()))
        {
            if let Principal::Account(account) = principal {
                readers.push(account);
            }
        }
        readers
    }

    pub(crate) fn sealable_group(&self, channel: &str) -> bool {
        self.seals.sealable.contains(channel)
    }

    pub(crate) fn seal_group(&mut self, cx: &mut Context<Self>) {
        let id = self.room_id();
        if self.seals.sealable.remove(&id) {
            self.seal_conversation(id, cx);
        }
    }

    pub(crate) fn sealed(&self, channel: &str) -> bool {
        self.seals.rooms.contains_key(channel)
    }

    pub(crate) fn opened_row(&self, row: &MsgRow) -> MsgRow {
        let opened = self
            .seals
            .rooms
            .get(&row.channel_id)
            .filter(|_| sealed_row(row))
            .and_then(|seal| seal.borrow().opened.get(&row.seq).cloned());
        match opened {
            Some(blocks) => MsgRow {
                blocks,
                ..row.clone()
            },
            None => row.clone(),
        }
    }

    pub(crate) fn sealed_at(&self, channel: &str, seq: u64) -> bool {
        self.sealed(channel)
            || [Pane::Timeline, Pane::Thread]
                .into_iter()
                .flat_map(|pane| self.shown(pane))
                .any(|row| row.seq == seq && sealed_row(row))
    }

    fn peer_kind(&self, peer: u64) -> Option<bool> {
        let names = self.names.ready()?;
        let kind = names.kind(&Principal::Account(peer))?;
        Some(!matches!(kind, chat::Kind::Program { .. }))
    }

    pub(crate) fn direct_peer(&self, channel: &str) -> Option<(String, u64, u64, Option<bool>)> {
        let me = self.my_account()?;
        let peer = crate::names::dm_peer_of(me, channel)?;
        Some((channel.to_owned(), me, peer, self.peer_kind(peer)))
    }

    fn read_waiting_seals(&mut self, cx: &mut Context<Self>) {
        let rooms: BTreeSet<String> = self
            .drafts
            .values()
            .filter_map(|draft| draft.waits_for_seal.as_ref())
            .map(|target| target.channel().to_owned())
            .collect();
        for id in rooms {
            self.read_seal_as(id, Some(true), cx);
        }
    }

    pub(crate) fn read_device(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        self.seals.publication = Publication::Reading;
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let (device, live) = match device(&host).await {
                Ok(device) => (Some(device), is_live(&host, &device, me).await),
                Err(refusal) => (None, Err(refusal)),
            };
            let _ = this.update(cx, |chat, cx| chat.device_read(me, device, live, cx));
        })
        .detach();
    }

    pub(crate) fn publish_at_press(&mut self, cx: &mut Context<Self>) {
        let device = match self.seals.publication {
            Publication::Missing(device) => device,
            Publication::Unread => return self.read_device(cx),
            _ => return,
        };
        let Some(me) = self.my_account() else {
            return;
        };
        let network = network_of_chain(&self.session.chain_id);
        self.seals.publication = Publication::Asking(device);
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let live = publish(&host, &device, me, &network).await.map(|()| true);
            let _ = this.update(cx, |chat, cx| chat.device_read(me, Some(device), live, cx));
        })
        .detach();
    }

    fn device_read(
        &mut self,
        me: u64,
        device: Option<Device>,
        live: Result<bool, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.my_account() != Some(me) {
            return;
        }
        self.seals.publication = match (device, live) {
            (_, Err(refusal)) if refusal.code == view::methods::refusal::UNKNOWN_REQUEST => {
                Publication::Unsupported
            }
            (Some(_), Ok(true)) => {
                self.seals.tried.clear();
                Publication::Live
            }
            (Some(device), Ok(false)) => Publication::Missing(device),
            (None, Ok(_)) => Publication::Unread,
            (device, Err(refusal)) => {
                if refusal.code != view::methods::refusal::NEEDS_GESTURE {
                    cx.log_refused("device key", &refusal);
                }
                device.map_or(Publication::Unread, Publication::Missing)
            }
        };
        self.read_waiting_seals(cx);
    }

    pub(crate) fn read_seal(&mut self, id: String, cx: &mut Context<Self>) {
        let peer = self
            .my_account()
            .and_then(|me| crate::names::dm_peer_of(me, &id));
        let known_people = peer.map(|peer| self.peer_kind(peer) == Some(true));
        self.read_seal_as(id, known_people, cx);
    }

    fn read_seal_as(&mut self, id: String, known_people: Option<bool>, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let read = read_room(&host, &id, me, known_people).await;
            let _ = this.update(cx, |chat, cx| chat.seal_read(id, read, cx));
        })
        .detach();
    }

    fn seal_read(&mut self, id: String, read: Result<Read, Error>, cx: &mut Context<Self>) {
        match read {
            Ok(Read::Open { sealable, .. }) => {
                self.seals.rooms.remove(&id);
                let direct = chat::dm_peers(&id).is_some();
                if !direct {
                    match sealable {
                        true => self.seals.sealable.insert(id.clone()),
                        false => self.seals.sealable.remove(&id),
                    };
                }
                let seals_by_itself = direct && sealable && self.seals.tried.insert(id.clone());
                if seals_by_itself {
                    self.seal_conversation(id, cx);
                }
            }
            Ok(Read::Sealed(mut seal)) => {
                self.seals.sealable.remove(&id);
                if let Some(held) = self.seals.rooms.get(&id) {
                    seal.opened = held.borrow().opened.clone();
                }
                let shared = Rc::new(RefCell::new(seal));
                self.seals.rooms.insert(id.clone(), shared.clone());
                if let Some(room) = self.room.as_mut().filter(|room| room.id == id) {
                    room.seal = Some(shared);
                    room.read_sealed(cx);
                }
                let waiting: Vec<crate::composer::Target> = self
                    .drafts
                    .values_mut()
                    .filter_map(|draft| {
                        draft
                            .waits_for_seal
                            .take_if(|target| target.channel() == id)
                    })
                    .collect();
                for target in waiting {
                    self.send_held(target, cx);
                }
            }
            Err(refusal) => cx.log_refused("sealing", &refusal),
        }
        cx.notify();
    }

    pub(crate) fn seal_conversation(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let sealed = seal_room(&host, &id, me).await;
            let failed = match sealed {
                Ok(()) => None,
                Err(_) if is_sealed(&host, &id).await.unwrap_or(false) => None,
                Err(refusal) if refusal.code == view::methods::refusal::UNKNOWN_REQUEST => {
                    Some(words::CANT_SEAL_YET.to_owned())
                }
                Err(refusal) => said(refusal),
            };
            let _ = this.update(cx, |chat, cx| {
                if let Some(failed) = failed {
                    chat.notice = failed;
                    cx.notify();
                }
                chat.read_seal(id, cx);
            });
        })
        .detach();
    }
}

impl Room {
    fn sealed_seqs(&self, seal: &RoomSeal) -> Vec<u64> {
        let replies = self
            .thread
            .as_ref()
            .and_then(|thread| thread.replies.ready());
        let rows = self.messages.ready().into_iter().chain(replies).flatten();
        let mut seqs: Vec<u64> = rows
            .filter(|row| sealed_row(row) && !seal.asked.contains(&row.seq))
            .map(|row| row.seq)
            .collect();
        seqs.sort_unstable();
        seqs.dedup();
        seqs
    }

    pub(crate) fn read_sealed(&mut self, cx: &mut Context<Chat>) {
        let Some(seal) = self.seal.clone() else {
            let rows = self.messages.ready().into_iter().flatten();
            let sealed = rows.into_iter().any(sealed_row);
            if sealed && !self.seal_heard {
                self.seal_heard = true;
                let id = self.id.clone();
                let heard = std::future::ready(Ok::<(), Error>(()));
                cx.land(heard, move |chat, _, cx| chat.read_seal(id, cx))
                    .detach();
            }
            return;
        };
        let seqs = self.sealed_seqs(&seal.borrow());
        if seqs.is_empty() {
            return;
        }
        seal.borrow_mut().asked.extend(seqs.iter().copied());
        let id = self.id.clone();
        let read = cx.host().query(ask::Sealed {
            channel_id: id.clone(),
            seqs: seqs.clone(),
        });
        cx.land(read, move |chat, read, cx| {
            let rows = match read {
                Ok(rows) => rows,
                Err(refusal) => {
                    seal.borrow_mut().asked.retain(|seq| !seqs.contains(seq));
                    return cx.log_refused("sealed messages", &refusal);
                }
            };
            let newer = {
                let mut seal = seal.borrow_mut();
                let channel = seal.channel.clone();
                let known = seal.epoch;
                for row in &rows {
                    match open_row(&seal.keys, &channel, row) {
                        Opened::Blocks(blocks) => {
                            seal.opened.insert(row.seq, blocks);
                        }
                        Opened::Unopenable => {
                            seal.opened
                                .insert(row.seq, vec![Block::paragraph(words::SEALED_UNOPENED)]);
                        }
                        Opened::NoKey => {
                            seal.asked.remove(&row.seq);
                        }
                    }
                }
                rows.iter().any(|row| row.epoch > known)
            };
            if newer {
                chat.read_seal(id, cx);
            }
            cx.notify();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests;
