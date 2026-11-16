//! Sealed rooms on this device, DMs and members-only groups, on MLS: this device's member (`mls`),
//! its chat entry in identity and KeyPackages in chat, each room's group read on in seq order, and
//! posts sealed or opened under it; a room sealed before MLS still opens its old posts by its wraps.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat::{Block, Group, MlsRow, MsgRow, Op, Principal, SealedRow, WrapRow, ask};
use futures::StreamExt;
use futures::lock::Mutex;
use view::methods::ChainStatus;
use view::prelude::*;

use crate::mls::{self, Heard, Member};
use crate::state::Room;
use crate::words;
use crate::{Chat, Pane};

const DEVICE_SECRET: &str = "seal/device";
const STATE_KEY: &str = "mls/key";
const STATE: &str = "mls/state";
const PAGE: u32 = 200;
const KEY_PACKAGES: usize = 8;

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

pub(crate) struct Held {
    chain: Vec<u8>,
    account: u64,
    agreement: Device,
    key: [u8; 32],
    member: RefCell<Member>,
    rooms: RefCell<BTreeMap<String, Rc<Mutex<()>>>>,
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Held({})", self.account)
    }
}

impl Held {
    fn room(&self, channel: &str) -> Rc<Mutex<()>> {
        let mut rooms = self.rooms.borrow_mut();
        rooms.entry(channel.to_owned()).or_default().clone()
    }
}

pub(crate) type Slot = Rc<Mutex<Option<Rc<Held>>>>;

#[derive(Debug)]
pub(crate) struct RoomSeal {
    pub(crate) slot: Slot,
    pub(crate) channel: String,
    pub(crate) me: u64,
    pub(crate) mls: bool,
    pub(crate) joined: bool,
    pub(crate) owed: bool,
    pub(crate) keys: BTreeMap<u64, [u8; 32]>,
    pub(crate) opened: crate::stamped::Stamped<BTreeMap<u64, Vec<Block>>>,
    pub(crate) asked: BTreeSet<u64>,
}

impl RoomSeal {
    pub(crate) fn waiting(&self) -> bool {
        self.mls && !self.joined
    }
}

pub(crate) type Shared = Rc<RefCell<RoomSeal>>;

