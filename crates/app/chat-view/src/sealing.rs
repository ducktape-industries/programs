//! Sealed rooms on this device, DMs and members-only groups, on MLS: this device's member (`mls`),
//! its chat entry in identity and KeyPackages in chat, each room's group read on in seq order, and
//! posts sealed or opened under it; a room sealed before MLS still opens its old posts by its wraps.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat::Principal;
use conversations::{Block, MsgRow};
use conversations::{Group, Op};
use conversations::{MlsRow, SealedRow, WrapRow};
use mls_member::{Heard, Refused};
use mls_view::{Agreement, is_live, mine_live, plan, publish, ready, targets_of};
use view::prelude::*;

use crate::Chat;
use crate::state::Room;
use crate::words;

const PAGE: u32 = 200;

pub(crate) struct Rooms;

#[derive(Default)]
pub(crate) struct Commits(RefCell<BTreeMap<String, Rc<futures::lock::Mutex<()>>>>);

impl Commits {
    fn turn(&self, channel: &str) -> Rc<futures::lock::Mutex<()>> {
        let mut turns = self.0.borrow_mut();
        turns.entry(channel.to_owned()).or_default().clone()
    }
}

const PEOPLE: &[identity::DeviceKind] = &[identity::DeviceKind::Person];

impl mls_view::Program for Rooms {
    const PROGRAM: &'static str = chat::PROGRAM;
    const DEVICE_SECRET: &'static str = "seal/device";
    const STATE_KEY: &'static str = "mls/key";
    const STATE: &'static str = "mls/state";
    type Local = Commits;
    type Host = Host;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        chat::group_id(chain, place)
    }

    async fn group(host: &Host, place: &str) -> Result<Option<Group>, Error> {
        host.query(asked_group(place)).await
    }

    async fn welcome(host: &Host, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        let asked = conversations::ask::Welcome {
            resource: crate::place::resource(&place),
            epoch,
        };
        host.query(asked).await
    }

    async fn commits(
        host: &Host,
        place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let asked = conversations::ask::Commits {
            resource: crate::place::resource(&place),
            from,
            limit,
        };
        host.query(asked).await
    }

    async fn key_packages(host: &Host, devices: Vec<Vec<u8>>) -> Result<Vec<mls_view::Add>, Error> {
        let offered = host
            .query(conversations::ask::KeyPackages {
                program: chat::PROGRAM.into(),
                devices,
            })
            .await?;
        Ok(offered
            .into_iter()
            .filter_map(|(device, package)| {
                let key_package = package?;
                Some(mls_view::Add {
                    device,
                    key_package,
                })
            })
            .collect())
    }

    async fn rejoin(host: &Host, place: &str) -> Result<(), Error> {
        let op = conversations::Op::Rejoin {
            resource: crate::place::resource(&place),
        };
        submit(host, op).await.map(|_| ())
    }

    async fn publish_key_packages(
        host: &Host,
        key_packages: Vec<Vec<u8>>,
        last_resort: Vec<u8>,
    ) -> Result<(), Error> {
        let op = conversations::Op::PublishKeyPackages {
            program: chat::PROGRAM.into(),
            key_packages,
            last_resort: Some(last_resort),
        };
        submit(host, op).await.map(|_| ())
    }
}

pub(crate) type Held = mls_view::Held<Rooms>;
pub(crate) type Slot = mls_view::Slot<Rooms>;

