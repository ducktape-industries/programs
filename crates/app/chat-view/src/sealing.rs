//! Sealed rooms on this device, DMs and members-only groups, on MLS: this device's member (`mls`),
//! its chat entry in identity and KeyPackages in chat, each room's group read on in seq order, and
//! posts sealed or opened under it; a room sealed before MLS still opens its old posts by its wraps.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat_contract::Principal;
use conversations_contract::Block;
use conversations_contract::{Group, Op};
use conversations_contract::{SealedRow, WrapRow};
use mls_view::mls_keys::{Ending, Keys};
use mls_view::{is_live, mine_live, publish, ready, targets_of};
use view::prelude::*;

use crate::Chat;
use crate::member::{
    Held, Mls, Rooms, Said, Slot, asked_group, fault, keep_blocks, kept_blocks, post_key, read_on,
    said_blocks, sent_key,
};
use crate::words;

const PEOPLE: &[identity_contract::DeviceKind] = &[identity_contract::DeviceKind::Person];

#[derive(Clone, Debug)]
pub(crate) struct RoomSeal {
    pub(crate) slot: Slot,
    pub(crate) channel: String,
    pub(crate) me: u64,
    pub(crate) mls: bool,
    pub(crate) joined: bool,
    pub(crate) owed: bool,
    pub(crate) owes: bool,
    pub(crate) within: bool,
    pub(crate) keys: BTreeMap<u64, [u8; 32]>,
    pub(crate) epoch: Option<u64>,
}

impl PartialEq for RoomSeal {
    fn eq(&self, other: &RoomSeal) -> bool {
        let read = |seal: &RoomSeal| {
            let member = (seal.mls, seal.joined, seal.owed, seal.owes);
            (seal.me, member, seal.epoch)
        };
        self.channel == other.channel && read(self) == read(other) && self.keys == other.keys
    }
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
    // each room's seal revision, moved each time its seal is read again (`Given::seal`)
    pub(crate) moved: BTreeMap<String, u64>,
    pub(crate) tried: BTreeMap<String, Offered>,
    pub(crate) following: BTreeMap<String, Task<()>>,
    pub(crate) keeping: Option<Task<()>>,
    pub(crate) sealable: BTreeSet<String>,
    pub(crate) publication: Publication,
    pub(crate) opened: Option<String>,
    pub(crate) slot: Slot,
}

pub(crate) struct Device {
    slot: Slot,
    me: u64,
    signer: Vec<u8>,
    published: Option<bool>,
}

impl Device {
    pub(crate) fn me(&self) -> u64 {
        self.me
    }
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

/// The key packages a room's devices offered: which package each device's next group takes.
type Offered = Vec<(Vec<u8>, Vec<u8>)>;

#[derive(Clone, PartialEq)]
pub(crate) enum Read {
    Open {
        sealable: bool,
        peer_live: bool,
        offered: Offered,
    },
    Sealed(RoomSeal),
}

pub(crate) enum Unsealed {
    Held(&'static str),
    Said(String),
}

async fn keep_devices(host: &Host, slot: &Slot, me: u64, pressed: bool) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    let moved = async |room: &conversations_contract::Resource| {
        let channel = crate::place::of_root_key(&room.key());
        commit(host, &held, &channel, me).await.map(|_| ())
    };
    conversations_sealed::keep_account::<Rooms>(host, &held, pressed, moved).await
}

pub(crate) async fn publish_entry(host: &Host, device: &Device) -> Result<(), Error> {
    if device.published == Some(true) {
        return Ok(());
    }
    let held = ready(host, &device.slot, device.me).await?;
    let _publishing = held.local.client.entry.lock().await;
    let live = match device.published {
        None => is_live(host, &device.slot, device.me, &device.signer).await?,
        Some(live) => live,
    };
    match live {
        true => Ok(()),
        false => publish(host, &device.slot, device.me, &device.signer).await,
    }
}

pub(crate) async fn enter(host: &Host, device: &Device) -> Result<(), Error> {
    let entered = keep_devices(host, &device.slot, device.me, true).await;
    entered.map(|_| ())
}

async fn send_archives(host: &Host, slot: &Slot, me: u64) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::send_archives::<Rooms>(host, &held).await;
    Ok(())
}

