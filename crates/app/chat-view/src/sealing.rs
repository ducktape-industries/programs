//! Sealed rooms on this device, DMs and members-only groups, on MLS: this device's member (`mls`),
//! its chat entry in identity and KeyPackages in chat, each room's group read on in seq order, and
//! posts sealed or opened under it; a room sealed before MLS still opens its old posts by its wraps.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat::Principal;
use conversations::{Block, MsgRow};
use conversations::{Group, Op};
use conversations::{SealedRow, WrapRow};
use mls_member::Refused;
use mls_view::{Agreement, is_live, mine_live, publish, ready, targets_of};
use view::prelude::*;

use crate::Chat;
use crate::member::{
    Held, Mls, PAGE, Rooms, Said, Slot, asked_group, fault, keep_blocks, kept_blocks, post_key,
    read_on, said_blocks, sealed_row, sent_key, submit,
};
use crate::state::Room;
use crate::words;

const PEOPLE: &[identity::DeviceKind] = &[identity::DeviceKind::Person];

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

pub(crate) fn device_group_moved(heard: crate::heard::Heard<'_>, me: u64) -> bool {
    let first = conversations_sealed::devices_place::<Rooms>(me, 0);
    let every_generation = first.strip_suffix('0').unwrap_or(&first).to_owned();
    let groups = trimmed(conversations::tables::GROUPS.key(&every_generation), 2);
    devices_moved(heard) || heard.talk_keys().iter().any(|key| key.starts_with(&groups))
}

async fn keep_devices(host: &Host, slot: &Slot, me: u64) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    let kept = conversations_sealed::devices::<Rooms>(host, &held).await;
    conversations_sealed::send_archives::<Rooms>(host, &held).await;
    let kept = kept?;
    if kept {
        conversations_sealed::account::<Rooms>(host, &held).await?;
    }
    Ok(kept)
}

async fn send_archives(host: &Host, slot: &Slot, me: u64) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::send_archives::<Rooms>(host, &held).await;
    Ok(())
}