#[derive(Debug)]
pub(crate) struct RoomSeal {
    pub(crate) slot: Slot,
    pub(crate) channel: String,
    pub(crate) me: u64,
    pub(crate) mls: bool,
    pub(crate) joined: bool,
    pub(crate) owed: bool,
    pub(crate) owes: bool,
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

pub(crate) fn seal_moved(heard: crate::heard::Heard<'_>, channel: &str) -> bool {
    let id = crate::place::resource(channel).key();
    let epoch = conversations::tables::ROOM_EPOCHS.key(&id);
    let group = conversations::tables::GROUPS.key(&id);
    let wraps = trimmed(
        conversations::tables::WRAPS.key(&(id.clone(), [0u8; 32], 0u64)),
        40,
    );
    let commits = trimmed(conversations::tables::COMMITS.key(&(id, 0u64)), 8);
    devices_moved(heard)
        || heard.talk_keys().iter().any(|key| {
            *key == epoch || *key == group || key.starts_with(&wraps) || key.starts_with(&commits)
        })
}

pub(crate) fn devices_moved(heard: crate::heard::Heard<'_>) -> bool {
    let packages = trimmed(conversations::tables::KEY_PACKAGES.key(&[0u8; 32]), 32);
    heard.whole()
        || heard
            .talk_keys()
            .iter()
            .any(|key| key.starts_with(&packages))
}

pub(crate) fn sealed_row(row: &MsgRow) -> bool {
    !row.deleted
        && matches!(row.blocks.as_slice(), [block] if *block == Block::paragraph(conversations::SEALED))
}

pub(crate) fn keys_of(
    device: &Agreement,
    channel: &str,
    wraps: &[WrapRow],
) -> BTreeMap<u64, [u8; 32]> {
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

fn refused(refusal: Refused) -> Error {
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

async fn submit(host: &Host, op: Op) -> Result<Vec<u8>, Error> {
    match host
        .ask::<Submit<::conversations::Conversations>>(op)
        .await?
    {
        Submitted::Applied { output, .. } => Ok(output),
        Submitted::Refused { refusal, .. } => Err(refusal),
        Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
    }
}

fn post_key(channel: &str, seq: u64) -> String {
    format!("mls/post/{channel}/{seq}")
}

fn sent_key(channel: &str, message_id: &str) -> String {
    format!("mls/sent/{channel}/{message_id}")
}

fn keep_blocks(host: &Host, held: &Held, label: &str, blocks: &[Block]) -> Result<(), Error> {
    let plain = borsh::to_vec(blocks).map_err(fault)?;
    view::store::set(host, label, Some(&held.sealed(label, &plain)?));
    Ok(())
}

async fn kept_blocks(host: &Host, held: &Held, label: &str) -> Result<Option<Vec<Block>>, Error> {
    let Some(kept) = view::store::get::<Vec<u8>>(host, label).await? else {
        return Ok(None);
    };
    let plain = held.opened(label, &kept);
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

pub(crate) async fn agreement_keys(
    host: &Host,
    accounts: &[u64],
) -> Result<Vec<(u64, [u8; 32])>, Error> {
    let targets = targets_of::<Rooms>(host, accounts, PEOPLE).await?;
    let keys = (targets.into_iter()).flat_map(|(account, held)| {
        held.into_iter()
            .map(move |target| (account, target.agreement_key))
    });
    Ok(keys.collect())
}

pub(crate) async fn readers(host: &Host, channel: &str) -> Result<Option<Vec<u64>>, Error> {
    Ok(read_by(host, channel).await?.0)
}

async fn read_by(host: &Host, channel: &str) -> Result<(Option<Vec<u64>>, bool), Error> {
    if let Some((a, b)) = chat::dm_peers(channel) {
        return Ok((Some(vec![a, b]), false));
    }
    let asked = chat::ask::Channel {
        channel_id: channel.to_owned(),
    };
    let Some(info) = host.query(asked).await? else {
        return Ok((None, false));
    };
    let archived = info.channel.archived;
    if !info.channel.members_only() {
        return Ok((None, archived));
    }
    let seated = crate::queries::members(host.clone(), channel.to_owned()).await?;
    let seats = seated.into_iter().map(|row| row.principal);
    let principals = std::iter::once(info.channel.owner).chain(seats);
    let mut readers = Vec::new();
    for principal in principals {
        let Principal::Account(account) = principal else {
            return Ok((None, archived));
        };
        if !readers.contains(&account) {
            readers.push(account);
        }
    }
    Ok((Some(readers), archived))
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

async fn read_room(
    host: &Host,
    slot: &Slot,
    channel: &str,
    me: u64,
    known_people: Option<bool>,
) -> Result<Read, Error> {
    let held = ready(host, slot, me).await?;
    let (read, archived) = read_by(host, channel).await?;
    let accounts = read.clone().unwrap_or_default();
    let targets = targets_of::<Rooms>(host, &accounts, PEOPLE).await?;
    let group = host
        .query(conversations::ask::Group {
            resource: crate::place::resource(&channel),
        })
        .await?;
    let sealing = host
        .query(conversations::ask::Sealing {
            resources: vec![crate::place::resource(channel)],
        })
        .await?;
    let before_mls =
        (sealing.into_iter()).find(|(room, _)| *room == crate::place::resource(channel));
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
                .query(conversations::ask::Wraps {
                    resource: crate::place::resource(&channel),
                    devices: vec![held.agreement.public],
                })
                .await?;
            keys_of(&held.agreement, channel, &wraps)
        }
        None => BTreeMap::new(),
    };
    let (joined, owed, owes) = match &group {
        Some(group) => {
            let joined = read_on(host, &held, channel, group).await?;
            let plan = plan::<Rooms>(host, group, &targets).await?;
            let owed = group.behind || !plan.is_empty();
            let commits = !archived && mine_live(&held, &targets) && accounts.contains(&me);
            let owes = joined && owed && commits;
            (joined, owed, owes)
        }
        None => (false, false, false),
    };
    Ok(Read::Sealed(RoomSeal {
        slot: slot.clone(),
        channel: channel.to_owned(),
        me,
        mls: group.is_some(),
        joined,
        owed,
        owes,
        keys,
        opened: BTreeMap::new().into(),
        asked: BTreeSet::new(),
    }))
}

async fn read_on(host: &Host, held: &Held, channel: &str, group: &Group) -> Result<bool, Error> {
    let turn = held.turn(channel);
    let _turn = turn.lock().await;
    if !mls_view::join(host, held, channel, group).await? {
        return Ok(false);
    }
    loop {
        let after = held.member.borrow().cursor(channel);
        let asked = conversations::ask::MlsSealed {
            resource: crate::place::resource(&channel),
            after,
            limit: PAGE,
        };
        let rows = host.query(asked).await?;
        let more = rows.len() >= PAGE as usize;
        for row in &rows {
            let Some(mine) = held.member.borrow().epoch(channel) else {
                held.keep(host).await?;
                return Ok(false);
            };
            if row.epoch > mine && !mls_view::apply(host, held, channel, mine, row.epoch).await? {
                held.keep(host).await?;
                return Ok(false);
            }
            if held.member.borrow().epoch(channel) == Some(row.epoch) {
                hear_post(host, held, channel, row).await?;
            }
            held.member.borrow_mut().read_to(channel, row.seq);
        }
        held.keep(host).await?;
        if !more {
            break;
        }
    }
    let mine = held.member.borrow().epoch(channel);
    let reached = match mine {
        Some(mine) if mine < group.epoch => {
            mls_view::apply(host, held, channel, mine, group.epoch).await?
        }
        Some(_) => true,
        None => false,
    };
    held.keep(host).await?;
    Ok(reached && held.member.borrow().epoch(channel) == Some(group.epoch))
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
            .filter(|_| {
                author.is_some_and(|author| sender == chat::credential(&held.chain, author))
            })
            .map(|said| said.blocks),
        _ => None,
    };
    let blocks = blocks.unwrap_or_else(|| vec![Block::paragraph(words::SEALED_UNOPENED)]);
    keep_blocks(host, held, &label, &blocks)
}

async fn sweep(host: &Host) -> Result<(), Error> {
    let (swept, head) = host.query(conversations::ask::Swept).await?;
    if swept >= head {
        return Ok(());
    }
    loop {
        let more = submit(host, conversations::Op::Sweep { limit: PAGE }).await?;
        if !borsh::from_slice::<bool>(&more).unwrap_or(false) {
            return Ok(());
        }
    }
}

async fn commit(host: &Host, held: &Held, channel: &str, me: u64) -> Result<bool, Error> {
    let committing = held.local.turn(channel);
    let _committing = committing.lock().await;
    let accounts = readers(host, channel).await?.unwrap_or_default();
    let targets = targets_of::<Rooms>(host, &accounts, PEOPLE).await?;
    let asked = conversations::ask::Group {
        resource: crate::place::resource(&channel),
    };
    let group = host
        .query(asked)
        .await?
        .ok_or_else(|| fault("the room has no group"))?;
    if !read_on(host, held, channel, &group).await? {
        return Err(Error::new("wrong_state", words::SEAL_WAITING));
    }
    let plan = plan::<Rooms>(host, &group, &targets).await?;
    if !group.behind && plan.is_empty() {
        return Ok(false);
    }
    if !mine_live(held, &targets) || !accounts.contains(&me) {
        return Err(Error::new("wrong_state", words::DEVICE_NOT_LIVE));
    }
    let (commit, welcome) = {
        let turn = held.turn(channel);
        let _turn = turn.lock().await;
        let made = held
            .member
            .borrow_mut()
            .propose(channel, &plan.key_packages(), &plan.removes);
        let made = made.map_err(refused)?;
        held.keep(host).await?;
        made
    };
    let epoch = group.epoch;
    let op = conversations::Op::Commit {
        resource: crate::place::resource(&channel),
        commit,
        welcome,
    };
    match landed(host, op, channel, |next| next.epoch > epoch).await {
        Ok(next) => read_on(host, held, channel, &next).await.map(|_| true),
        Err(refusal) => {
            if let Some(group) = host.query(asked_group(channel)).await? {
                read_on(host, held, channel, &group).await?;
            }
            Err(refusal)
        }
    }
}

fn asked_group(channel: &str) -> conversations::ask::Group {
    conversations::ask::Group {
        resource: crate::place::resource(channel),
    }
}

async fn landed(
    host: &Host,
    op: Op,
    channel: &str,
    done: impl Fn(&Group) -> bool,
) -> Result<Group, Error> {
    let shown = async || Ok::<_, Error>(host.query(asked_group(channel)).await?.filter(&done));
    match host
        .landed::<::conversations::Conversations, _>(op, shown)
        .await?
    {
        Some(group) => Ok(group),
        None => Err(Error::new("wrong_state", words::SEAL_NOT_LANDED)),
    }
}

async fn seal_room(host: &Host, slot: &Slot, channel: &str, me: u64) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    let seal = conversations::Op::SealGroup {
        resource: crate::place::resource(&channel),
    };
    let land = landed(host, seal, channel, |_| true);
    match mls_view::seal(host, &held, channel, land).await? {
        Some(_) => commit(host, &held, channel, me).await.map(|_| ()),
        None => Ok(()),
    }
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
        .query(conversations::ask::Sealing {
            resources: vec![crate::place::resource(channel)],
        })
        .await?;
    Ok(sealing
        .iter()
        .any(|(room, _)| *room == crate::place::resource(channel)))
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
        _ => {
            commit(host, &held, &channel, me).await?;
        }
    }
    let said = Said {
        message_id: message_id.clone(),
        blocks,
    };
    let message = {
        let turn = held.turn(&channel);
        let _turn = turn.lock().await;
        let plain = borsh::to_vec(&said).map_err(fault)?;
        let message = held
            .member
            .borrow_mut()
            .say(&channel, &plain)
            .map_err(refused)?;
        held.keep(host).await?;
        keep_blocks(host, &held, &sent_key(&channel, &message_id), &said.blocks)?;
        message
    };
    let op = Op::PostMls {
        at: crate::place::in_thread(&channel, thread),
        message_id,
        message,
        in_timeline: in_channel,
    };
    host.ask::<Submit<::conversations::Conversations>>(op).await
}