#[derive(Default)]
pub(crate) struct Seals {
    pub(crate) rooms: BTreeMap<String, Shared>,
    pub(crate) tried: BTreeSet<String>,
    pub(crate) sealable: BTreeSet<String>,
    pub(crate) publication: Publication,
    pub(crate) slot: Slot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Publication {
    #[default]
    Unread,
    Reading,
    Missing,
    Asking,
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

fn trimmed(key: Vec<u8>, tail: usize) -> Vec<u8> {
    key[..key.len() - tail].to_vec()
}

pub(crate) fn seal_moved(change: &Change, channel: &str) -> bool {
    let id = channel.to_owned();
    let epoch = chat::tables::ROOM_EPOCHS.key(&id);
    let group = chat::tables::GROUPS.key(&id);
    let wraps = trimmed(chat::tables::WRAPS.key(&(id.clone(), [0u8; 32], 0u64)), 40);
    let commits = trimmed(chat::tables::COMMITS.key(&(id, 0u64)), 8);
    devices_moved(change)
        || change.keys.iter().any(|key| {
            *key == epoch || *key == group || key.starts_with(&wraps) || key.starts_with(&commits)
        })
}

pub(crate) fn devices_moved(change: &Change) -> bool {
    let packages = trimmed(chat::tables::KEY_PACKAGES.key(&[0u8; 32]), 32);
    change.keys.iter().any(|key| key.starts_with(&packages))
}

pub(crate) fn sealed_row(row: &MsgRow) -> bool {
    !row.deleted
        && matches!(row.blocks.as_slice(), [block] if *block == Block::paragraph(chat::SEALED))
}

pub(crate) fn keys_of(device: &Device, channel: &str, wraps: &[WrapRow]) -> BTreeMap<u64, [u8; 32]> {
    let mine = wraps
        .iter()
        .filter(|row| row.device == device.public && !row.unopenable);
    let mut keys = BTreeMap::new();
    for row in mine {
        let at = seal::WrapContext {
            channel_id: channel,
            epoch: row.epoch,
        };
        if let Ok(key) = seal::unwrap(&device.secret, &row.wrapped, &at) {
            keys.insert(row.epoch, key);
        }
    }
    keys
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
    let at = seal::BodyContext {
        channel_id: channel,
        message_id: &row.message_id,
        epoch: row.epoch,
        author: *author,
    };
    let blocks = seal::open_body(key, &row.nonce, &at, &row.ct)
        .ok()
        .and_then(|plain| borsh::from_slice::<Vec<Block>>(&plain).ok());
    match blocks {
        Some(blocks) => Opened::Blocks(blocks),
        None => Opened::Unopenable,
    }
}

fn said(refusal: Error) -> Option<String> {
    design::failure(&Err(refusal))
}

fn fault(what: impl std::fmt::Display) -> Error {
    Error::new("wrong_state", format!("sealing: {what}"))
}

fn refused(refusal: mls::Refused) -> Error {
    fault(refusal.0)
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

async fn random32(host: &Host) -> Result<[u8; 32], Error> {
    let drawn = random(host, 32).await?;
    drawn.try_into().map_err(|_| fault("host.random answered another length"))
}

async fn submit(host: &Host, op: Op) -> Result<Vec<u8>, Error> {
    match host.ask::<Submit<::chat::Chat>>(op).await? {
        Submitted::Applied { output, .. } => Ok(output),
        Submitted::Refused { refusal, .. } => Err(refusal),
        Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
    }
}

pub(crate) async fn agreement(host: &Host, slot: &Slot) -> Result<Device, Error> {
    let made = slot.lock().await;
    match made.as_ref() {
        Some(held) => Ok(held.agreement),
        None => device(host).await,
    }
}

async fn device(host: &Host) -> Result<Device, Error> {
    if let Some(secret) = view::store::secret_get::<[u8; 32]>(host, DEVICE_SECRET).await? {
        return Ok(Device::of(secret));
    }
    let secret = random32(host).await?;
    view::store::secret_set(host, DEVICE_SECRET, Some(&secret)).await?;
    Ok(Device::of(secret))
}

pub(crate) fn network_of_chain(chain_id: &str) -> String {
    chain_id
        .parse::<ducklink::ChainId>()
        .map_or_else(|_| chain_id.to_owned(), |chain| chain.label)
}

async fn state_key(host: &Host) -> Result<[u8; 32], Error> {
    if let Some(key) = view::store::secret_get::<[u8; 32]>(host, STATE_KEY).await? {
        return Ok(key);
    }
    let key = random32(host).await?;
    view::store::secret_set(host, STATE_KEY, Some(&key)).await?;
    Ok(key)
}

async fn ready(host: &Host, slot: &Slot, me: u64) -> Result<Rc<Held>, Error> {
    let status = host.ask::<ChainStatus>(()).await?;
    mls::set_time(status.time);
    if !mls::random::seeded() {
        mls::random::seed(random32(host).await?);
    }
    let chain = network_of_chain(&status.chain_id).into_bytes();
    let mut made = slot.lock().await;
    let here = (made.clone()).filter(|held| held.chain == chain && held.account == me);
    if let Some(held) = here {
        return Ok(held);
    }
    let agreement = device(host).await?;
    let key = state_key(host).await?;
    let kept = view::store::get::<Vec<u8>>(host, STATE).await?;
    let opened = kept.as_deref().and_then(|kept| mls::kept::open(&key, STATE, kept));
    if kept.is_some() && opened.is_none() {
        host.log("sealing: the kept MLS state does not open under this device's key, so this device starts a new member");
    }
    let member = match &opened {
        Some(bytes) => Member::load(&chain, me, bytes).map_err(refused)?,
        None => Member::new(&chain, me).map_err(refused)?,
    };
    let held = Rc::new(Held {
        chain,
        account: me,
        agreement,
        key,
        member: RefCell::new(member),
        rooms: RefCell::default(),
    });
    if opened.is_none() {
        keep(host, &held)?;
    }
    *made = Some(held.clone());
    Ok(held)
}

fn sealed_under(held: &Held, label: &str, plain: &[u8]) -> Result<Vec<u8>, Error> {
    let nonce = mls::random::bytes::<24>().ok_or_else(|| fault("no randomness seeded"))?;
    mls::kept::seal(&held.key, nonce, label, plain).ok_or_else(|| fault("could not seal"))
}

fn keep(host: &Host, held: &Held) -> Result<(), Error> {
    let bytes = held.member.borrow().kept();
    view::store::set(host, STATE, Some(&sealed_under(held, STATE, &bytes)?));
    Ok(())
}

fn post_key(channel: &str, seq: u64) -> String {
    format!("mls/post/{channel}/{seq}")
}

fn sent_key(channel: &str, message_id: &str) -> String {
    format!("mls/sent/{channel}/{message_id}")
}

fn keep_blocks(host: &Host, held: &Held, label: &str, blocks: &[Block]) -> Result<(), Error> {
    let plain = borsh::to_vec(blocks).map_err(fault)?;
    view::store::set(host, label, Some(&sealed_under(held, label, &plain)?));
    Ok(())
}

async fn kept_blocks(host: &Host, held: &Held, label: &str) -> Result<Option<Vec<Block>>, Error> {
    let Some(kept) = view::store::get::<Vec<u8>>(host, label).await? else {
        return Ok(None);
    };
    let plain = mls::kept::open(&held.key, label, &kept);
    Ok(plain.and_then(|plain| borsh::from_slice(&plain).ok()))
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    (digits.chunks(2))
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    device: Vec<u8>,
    mls_signature_key: [u8; 32],
    agreement_key: [u8; 32],
}

async fn targets_of(host: &Host, accounts: &[u64]) -> Result<BTreeMap<u64, Vec<Target>>, Error> {
    let mut targets = BTreeMap::new();
    for &account in accounts {
        let mut held = Vec::new();
        let mut page = chat::PageRequest::first(u64::from(PAGE));
        loop {
            let asked = identity::ask::Devices {
                account,
                page: page.clone(),
            };
            let answered = host.query(asked).await?;
            for device in answered.items {
                let person = matches!(device.kind, identity::DeviceKind::Person);
                let entry = device.entries.iter().find(|entry| entry.program == chat::PROGRAM);
                if let Some(entry) = entry.filter(|_| person) {
                    held.push(Target {
                        device: device.key.clone(),
                        mls_signature_key: entry.mls_signature_key,
                        agreement_key: entry.agreement_key,
                    });
                }
            }
            match answered.next {
                Some(next) => page = chat::PageRequest::resume(Some(next), u64::from(PAGE)),
                None => break,
            }
        }
        targets.insert(account, held);
    }
    Ok(targets)
}

pub(crate) async fn agreement_keys(host: &Host, accounts: &[u64]) -> Result<Vec<(u64, [u8; 32])>, Error> {
    let targets = targets_of(host, accounts).await?;
    let keys = (targets.into_iter())
        .flat_map(|(account, held)| held.into_iter().map(move |target| (account, target.agreement_key)));
    Ok(keys.collect())
}

struct Plan {
    adds: Vec<Vec<u8>>,
    removes: Vec<u32>,
}

fn changes(group: &Group, targets: &BTreeMap<u64, Vec<Target>>) -> (Vec<u32>, Vec<Vec<u8>>) {
    let wanted: Vec<&Target> = targets.values().flatten().collect();
    let removes = (group.leaves.iter().enumerate())
        .filter_map(|(index, leaf)| {
            let leaf = leaf.as_ref()?;
            let kept = !leaf.rejoining
                && wanted.iter().any(|target| {
                target.device == leaf.device && target.mls_signature_key == leaf.mls_signature_key
            });
            (!kept).then_some(index as u32)
        })
        .collect();
    let leafless: Vec<Vec<u8>> = (wanted.iter())
        .filter(|target| {
            !(group.leaves.iter().flatten()).any(|leaf| {
                let same = leaf.device == target.device;
                same && leaf.mls_signature_key == target.mls_signature_key && !leaf.rejoining
            })
        })
        .map(|target| target.device.clone())
        .collect();
    (removes, leafless)
}

async fn plan(
    host: &Host,
    group: &Group,
    targets: &BTreeMap<u64, Vec<Target>>,
) -> Result<Plan, Error> {
    let (removes, leafless) = changes(group, targets);
    let adds = match leafless.is_empty() {
        true => Vec::new(),
        false => {
            let offered = host.query(ask::KeyPackages { devices: leafless }).await?;
            offered.into_iter().filter_map(|(_, package)| package).collect()
        }
    };
    Ok(Plan { adds, removes })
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

fn mine_live(held: &Held, targets: &BTreeMap<u64, Vec<Target>>) -> bool {
    let key = held.member.borrow().signature_key();
    (targets.get(&held.account).into_iter().flatten()).any(|target| target.mls_signature_key == key)
}

async fn read_room(
    host: &Host,
    slot: &Slot,
    channel: &str,
    me: u64,
    known_people: Option<bool>,
) -> Result<Read, Error> {
    let held = ready(host, slot, me).await?;
    let read = readers(host, channel).await?;
    let accounts = read.clone().unwrap_or_default();
    let targets = targets_of(host, &accounts).await?;
    let group = host
        .query(ask::Group {
            channel_id: channel.to_owned(),
        })
        .await?;
    let sealing = host
        .query(ask::Sealing {
            channel_ids: vec![channel.to_owned()],
        })
        .await?;
    let before_mls = sealing.into_iter().find(|(id, _)| id == channel);
    if group.is_none() && before_mls.is_none() {
        let peer_live = (accounts.iter())
            .filter(|account| **account != me)
            .all(|account| targets.get(account).is_some_and(|held| !held.is_empty()));
        let direct = chat::dm_peers(channel).is_some();
        let all_people = match read {
            Some(readers) => people(host, &readers, known_people).await?,
            None => false,
        };
        let sealable = all_people
            && accounts.contains(&me)
            && mine_live(&held, &targets)
            && (peer_live || !direct);
        return Ok(Read::Open {
            sealable,
            peer_live,
        });
    }
    let keys = match before_mls {
        Some(_) => {
            let wraps = host
                .query(ask::Wraps {
                    channel_id: channel.to_owned(),
                    devices: vec![held.agreement.public],
                })
                .await?;
            keys_of(&held.agreement, channel, &wraps)
        }
        None => BTreeMap::new(),
    };
    let (joined, owed) = match &group {
        Some(group) => {
            let joined = read_on(host, &held, channel, group).await?;
            let plan = plan(host, group, &targets).await?;
            let owed = group.behind || !plan.adds.is_empty() || !plan.removes.is_empty();
            (joined, owed)
        }
        None => (false, false),
    };
    Ok(Read::Sealed(RoomSeal {
        slot: slot.clone(),
        channel: channel.to_owned(),
        me,
        mls: group.is_some(),
        joined,
        owed,
        keys,
        opened: BTreeMap::new().into(),
        asked: BTreeSet::new(),
    }))
}

fn my_leaf(held: &Held, group: &Group) -> Option<(u32, u64)> {
    let key = held.member.borrow().signature_key();
    (group.leaves.iter().enumerate()).find_map(|(index, leaf)| {
        let leaf = leaf.as_ref().filter(|leaf| leaf.mls_signature_key == key)?;
        Some((index as u32, leaf.added))
    })
}

async fn read_on(host: &Host, held: &Held, channel: &str, group: &Group) -> Result<bool, Error> {
    let room = held.room(channel);
    let _turn = room.lock().await;
    let Some((leaf, added)) = my_leaf(held, group) else {
        held.member.borrow_mut().forget(channel);
        keep(host, held)?;
        return Ok(false);
    };
    let rejoining = (group.leaves.get(leaf as usize).cloned().flatten()).is_some_and(|leaf| leaf.rejoining);
    if rejoining {
        held.member.borrow_mut().forget(channel);
        keep(host, held)?;
        return Ok(false);
    }
    let local = held.member.borrow().epoch(channel);
    let stale = held.member.borrow().leaf(channel) != Some(leaf);
    if local.is_none_or(|epoch| epoch < added) || stale {
        let asked = ask::Welcome {
            channel_id: channel.to_owned(),
            epoch: added,
        };
        let Some(welcome) = host.query(asked).await? else {
            return Ok(false);
        };
        if held.member.borrow_mut().join(channel, &welcome).is_err() {
            keep(host, held)?;
            let rejoin = Op::Rejoin {
                channel_id: channel.to_owned(),
            };
            submit(host, rejoin).await?;
            return Ok(false);
        }
        keep(host, held)?;
    }
    loop {
        let after = held.member.borrow().cursor(channel);
        let asked = ask::MlsSealed {
            channel_id: channel.to_owned(),
            after,
            limit: PAGE,
        };
        let rows = host.query(asked).await?;
        let more = rows.len() >= PAGE as usize;
        for row in &rows {
            let Some(mine) = held.member.borrow().epoch(channel) else {
                keep(host, held)?;
                return Ok(false);
            };
            if row.epoch > mine && !apply(host, held, channel, mine, row.epoch).await? {
                keep(host, held)?;
                return Ok(false);
            }
            if held.member.borrow().epoch(channel) == Some(row.epoch) {
                hear_post(host, held, channel, row).await?;
            }
            held.member.borrow_mut().read_to(channel, row.seq);
        }
        keep(host, held)?;
        if !more {
            break;
        }
    }
    let mine = held.member.borrow().epoch(channel);
    let reached = match mine {
        Some(mine) if mine < group.epoch => apply(host, held, channel, mine, group.epoch).await?,
        Some(_) => true,
        None => false,
    };
    keep(host, held)?;
    Ok(reached && held.member.borrow().epoch(channel) == Some(group.epoch))
}

async fn apply(host: &Host, held: &Held, channel: &str, from: u64, to: u64) -> Result<bool, Error> {
    let mut at = from;
    while at < to {
        let asked = ask::Commits {
            channel_id: channel.to_owned(),
            from: at,
            limit: PAGE.min((to - at) as u32),
        };
        let commits = host.query(asked).await?;
        if commits.is_empty() {
            return Err(fault(format!("chat holds no commit at epoch {at}")));
        }
        for (epoch, commit) in commits {
            if epoch != at {
                return Err(fault(format!("chat's commit at {epoch} is not the one at {at}")));
            }
            let mut member = held.member.borrow_mut();
            let heard = match member.pending(channel) {
                Some(own) => {
                    let landed = own == commit.as_slice();
                    member.settle(channel, landed).map_err(refused)?;
                    match landed {
                        true => Heard::Moved,
                        false => member.hear(channel, &commit).map_err(refused)?,
                    }
                }
                None => member.hear(channel, &commit).map_err(refused)?,
            };
            if matches!(heard, Heard::Removed) {
                return Ok(false);
            }
            at += 1;
        }
    }
    Ok(true)
}

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize)]
pub(crate) struct Said {
    pub(crate) message_id: String,
    pub(crate) blocks: Vec<Block>,
}

async fn hear_post(host: &Host, held: &Held, channel: &str, row: &MlsRow) -> Result<(), Error> {
    let label = post_key(channel, row.seq);
    let author = match &row.author {
        Principal::Account(account) => Some(*account),
        _ => None,
    };
    if author == Some(held.account)
        && let Some(blocks) = kept_blocks(host, held, &sent_key(channel, &row.message_id)).await?
    {
        view::store::remove(host, &sent_key(channel, &row.message_id));
        return keep_blocks(host, held, &label, &blocks);
    }
    let heard = held.member.borrow_mut().hear(channel, &row.message);
    let blocks = match heard {
        Ok(Heard::Said(plain, sender)) => borsh::from_slice::<Said>(&plain)
            .ok()
            .filter(|said| said.message_id == row.message_id)
            .filter(|_| author.is_some_and(|author| sender == chat::credential(&held.chain, author)))
            .map(|said| said.blocks),
        _ => None,
    };
    let blocks = blocks.unwrap_or_else(|| vec![Block::paragraph(words::SEALED_UNOPENED)]);
    keep_blocks(host, held, &label, &blocks)
}

async fn sweep(host: &Host) -> Result<(), Error> {
    let (swept, head) = host.query(ask::Swept).await?;
    if swept >= head {
        return Ok(());
    }
    loop {
        let more = submit(host, Op::Sweep { limit: PAGE }).await?;
        if !borsh::from_slice::<bool>(&more).unwrap_or(false) {
            return Ok(());
        }
    }
}

async fn commit(host: &Host, held: &Held, channel: &str, me: u64) -> Result<(), Error> {
    let accounts = readers(host, channel).await?.unwrap_or_default();
    let targets = targets_of(host, &accounts).await?;
    let asked = ask::Group {
        channel_id: channel.to_owned(),
    };
    let group = host.query(asked).await?.ok_or_else(|| fault("the room has no group"))?;
    if !read_on(host, held, channel, &group).await? {
        return Err(Error::new("wrong_state", words::SEAL_WAITING));
    }
    let plan = plan(host, &group, &targets).await?;
    if !group.behind && plan.adds.is_empty() && plan.removes.is_empty() {
        return Ok(());
    }
    if !mine_live(held, &targets) || !accounts.contains(&me) {
        return Err(Error::new("wrong_state", words::DEVICE_NOT_LIVE));
    }
    let (commit, welcome) = {
        let room = held.room(channel);
        let _turn = room.lock().await;
        let made = held.member.borrow_mut().propose(channel, &plan.adds, &plan.removes);
        let made = made.map_err(refused)?;
        keep(host, held)?;
        made
    };
    let epoch = group.epoch;
    let op = Op::Commit {
        channel_id: channel.to_owned(),
        commit,
        welcome,
    };
    match landed(host, op, channel, |next| next.epoch > epoch).await {
        Ok(next) => read_on(host, held, channel, &next).await.map(|_| ()),
        Err(refusal) => {
            if let Some(group) = host.query(asked_group(channel)).await? {
                read_on(host, held, channel, &group).await?;
            }
            Err(refusal)
        }
    }
}

fn asked_group(channel: &str) -> ask::Group {
    ask::Group {
        channel_id: channel.to_owned(),
    }
}

async fn landed(
    host: &Host,
    op: Op,
    channel: &str,
    done: impl Fn(&Group) -> bool,
) -> Result<Group, Error> {
    let mut moved = host.subscribe::<Changes<::chat::Chat>>(());
    let until = match host.ask::<Submit<::chat::Chat>>(op).await? {
        Submitted::Applied { until, .. } | Submitted::InDoubt { until, .. } => until,
        Submitted::Refused { refusal, .. } => return Err(refusal),
    };
    let mut past = false;
    loop {
        let group = host.query(asked_group(channel)).await?;
        if let Some(group) = group.filter(&done) {
            return Ok(group);
        }
        if past {
            return Err(Error::new("wrong_state", words::SEAL_NOT_LANDED));
        }
        past = match moved.next().await {
            Some(Ok(change)) => change.is_some_and(|change| change.height > until),
            Some(Err(refusal)) => return Err(refusal),
            None => true,
        };
    }
}

async fn seal_room(host: &Host, slot: &Slot, channel: &str, me: u64) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    let seal = Op::SealGroup {
        channel_id: channel.to_owned(),
    };
    if let Err(refusal) = landed(host, seal, channel, |_| true).await {
        return match host.query(asked_group(channel)).await? {
            Some(_) => Ok(()),
            None => Err(refusal),
        };
    }
    {
        let room = held.room(channel);
        let _turn = room.lock().await;
        held.member.borrow_mut().found(channel).map_err(refused)?;
        keep(host, &held)?;
    }
    commit(host, &held, channel, me).await
}

async fn publish(host: &Host, slot: &Slot, me: u64, signer: &[u8]) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    let mls_signature_key = held.member.borrow().signature_key();
    let agreement_key = held.agreement.public;
    let message = identity::device_entry_message(
        &held.chain,
        me,
        signer,
        &agreement_key,
        &mls_signature_key,
    );
    let signing = Signing {
        purpose: identity::DEVICE_ENTRY_PURPOSE.into(),
        message,
    };
    let signature = host.ask::<KeySign>(signing).await?;
    let op = identity::Op::PublishDeviceEntry {
        kind: identity::DeviceKind::Person,
        program: chat::PROGRAM.into(),
        agreement_key,
        mls_signature_key,
        signature,
    };
    match host.ask::<Submit<identity::Identity>>(op).await? {
        Submitted::Applied { .. } => publish_key_packages(host, &held).await,
        Submitted::Refused { refusal, .. } => Err(refusal),
        Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
    }
}