pub(crate) fn mine(device: [u8; 32], wraps: &[WrapRow]) -> impl Iterator<Item = &WrapRow> {
    (wraps.iter()).filter(move |row| row.device == device && !row.unopenable)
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

pub(crate) async fn readers(host: &Host, channel: &str) -> Result<Option<Vec<u64>>, Error> {
    Ok(read_by(host, channel).await?.0)
}

async fn read_by(host: &Host, channel: &str) -> Result<(Option<Vec<u64>>, bool), Error> {
    if let Some((a, b)) = chat_contract::dm_peers(channel) {
        return Ok((Some(vec![a, b]), false));
    }
    let asked = chat_contract::ask::Channel {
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
    for &number in readers {
        let profile = host
            .query(identity_contract::ask::Profile { number })
            .await?;
        let program = profile
            .is_some_and(|profile| matches!(profile.kind, identity_contract::Kind::Program { .. }));
        if program {
            return Ok(false);
        }
    }
    Ok(true)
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
        .query(conversations_contract::ask::Group {
            resource: crate::place::resource(channel),
        })
        .await?;
    let sealing = host
        .query(conversations_contract::ask::Sealing {
            resources: vec![crate::place::resource(channel)],
        })
        .await?;
    let before_mls =
        (sealing.into_iter()).find(|(room, _)| *room == crate::place::resource(channel));
    if group.is_none() && before_mls.is_none() {
        let peer_live = (accounts.iter())
            .filter(|account| **account != me)
            .all(|account| targets.get(account).is_some_and(|held| !held.is_empty()));
        let direct = chat_contract::dm_peers(channel).is_some();
        let all_people = match read {
            Some(readers) => people(host, &readers, known_people).await?,
            None => false,
        };
        let mine = mine_live(host, &held, &targets).await?;
        let sealable = all_people && accounts.contains(&me) && mine && (peer_live || !direct);
        let devices: Vec<Vec<u8>> = (targets.values().flatten())
            .filter(|_| sealable && direct)
            .map(|target| target.device.clone())
            .collect();
        let offered = match devices.is_empty() {
            true => Vec::new(),
            false => <Mls as mls_view::Program>::key_packages(host, devices)
                .await?
                .into_iter()
                .map(|offer| (offer.device, offer.key_package))
                .collect(),
        };
        return Ok(Read::Open {
            sealable,
            peer_live,
            offered,
        });
    }
    let keys = match before_mls {
        Some(_) => {
            let keys = held.keys(host);
            let device = keys.agreement().await?;
            let wraps = host
                .query(conversations_contract::ask::Wraps {
                    resource: crate::place::resource(channel),
                    devices: vec![device],
                })
                .await?;
            let mut opened = BTreeMap::new();
            for row in mine(device, &wraps) {
                let (wrapped, at) = (row.wrapped.clone(), channel.to_owned());
                if let Some(key) = keys.unwrap(wrapped, at, row.epoch).await? {
                    opened.insert(row.epoch, key);
                }
            }
            opened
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
        epoch: group.as_ref().map(|group| group.epoch),
        joined,
        owed,
        owes,
        within: conversations_sealed::emulation::<Rooms>(&held).is_some(),
        keys,
    }))
}

fn waited_for(within: bool) -> &'static str {
    match within {
        true => words::SEAL_WAITS_FOR_A_MEMBER,
        false => words::SEAL_WAITS_FOR_A_SEND,
    }
}