pub(crate) async fn post(host: &Host, seal: Shared, me: u64, op: Op) -> Option<String> {
    let (channel_id, message_id, blocks, thread, in_channel) = match op {
        Op::Post {
            at,
            message_id,
            blocks,
            in_timeline,
        } => {
            let thread = at.thread();
            (at.resource.id, message_id, blocks, thread, in_timeline)
        }
        op => {
            return design::failure(&host.ask::<Submit<::conversations::Conversations>>(op).await);
        }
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
            .get(&crate::message::room_id(&row))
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
            || self
                .panes()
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
                let owes = seal.owes;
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
                if owes {
                    self.commit_owed(id, cx);
                }
            }
            Err(refusal) => cx.log_refused("sealing", &refusal),
        }
        cx.notify();
    }

    fn commit_owed(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let committed = match ready(&host, &slot, me).await {
                Ok(held) => commit(&host, &held, &id, me).await,
                Err(refusal) => Err(refusal),
            };
            let _ = this.update(cx, |chat, cx| match committed {
                Ok(true) => chat.read_seal(id, cx),
                Ok(false) => {}
                Err(refusal) => cx.log_refused("sealing", &refusal),
            });
        })
        .detach();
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
        .query(conversations::ask::Sealed {
            resource: crate::place::resource(&channel),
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
        let replies = (self.threads.values()).filter_map(|thread| thread.replies.ready());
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