async fn publish_key_packages(host: &Host, held: &Held) -> Result<(), Error> {
    let made = {
        let member = held.member.borrow();
        let one_time: Result<Vec<Vec<u8>>, mls::Refused> =
            (0..KEY_PACKAGES).map(|_| member.key_package(false)).collect();
        (one_time.map_err(refused)?, member.key_package(true).map_err(refused)?)
    };
    keep(host, held)?;
    let (key_packages, last_resort) = made;
    submit(
        host,
        Op::PublishKeyPackages {
            key_packages,
            last_resort: Some(last_resort),
        },
    )
    .await
    .map(|_| ())
}

async fn is_live(host: &Host, slot: &Slot, me: u64, signer: &[u8]) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    let asked = identity::ask::Device {
        key: signer.to_vec(),
    };
    let Some(record) = host.query(asked).await? else {
        return Ok(false);
    };
    let key = held.member.borrow().signature_key();
    let entry = record.entries.iter().find(|entry| entry.program == chat::PROGRAM);
    let live = entry.is_some_and(|entry| {
        entry.mls_signature_key == key && entry.agreement_key == held.agreement.public
    });
    if live {
        let offered = host.query(ask::KeyPackages {
            devices: vec![signer.to_vec()],
        });
        let usable = offered.await?.into_iter().find_map(|(_, package)| package);
        let one_time = usable
            .as_deref()
            .and_then(|bytes| held.member.borrow().last_resort(bytes))
            == Some(false);
        if !one_time {
            publish_key_packages(host, &held).await?;
        }
    }
    Ok(live)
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
    if host.query(asked_group(channel)).await?.is_some() {
        return Ok(true);
    }
    let sealing = host
        .query(ask::Sealing {
            channel_ids: vec![channel.to_owned()],
        })
        .await?;
    Ok(sealing.iter().any(|(id, _)| id == channel))
}