fn waiting(held: &Held) -> Error {
    let within = conversations_sealed::emulation::<Rooms>(held).is_some();
    Error::new("wrong_state", waited_for(within))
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
    let asked = conversations_contract::ask::Group {
        resource: crate::place::resource(channel),
    };
    let group = host
        .query(asked)
        .await?
        .ok_or_else(|| fault("the room has no group"))?;
    if !read_on(host, held, channel, &group).await? {
        return Err(waiting(held));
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
        let keys = held.keys(host);
        let turn = keys.turn().await?;
        let made = proposed(&keys, held, channel, &plan, rotate).await;
        turn.end().await?;
        made?
    };
    let epoch = group.epoch;
    let op = conversations_contract::Op::Commit {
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

async fn proposed(
    keys: &impl Keys,
    held: &Held,
    channel: &str,
    plan: &mls_view::Plan,
    rotate: Option<[u8; 32]>,
) -> Result<mls_view::mls_keys::Committed, Error> {
    let emulation = conversations_sealed::emulation::<Rooms>(held);
    let (place, adds, removes) = (
        channel.to_owned(),
        plan.key_packages(),
        plan.removes.clone(),
    );
    match (keys.shared(place.clone()).await?, emulation) {
        (false, _) => keys.propose(place, adds, removes).await,
        (true, Some(emulation)) => {
            (keys.propose_emulated(place, emulation, rotate, adds, removes)).await
        }
        (true, None) => Err(waiting(held)),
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
        .landed::<::conversations_contract::Contract, _>(op, shown)
        .await?
    {
        Some(group) => Ok(group),
        None => Err(Error::new("wrong_state", words::SEAL_NOT_LANDED)),
    }
}

async fn seal_room(host: &Host, slot: &Slot, channel: &str, me: u64) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    let seal = conversations_contract::Op::SealGroup {
        resource: crate::place::resource(channel),
    };
    let land = landed(host, seal, channel, |_| true);
    match mls_view::seal(host, &held, channel, land).await? {
        Some(_) => commit(host, &held, channel, me).await.map(|_| ()),
        None => Ok(()),
    }
}

pub(crate) async fn person(host: &Host, peer: u64, known: Option<bool>) -> Result<bool, Error> {
    people(host, &[peer], known).await
}

async fn is_sealed(host: &Host, channel: &str) -> Result<bool, Error> {
    if host.query(asked_group(channel)).await?.is_some() {
        return Ok(true);
    }
    let sealing = host
        .query(conversations_contract::ask::Sealing {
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
    let group = host.query(asked_group(&channel)).await?;
    let behind = group.as_ref().is_none_or(|group| group.behind);
    let owed = {
        let seal = seal.borrow();
        seal.owed || !seal.within
    };
    match group {
        Some(group) if !(behind || owed || sealed_before_mls) => {
            if !read_on(host, &held, &channel, &group).await? {
                return Err(waiting(&held));
            }
        }
        _ => {
            commit(host, &held, &channel, me).await?;
        }
    }
    if conversations_sealed::unbound::<Rooms>(host, &held, &channel).await? {
        commit(host, &held, &channel, me).await?;
    }
    let said = Said {
        message_id: message_id.clone(),
        blocks,
    };
    let plain = borsh::to_vec(&said).map_err(fault)?;
    if held.keys(host).shared(channel.clone()).await? {
        keep_blocks(host, &held, &sent_key(&channel, &message_id), &said.blocks).await?;
        let post = (channel, message_id, plain, thread, in_channel);
        return post_as_account(host, &held, post).await;
    }
    let message = {
        let keys = held.keys(host);
        let turn = keys.turn().await?;
        let said_now = keys.say(channel.clone(), plain).await;
        turn.end().await?;
        let message = said_now?;
        keep_blocks(host, &held, &sent_key(&channel, &message_id), &said.blocks).await?;
        message
    };
    let op = Op::PostMls {
        at: crate::place::in_thread(&channel, thread),
        message_id,
        message,
        in_timeline: in_channel,
    };
    host.ask::<Submit<::conversations_contract::Contract>>(op)
        .await
}

async fn post_as_account(
    host: &Host,
    held: &Held,
    post: (String, String, Vec<u8>, Option<u64>, bool),
) -> Result<Submitted, Error> {
    loop {
        let sent = send_as_account(host, held, &post).await?;
        let taken = matches!(&sent, Submitted::Refused { refusal, .. }
            if refusal.message == conversations_contract::GENERATION_TAKEN);
        if !taken {
            return Ok(sent);
        }
        let channel = &post.0;
        let group = (host.query(asked_group(channel)).await?)
            .ok_or_else(|| fault("the room has no group"))?;
        read_on(host, held, channel, &group).await?;
    }
}

async fn send_as_account(
    host: &Host,
    held: &Held,
    post: &(String, String, Vec<u8>, Option<u64>, bool),
) -> Result<Submitted, Error> {
    let (channel, message_id, plain, thread, in_channel) = post;
    let keys = held.keys(host);
    let sent = {
        let turn = keys.turn().await?;
        let sent = keys.say_unconfirmed(channel.clone(), plain.clone()).await;
        turn.end().await?;
        sent?
    };
    let generation_id =
        (sent.generation_id).ok_or_else(|| fault("an account leaf's post names no generation"))?;
    let op = Op::PostAccountMls {
        at: crate::place::in_thread(channel, *thread),
        message_id: message_id.clone(),
        message: sent.message,
        in_timeline: *in_channel,
        generation_id,
    };
    let posted = host
        .ask::<Submit<::conversations_contract::Contract>>(op)
        .await?;
    if let Submitted::Refused { .. } = posted {
        return Ok(posted);
    }
    let turn = keys.turn().await?;
    let confirmed = keys
        .confirm(channel.clone(), sent.epoch, sent.generation)
        .await;
    turn.end().await?;
    confirmed?;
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
            return design::failure(
                &host
                    .ask::<Submit<::conversations_contract::Contract>>(op)
                    .await,
            );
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
        let seal = seal.borrow();
        let line = match seal.waiting() {
            true => waited_for(seal.within),
            false => words::SEALED_LOCK,
        };
        return Some(line.to_owned());
    }
    let me = chat.my_account()?;
    let peer = crate::names::dm_peer_of(me, &room.id)?;
    let names = chat.names.ready()?;
    let peer = Principal::Account(peer);
    let program = matches!(names.kind(&peer), Some(chat_contract::Kind::Program { .. }));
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

    fn peer_kind(&self, peer: u64) -> Option<bool> {
        let names = self.names.ready()?;
        let kind = names.kind(&Principal::Account(peer))?;
        Some(!matches!(kind, chat_contract::Kind::Program { .. }))
    }

    pub(crate) fn direct_peer(&self, channel: &str) -> Option<(String, u64, u64, Option<bool>)> {
        let me = self.my_account()?;
        let peer = crate::names::dm_peer_of(me, channel)?;
        Some((channel.to_owned(), me, peer, self.peer_kind(peer)))
    }

    fn read_waiting_seals(&mut self, cx: &mut Context<Self>) {
        let rooms: Vec<String> = self.frames.posts.keys().cloned().collect();
        for id in rooms {
            self.follow_seal(id, Some(true), cx);
        }
    }

    fn read_unjoined_seals(&mut self, cx: &mut Context<Self>) {
        let unjoined: Vec<String> = (self.seals.rooms.iter())
            .filter(|(_, seal)| seal.borrow().waiting())
            .map(|(id, _)| id.clone())
            .collect();
        for id in unjoined {
            self.read_seal(id, cx);
        }
    }

    fn signer(&self) -> Option<Vec<u8>> {
        unhex(&self.session.signer).filter(|key| !key.is_empty())
    }

    fn device(&self) -> Option<Device> {
        Some(Device {
            slot: self.seals.slot.clone(),
            me: self.my_account()?,
            signer: self.signer()?,
            published: None,
        })
    }

    pub(crate) fn read_device(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(signer)) = (self.my_account(), self.signer()) else {
            return;
        };
        self.seals.publication = Publication::Reading;
        self.seals.keeping = None;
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
            Publication::Unread => return self.read_device(cx),
            Publication::Missing => {}
            _ => return,
        }
        let Some(device) = self.entering() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let live = publish_entry(&host, &device).await.map(|()| true);
            let _ = this.update(cx, |chat, cx| chat.device_read(device.me, live, cx));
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
        self.follow_devices(cx);
        self.enter_opened(cx);
        self.read_waiting_seals(cx);
    }

    fn follow_devices(&mut self, cx: &mut Context<Self>) {
        self.seals.keeping = None;
        let Some(me) = self.my_account() else {
            return;
        };
        if self.seals.publication != Publication::Live {
            return;
        }
        let slot = self.seals.slot.clone();
        self.seals.keeping = Some(cx.keep(
            move |_, reading| {
                let (host, slot) = (reading.host(), slot.clone());
                async move {
                    let held = ready(&host, &slot, me).await?;
                    conversations_sealed::kept_by::<Rooms>(&host, &held).await
                }
            },
            |chat, by, cx| match by {
                Ok(_) => chat.keep_devices(false, cx),
                Err(refusal) => cx.log_refused("what the device group is kept by", &refusal),
            },
        ));
    }

    fn enter_opened(&mut self, cx: &mut Context<Self>) {
        if self.seals.publication != Publication::Live {
            return;
        }
        let opened = self.seals.opened.as_ref();
        let Some(seal) = opened.and_then(|id| self.seals.rooms.get(id)) else {
            return;
        };
        let within = seal.borrow().within;
        self.seals.opened = None;
        if !within {
            self.keep_devices(true, cx);
        }
    }

    pub(crate) fn entering(&mut self) -> Option<Device> {
        let mut device = self.device()?;
        device.published = match self.seals.publication {
            Publication::Unsupported => return None,
            Publication::Live => Some(true),
            Publication::Missing => {
                self.seals.publication = Publication::Asking;
                Some(false)
            }
            Publication::Unread | Publication::Reading | Publication::Asking => None,
        };
        Some(device)
    }

    pub(crate) fn entered(&mut self, me: u64, entered: Result<(), Error>, cx: &mut Context<Self>) {
        if self.my_account() != Some(me) {
            return;
        }
        let live = self.seals.publication == Publication::Live;
        match entered {
            Ok(()) if live => {}
            Ok(()) => self.device_read(me, Ok(true), cx),
            Err(refusal) => {
                cx.log_refused("device group", &refusal);
                if !live {
                    self.seals.publication = Publication::Unread;
                }
            }
        }
        self.read_unjoined_seals(cx);
    }

    pub(crate) fn keep_devices(&mut self, pressed: bool, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        if !matches!(self.seals.publication, Publication::Live) {
            return;
        }
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let kept = keep_devices(&host, &slot, me, pressed).await;
            let _ = this.update(cx, |chat, cx| match kept {
                Ok(true) => chat.read_unjoined_seals(cx),
                Ok(false) => {}
                Err(refusal) => cx.log_refused("device group", &refusal),
            });
        })
        .detach();
    }

    pub(crate) fn read_seal(&mut self, id: String, cx: &mut Context<Self>) {
        let peer = self
            .my_account()
            .and_then(|me| crate::names::dm_peer_of(me, &id));
        let known_people = peer.and_then(|peer| self.peer_kind(peer));
        if self.seal_followed(&id) {
            return self.follow_seal(id, known_people, cx);
        }
        let Some(me) = self.my_account() else {
            return;
        };
        let (host, slot, room) = (cx.host(), self.seals.slot.clone(), id.clone());
        let read = async move { read_room(&host, &slot, &room, me, known_people).await };
        cx.land(read, move |chat, read, cx| chat.seal_read(id, read, cx))
            .detach();
    }

    fn seal_followed(&self, id: &str) -> bool {
        self.room.as_ref().is_some_and(|room| room.id == id) || self.frames.posts.contains_key(id)
    }

    pub(crate) fn let_go_of_seals(&mut self) {
        let mut followed = std::mem::take(&mut self.seals.following);
        followed.retain(|id, _| self.seal_followed(id));
        self.seals.following = followed;
    }

    fn follow_seal(&mut self, id: String, known_people: Option<bool>, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let slot = self.seals.slot.clone();
        let (room, landing) = (id.clone(), id.clone());
        let following = cx.keep(
            move |_, reading| {
                let (host, slot, room) = (reading.host(), slot.clone(), room.clone());
                async move { read_room(&host, &slot, &room, me, known_people).await }
            },
            move |chat, read, cx| chat.seal_read(landing.clone(), read, cx),
        );
        self.seals.following.insert(id, following);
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

    pub(crate) fn seal_read(
        &mut self,
        id: String,
        read: Result<Read, Error>,
        cx: &mut Context<Self>,
    ) {
        self.send_archives(cx);
        match read {
            Ok(Read::Open {
                sealable, offered, ..
            }) => {
                self.seals.rooms.remove(&id);
                let direct = chat_contract::dm_peers(&id).is_some();
                if !direct {
                    match sealable {
                        true => self.seals.sealable.insert(id.clone()),
                        false => self.seals.sealable.remove(&id),
                    };
                }
                let seals_by_itself = direct
                    && sealable
                    && self.seals.tried.insert(id.clone(), offered.clone()) != Some(offered);
                self.seal_landed(&id, false, cx);
                if seals_by_itself {
                    self.seal_conversation(id, cx);
                }
            }
            Ok(Read::Sealed(seal)) => {
                self.seals.sealable.remove(&id);
                let owes = seal.owes;
                self.seals
                    .rooms
                    .insert(id.clone(), Rc::new(RefCell::new(seal)));
                self.seal_landed(&id, true, cx);
                self.enter_opened(cx);
                if owes {
                    self.commit_owed(id, cx);
                }
            }
            Err(refusal) => {
                cx.log_refused("sealing", &refusal);
                self.seal_unread(&id, cx);
            }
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

pub(crate) enum Shown {
    Blocks(u64, Vec<Block>),
    Later(u64),
    Unopenable(u64),
}

/// The sealed posts `seqs` as this device opens them, and whether its member is behind the room's
/// group (read on, then asked again).
pub(crate) async fn shown(
    host: &Host,
    seal: &Shared,
    seqs: &[u64],
) -> Result<(Vec<Shown>, bool), Error> {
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
        .query(conversations_contract::ask::Sealed {
            resource: crate::place::resource(&channel),
            seqs: unkept.clone(),
        })
        .await?;
    let cursor = held.keys(host).cursor(channel.clone()).await?;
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
    let asked = conversations_contract::ask::MlsSealed {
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
        keep_blocks(host, held, &post_key(channel, row.seq), &blocks).await?;
        recovered.insert(row.seq, blocks);
    }
    Ok(recovered)
}

#[cfg(test)]
mod tests;