pub(crate) fn devices_moved(heard: crate::heard::Heard<'_>) -> bool {
    let packages = trimmed(conversations::tables::KEY_PACKAGES.key(&[0u8; 32]), 32);
    heard.whole()
        || heard
            .talk_keys()
            .iter()
            .any(|key| key.starts_with(&packages))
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
    let targets = targets_of::<Mls>(host, accounts, PEOPLE).await?;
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
    let targets = targets_of::<Mls>(host, &accounts, PEOPLE).await?;
    let group = host
        .query(conversations::ask::Group {
            resource: crate::place::resource(channel),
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
                    resource: crate::place::resource(channel),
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
            let room =
                conversations_sealed::room_plan::<Rooms>(host, &held, channel, group, &accounts)
                    .await?;
            let owed = group.behind || room.owed;
            let commits = !archived && room.live && accounts.contains(&me);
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
    let mut committed = false;
    while commit_once(host, held, channel, me).await? {
        committed = true;
    }
    Ok(committed)
}

async fn commit_once(host: &Host, held: &Held, channel: &str, me: u64) -> Result<bool, Error> {
    let committing = held.local.client.turn(channel);
    let _committing = committing.lock().await;
    let accounts = readers(host, channel).await?.unwrap_or_default();
    let asked = conversations::ask::Group {
        resource: crate::place::resource(channel),
    };
    let group = host
        .query(asked)
        .await?
        .ok_or_else(|| fault("the room has no group"))?;
    if !read_on(host, held, channel, &group).await? {
        return Err(Error::new("wrong_state", words::SEAL_WAITING));
    }
    let room =
        conversations_sealed::room_plan::<Rooms>(host, held, channel, &group, &accounts).await?;
    if !group.behind && !room.owed {
        return Ok(false);
    }
    let (plan, rotate) = (room.plan, room.rotate);
    if !room.live || !accounts.contains(&me) {
        return Err(Error::new("wrong_state", words::DEVICE_NOT_LIVE));
    }
    let (commit, welcome) = {
        let _turn = held.turn(host).await?;
        let emulation = conversations_sealed::emulation::<Rooms>(held);
        let made = {
            let mut member = held.member.borrow_mut();
            match (member.shared(channel), emulation) {
                (false, _) => member.propose(channel, &plan.key_packages(), &plan.removes),
                (true, Some(emulation)) => member.propose_emulated(
                    channel,
                    &emulation,
                    rotate,
                    &plan.key_packages(),
                    &plan.removes,
                ),
                (true, None) => return Err(Error::new("wrong_state", words::SEAL_WAITING)),
            }
        };
        let made = made.map_err(refused)?;
        held.keep(host).await?;
        made
    };
    let epoch = group.epoch;
    let op = conversations::Op::Commit {
        resource: crate::place::resource(channel),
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
        resource: crate::place::resource(channel),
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
    if conversations_sealed::unbound::<Rooms>(&held, &channel) {
        commit(host, &held, &channel, me).await?;
    }
    let said = Said {
        message_id: message_id.clone(),
        blocks,
    };
    let plain = borsh::to_vec(&said).map_err(fault)?;
    if held.member.borrow().shared(&channel) {
        keep_blocks(host, &held, &sent_key(&channel, &message_id), &said.blocks)?;
        let post = (channel, message_id, plain, thread, in_channel);
        return post_as_account(host, &held, post).await;
    }
    let message = {
        let _turn = held.turn(host).await?;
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

async fn post_as_account(
    host: &Host,
    held: &Held,
    post: (String, String, Vec<u8>, Option<u64>, bool),
) -> Result<Submitted, Error> {
    let (channel, message_id, plain, thread, in_channel) = post;
    loop {
        let sent = send_as_account(
            host,
            held,
            &channel,
            &message_id,
            &plain,
            thread,
            in_channel,
        )
        .await?;
        let taken = matches!(&sent, Submitted::Refused { refusal, .. }
            if refusal.message == conversations::GENERATION_TAKEN);
        if !taken {
            return Ok(sent);
        }
        let group = (host.query(asked_group(&channel)).await?)
            .ok_or_else(|| fault("the room has no group"))?;
        read_on(host, held, &channel, &group).await?;
    }
}

async fn send_as_account(
    host: &Host,
    held: &Held,
    channel: &str,
    message_id: &str,
    plain: &[u8],
    thread: Option<u64>,
    in_channel: bool,
) -> Result<Submitted, Error> {
    let sent = {
        let _turn = held.turn(host).await?;
        let sent = (held.member.borrow_mut())
            .say_unconfirmed(channel, plain)
            .map_err(refused)?;
        held.keep(host).await?;
        sent
    };
    let generation_id =
        (sent.generation_id).ok_or_else(|| fault("an account leaf's post names no generation"))?;
    let op = Op::PostAccountMls {
        at: crate::place::in_thread(channel, thread),
        message_id: message_id.to_owned(),
        message: sent.message,
        in_timeline: in_channel,
        generation_id,
    };
    let posted = host
        .ask::<Submit<::conversations::Conversations>>(op)
        .await?;
    if let Submitted::Refused { .. } = posted {
        return Ok(posted);
    }
    let _turn = held.turn(host).await?;
    (held.member.borrow_mut())
        .confirm(channel, sent.epoch, sent.generation)
        .map_err(refused)?;
    held.keep(host).await?;
    Ok(posted)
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
            .get(&crate::message::room_id(row))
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
        self.keep_devices(cx);
        self.read_waiting_seals(cx);
    }

    pub(crate) fn keep_devices(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        if !matches!(self.seals.publication, Publication::Live) {
            return;
        }
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let kept = keep_devices(&host, &slot, me).await;
            let _ = this.update(cx, |_, cx| {
                if let Err(refusal) = &kept {
                    cx.log_refused("device group", refusal);
                }
            });
        })
        .detach();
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

    fn send_archives(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let sent = send_archives(&host, &slot, me).await;
            let _ = this.update(cx, |_, cx| {
                if let Err(refusal) = &sent {
                    cx.log_refused("archive", refusal);
                }
            });
        })
        .detach();
    }

    fn seal_read(&mut self, id: String, read: Result<Read, Error>, cx: &mut Context<Self>) {
        self.send_archives(cx);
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
            Some(blocks) if !unopened(&blocks) => shown.push(Shown::Blocks(seq, blocks)),
            _ => unkept.push(seq),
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
    let recovered = recover(host, &held, &channel, cursor, &unkept, &old).await?;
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
            None => shown.push(match recovered.get(&seq) {
                Some(blocks) => Shown::Blocks(seq, blocks.clone()),
                None => Shown::Unopenable(seq),
            }),
        }
    }
    Ok((shown, behind))
}

fn unopened(blocks: &[Block]) -> bool {
    matches!(blocks, [block] if *block == Block::paragraph(words::SEALED_UNOPENED))
}

async fn recover(
    host: &Host,
    held: &Held,
    channel: &str,
    cursor: u64,
    unkept: &[u64],
    old: &[SealedRow],
) -> Result<BTreeMap<u64, Vec<Block>>, Error> {
    let lost: Vec<u64> = (unkept.iter().copied())
        .filter(|seq| *seq <= cursor && !old.iter().any(|row| row.seq == *seq))
        .collect();
    let mut recovered = BTreeMap::new();
    let (Some(&first), Some(&last)) = (lost.first(), lost.last()) else {
        return Ok(recovered);
    };
    let asked = conversations::ask::MlsSealed {
        resource: crate::place::resource(channel),
        after: first.saturating_sub(1),
        limit: u32::try_from(last - first + 1).unwrap_or(u32::MAX),
    };
    let rows = host.query(asked).await?;
    let mut history = conversations_sealed::History::default();
    for row in rows.iter().filter(|row| lost.contains(&row.seq)) {
        let opened = history.open::<Rooms>(host, held, channel, row).await?;
        let blocks = opened.and_then(|(plain, sender)| said_blocks(held, row, &plain, &sender));
        let Some(blocks) = blocks else {
            continue;
        };
        keep_blocks(host, held, &post_key(channel, row.seq), &blocks)?;
        recovered.insert(row.seq, blocks);
    }
    Ok(recovered)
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