pub(crate) async fn sealed_for_post(
    host: &Host,
    slot: &Slot,
    channel: &str,
    me: u64,
) -> Result<Shared, Unsealed> {
    let said = |refusal: Error| Unsealed::Said(said(refusal).unwrap_or_default());
    let sealed = match read_room(host, slot, channel, me, Some(true)).await {
        Ok(Read::Sealed(seal)) => return Ok(Rc::new(RefCell::new(seal))),
        Ok(Read::Open {
            peer_live: false, ..
        }) => return Err(Unsealed::Held(words::PEER_CANT_SEAL)),
        Ok(Read::Open {
            sealable: false, ..
        }) => return Err(Unsealed::Held(words::DEVICE_NOT_LIVE)),
        Ok(Read::Open { .. }) => seal_room(host, slot, channel, me).await,
        Err(refusal) => return Err(said(refusal)),
    };
    match read_room(host, slot, channel, me, Some(true)).await {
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

async fn post_mls(
    host: &Host,
    seal: &Shared,
    me: u64,
    post: (String, String, Vec<Block>, Option<u64>, bool),
) -> Result<Submitted, Error> {
    let (channel, message_id, blocks, thread, in_channel) = post;
    let slot = seal.borrow().slot.clone();
    let held = ready(host, &slot, me).await?;
    let sealed_before_mls = !seal.borrow().mls;
    if sealed_before_mls {
        seal_room(host, &slot, &channel, me).await?;
    }
    sweep(host).await?;
    let group = host.query(asked_group(&channel)).await?;
    let behind = group.as_ref().is_none_or(|group| group.behind);
    let owed = seal.borrow().owed;
    match group {
        Some(group) if !(behind || owed || sealed_before_mls) => {
            if !read_on(host, &held, &channel, &group).await? {
                return Err(Error::new("wrong_state", words::SEAL_WAITING));
            }
        }
        _ => commit(host, &held, &channel, me).await?,
    }
    let said = Said {
        message_id: message_id.clone(),
        blocks,
    };
    let message = {
        let room = held.room(&channel);
        let _turn = room.lock().await;
        let plain = borsh::to_vec(&said).map_err(fault)?;
        let message = held.member.borrow_mut().say(&channel, &plain).map_err(refused)?;
        keep(host, &held)?;
        keep_blocks(host, &held, &sent_key(&channel, &message_id), &said.blocks)?;
        message
    };
    let op = match (in_channel, thread) {
        (true, Some(root)) => Op::PostMlsAlsoInChannel {
            channel_id: channel,
            message_id,
            thread: root,
            message,
        },
        _ => Op::PostMls {
            channel_id: channel,
            message_id,
            thread,
            message,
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
    design::failure(&post_mls(host, &seal, me, post).await)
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

    fn signer(&self) -> Option<Vec<u8>> {
        unhex(&self.session.signer).filter(|key| !key.is_empty())
    }

    pub(crate) fn read_device(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(signer)) = (self.my_account(), self.signer()) else {
            return;
        };
        self.seals.publication = Publication::Reading;
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let live = is_live(&host, &slot, me, &signer).await;
            let _ = this.update(cx, |chat, cx| chat.device_read(me, live, cx));
        })
        .detach();
    }

    pub(crate) fn publish_at_press(&mut self, cx: &mut Context<Self>) {
        match self.seals.publication {
            Publication::Missing => {}
            Publication::Unread => return self.read_device(cx),
            _ => return,
        }
        let (Some(me), Some(signer)) = (self.my_account(), self.signer()) else {
            return;
        };
        self.seals.publication = Publication::Asking;
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let live = publish(&host, &slot, me, &signer).await.map(|()| true);
            let _ = this.update(cx, |chat, cx| chat.device_read(me, live, cx));
        })
        .detach();
    }

    fn device_read(&mut self, me: u64, live: Result<bool, Error>, cx: &mut Context<Self>) {
        if self.my_account() != Some(me) {
            return;
        }
        self.seals.publication = match live {
            Err(refusal) if refusal.code == view::methods::refusal::UNKNOWN_REQUEST => {
                Publication::Unsupported
            }
            Ok(true) => {
                self.seals.tried.clear();
                Publication::Live
            }
            Ok(false) => Publication::Missing,
            Err(refusal) => {
                if refusal.code != view::methods::refusal::NEEDS_GESTURE {
                    cx.log_refused("device key", &refusal);
                }
                Publication::Missing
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
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let read = read_room(&host, &slot, &id, me, known_people).await;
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
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let sealed = seal_room(&host, &slot, &id, me).await;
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

enum Shown {
    Blocks(u64, Vec<Block>),
    Later(u64),
    Unopenable(u64),
}

async fn shown(host: &Host, seal: &Shared, seqs: &[u64]) -> Result<(Vec<Shown>, bool), Error> {
    let (slot, channel, me, keys, joined) = {
        let seal = seal.borrow();
        let held = (seal.slot.clone(), seal.channel.clone(), seal.me);
        (held.0, held.1, held.2, seal.keys.clone(), seal.joined)
    };
    let held = ready(host, &slot, me).await?;
    let mut shown = Vec::new();
    let mut unkept = Vec::new();
    for &seq in seqs {
        match kept_blocks(host, &held, &post_key(&channel, seq)).await? {
            Some(blocks) => shown.push(Shown::Blocks(seq, blocks)),
            None => unkept.push(seq),
        }
    }
    if unkept.is_empty() {
        return Ok((shown, false));
    }
    let old = host
        .query(ask::Sealed {
            channel_id: channel.clone(),
            seqs: unkept.clone(),
        })
        .await?;
    let cursor = held.member.borrow().cursor(&channel);
    let mut behind = false;
    for seq in unkept {
        match old.iter().find(|row| row.seq == seq) {
            Some(row) => shown.push(match open_row(&keys, &channel, row) {
                Opened::Blocks(blocks) => Shown::Blocks(seq, blocks),
                Opened::NoKey => Shown::Later(seq),
                Opened::Unopenable => Shown::Unopenable(seq),
            }),
            None if seq > cursor && joined => {
                behind = true;
                shown.push(Shown::Later(seq));
            }
            None if seq > cursor => shown.push(Shown::Later(seq)),
            None => shown.push(Shown::Unopenable(seq)),
        }
    }
    Ok((shown, behind))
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
        let host = cx.host();
        let held = seal.clone();
        let read = async move { shown(&host, &held, &seqs).await };
        cx.land(read, move |chat, read, cx| {
            let (rows, behind) = match read {
                Ok(read) => read,
                Err(refusal) => {
                    seal.borrow_mut().asked.clear();
                    return cx.log_refused("sealed messages", &refusal);
                }
            };
            {
                let mut seal = seal.borrow_mut();
                for row in rows {
                    match row {
                        Shown::Blocks(seq, blocks) => {
                            seal.opened.insert(seq, blocks);
                        }
                        Shown::Unopenable(seq) => {
                            seal.opened
                                .insert(seq, vec![Block::paragraph(words::SEALED_UNOPENED)]);
                        }
                        Shown::Later(seq) => {
                            seal.asked.remove(&seq);
                        }
                    }
                }
            }
            if behind {
                chat.read_seal(id, cx);
            }
            cx.notify();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests;
