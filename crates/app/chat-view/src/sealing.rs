//! Sealed rooms on this device, DMs and members-only groups: which rooms seal and when, this device's
//! entry into its account, and what the room shows of its seal, over conversations-sealed's groups and posts; a
//! room sealed before MLS still opens its old posts by its wraps.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat_contract::Principal;
use conversations_contract::Block;
use conversations_contract::{Group, Op};
use conversations_contract::{SealedRow, WrapRow};
use conversations_sealed::{Afar, Client, PeerKeys, Posted, Sent};
use mls_view::mls_keys::Keys;
use mls_view::{mine_live, ready, targets_of};
use view::prelude::*;

use crate::Chat;
use crate::member::{Mls, Rooms, Slot};
use crate::{posting, words};

const PEOPLE: &[identity_contract::DeviceKind] = &[identity_contract::DeviceKind::Person];

#[derive(Clone, Debug)]
pub(crate) struct RoomSeal {
    pub(crate) slot: Slot,
    pub(crate) channel: String,
    pub(crate) me: u64,
    pub(crate) group: Option<Group>,
    pub(crate) there: bool,
    pub(crate) afar: Option<Afar>,
    pub(crate) standing: conversations_sealed::Standing,
    pub(crate) keys: BTreeMap<u64, [u8; 32]>,
}

impl PartialEq for RoomSeal {
    fn eq(&self, other: &RoomSeal) -> bool {
        let read = |seal: &RoomSeal| (seal.me, seal.standing);
        let across = |seal: &RoomSeal| (seal.there, seal.afar.clone());
        let same = self.channel == other.channel && read(self) == read(other);
        same && self.group == other.group
            && self.keys == other.keys
            && across(self) == across(other)
    }
}

impl RoomSeal {
    pub(crate) fn waiting(&self) -> bool {
        (self.group.is_some() || self.there) && !self.standing.joined
    }

    fn owes(&self) -> bool {
        let standing = self.standing;
        standing.joined && standing.owed && standing.may_commit
    }

    fn lost(&self) -> Option<Vec<u8>> {
        let lost = self.standing.lost && self.standing.may_commit;
        (self.group.as_ref().filter(|_| lost)).map(|group| group.group_id.clone())
    }
}

pub(crate) type Shared = Rc<RefCell<RoomSeal>>;

/// A direct room nothing was sealed in yet: whether it takes sealed posts alone, as chat rules, and
/// what sealing to someone of another network waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Direct {
    pub(crate) sealed_only: bool,
    pub(crate) afar: Option<Afar>,
}

#[derive(Default)]
pub(crate) struct Seals {
    pub(crate) rooms: BTreeMap<String, Shared>,
    // each room's seal revision, moved each time its seal is read again (`Given::seal`)
    pub(crate) moved: BTreeMap<String, u64>,
    pub(crate) read: BTreeMap<String, u64>,
    pub(crate) direct: BTreeMap<String, Direct>,
    pub(crate) tried: BTreeMap<String, Offered>,
    pub(crate) begun: BTreeSet<Vec<u8>>,
    pub(crate) following: BTreeMap<String, Task<()>>,
    // the one read out of a room no read follows: a newer one takes its place
    reading: BTreeMap<String, Task<()>>,
    pub(crate) keeping: Option<Task<()>>,
    // the rooms of more than two read and found unsealed
    pub(crate) unsealed: BTreeSet<String>,
    pub(crate) device: Entering,
    pub(crate) opened: Option<String>,
    pub(crate) slot: Slot,
}

pub(crate) struct Device {
    slot: Slot,
    me: u64,
    signer: Vec<u8>,
}

impl Device {
    pub(crate) fn me(&self) -> u64 {
        self.me
    }
}

/// How this device's last pass into its account ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Entering {
    #[default]
    Unread,
    Within,
    Waiting,
    Unsupported,
    Refused(String),
}

impl Entering {
    fn of(kept: &Result<bool, Error>) -> Entering {
        match kept {
            Ok(true) => Entering::Within,
            Ok(false) => Entering::Waiting,
            Err(refusal) if refusal.code == view::methods::refusal::UNKNOWN_REQUEST => {
                Entering::Unsupported
            }
            Err(refusal) => Entering::Refused(design::sentence(refusal)),
        }
    }

    fn enrolled(&self) -> bool {
        matches!(self, Entering::Within | Entering::Waiting)
    }

    fn refused(&self) -> Option<String> {
        match self {
            Entering::Unread | Entering::Within | Entering::Waiting => None,
            Entering::Unsupported => Some(words::CANT_SEAL_YET.to_owned()),
            Entering::Refused(why) => Some(words::not_in_the_account(why)),
        }
    }
}

/// The key packages a room's devices offered: which package each device's next group takes.
type Offered = Vec<(Vec<u8>, Vec<u8>)>;

#[derive(Clone, PartialEq)]
pub(crate) enum Read {
    Open {
        sealable: bool,
        peer_live: bool,
        offered: Offered,
        direct: Option<Direct>,
    },
    Sealed(RoomSeal),
}

/// What a post waits here for until its conversation can be sealed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Awaits {
    ThisDevice,
    TheirDevice,
    TheirNetwork(Afar),
}

impl Awaits {
    fn of(afar: Option<&Afar>) -> Awaits {
        afar.map_or(Awaits::TheirDevice, |afar| {
            Awaits::TheirNetwork(afar.clone())
        })
    }

    pub(crate) fn said(&self) -> String {
        match self {
            Awaits::ThisDevice => words::DEVICE_NOT_LIVE.to_owned(),
            Awaits::TheirDevice => words::PEER_CANT_SEAL.to_owned(),
            Awaits::TheirNetwork(afar) => words::waits_for(afar),
        }
    }
}

pub(crate) enum Unsealed {
    Held(Awaits),
    Said(String),
}

pub(crate) async fn keep_account(
    host: &Host,
    device: &Device,
    pressed: bool,
) -> Result<bool, Error> {
    let held = ready(host, &device.slot, device.me).await?;
    conversations_sealed::keep_account::<Rooms>(host, &held, &device.signer, pressed).await
}

async fn send_archives(host: &Host, slot: &Slot, me: u64) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::send_archives::<Rooms>(host, &held).await;
    Ok(())
}

pub(crate) fn mine(device: [u8; 32], wraps: &[WrapRow]) -> impl Iterator<Item = &WrapRow> {
    (wraps.iter()).filter(move |row| row.device == device && !row.unopenable)
}

pub(crate) fn open_row(
    keys: &BTreeMap<u64, [u8; 32]>,
    channel: &str,
    row: &SealedRow,
) -> Option<Vec<Block>> {
    let Principal::Account(author) = &row.author else {
        return None;
    };
    let key = keys.get(&row.epoch)?;
    let at = seal::BodyContext {
        channel_id: channel,
        message_id: &row.message_id,
        epoch: row.epoch,
        author: *author,
    };
    let plain = seal::open_body(key, &row.nonce, &at, &row.ct).ok()?;
    borsh::from_slice(&plain).ok()
}

fn said(refusal: Error) -> Option<String> {
    match refusal.code == view::methods::refusal::UNKNOWN_REQUEST {
        true => Some(words::CANT_SEAL_YET.to_owned()),
        false => design::failure(&Err(refusal)),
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

async fn people(host: &Host, readers: &[u64]) -> Result<bool, Error> {
    let accounts = readers.to_vec();
    let faces = host
        .query(identity_contract::ask::Faces { accounts })
        .await?;
    let mut faces = faces.into_iter().flatten().filter_map(|face| face.read());
    let program = faces.any(|face| matches!(face.kind, identity_contract::Kind::Program { .. }));
    Ok(!program)
}

/// Whether every one of a room is a person, this one among them on a device its account holds.
async fn seals_as_a_group(host: Host, slot: Slot, channel: String, me: u64) -> Result<bool, Error> {
    let held = ready(&host, &slot, me).await?;
    let targets = targets_of::<Mls>(&host, &[me], PEOPLE).await?;
    if !mine_live(&host, &held, &targets).await? {
        return Ok(false);
    }
    let seated = crate::queries::members(host.clone(), channel).await?;
    let seated = seated.iter().filter_map(|row| row.principal.account());
    let seated: Vec<u64> = seated.collect();
    if !seated.contains(&me) {
        return Ok(false);
    }
    people(&host, &seated).await
}

pub(crate) async fn sealed_only(host: &Host, channel: &str) -> Result<bool, Error> {
    let room = crate::place::resource(channel);
    let asked = chat_contract::ask::SealedOnly {
        kind: room.kind,
        id: room.id,
    };
    host.query(asked).await
}

async fn read_room(host: &Host, slot: &Slot, channel: &str, me: u64) -> Result<Read, Error> {
    let resource = crate::place::resource(channel);
    let sealing = conversations_contract::ask::Sealing {
        resources: vec![resource.clone()],
    };
    let group = conversations_sealed::group::<Rooms>(host, channel);
    let there = conversations_sealed::group_there::<Rooms>(host, channel);
    let read = futures::future::try_join3(group, there, host.query(sealing));
    let (group, there, sealing) = read.await?;
    let before_mls = (sealing.into_iter()).find(|(room, _)| *room == resource);
    if let (None, None, None) = (&group, &there, &before_mls) {
        return read_open(host, slot, channel, me).await;
    }
    let held = ready(host, slot, me).await?;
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
    let readers = Rooms::readers(host, channel).await?;
    let afar = conversations_sealed::peer::<Rooms>(host, &held, channel).await?;
    let standing =
        conversations_sealed::read::<Rooms>(host, &held, channel, group.as_ref(), &readers).await?;
    Ok(Read::Sealed(RoomSeal {
        slot: slot.clone(),
        channel: channel.to_owned(),
        me,
        group,
        there: there.is_some(),
        afar,
        standing,
        keys,
    }))
}

async fn read_open(host: &Host, slot: &Slot, channel: &str, me: u64) -> Result<Read, Error> {
    let is_direct = chat_contract::is_direct(channel);
    let is_sealed_only = is_direct && sealed_only(host, channel).await?;
    if !is_sealed_only {
        return Ok(Read::Open {
            sealable: false,
            peer_live: false,
            offered: Vec::new(),
            direct: is_direct.then_some(Direct {
                sealed_only: false,
                afar: None,
            }),
        });
    }
    let held = ready(host, slot, me).await?;
    let readers = Rooms::readers(host, channel).await?;
    let accounts = readers.accounts.unwrap_or_default();
    let ours: Vec<u64> = (accounts.iter().copied())
        .filter(|account| !chat_contract::is_foreign(*account))
        .collect();
    let targets = targets_of::<Mls>(host, &ours, PEOPLE).await?;
    let afar = conversations_sealed::peer::<Rooms>(host, &held, channel).await?;
    let peer_live = match &afar {
        Some(afar) => afar.keys == PeerKeys::Held,
        None => (accounts.iter())
            .filter(|account| **account != me)
            .all(|account| targets.get(account).is_some_and(|held| !held.is_empty())),
    };
    let mine = mine_live(host, &held, &targets).await?;
    let sealable = accounts.contains(&me) && mine && peer_live;
    let seals_as_it_opens = sealable && afar.is_none();
    let devices: Vec<Vec<u8>> = (targets.values().flatten())
        .filter(|_| seals_as_it_opens)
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
    Ok(Read::Open {
        sealable,
        peer_live,
        offered,
        direct: Some(Direct {
            sealed_only: true,
            afar,
        }),
    })
}

async fn seal_room(host: &Host, slot: &Slot, channel: &str, me: u64) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::seal_room::<Rooms>(host, &held, channel).await
}

pub(crate) async fn reach(
    host: &Host,
    slot: &Slot,
    channel: &str,
    me: u64,
    pressed: bool,
) -> Result<Option<Afar>, Error> {
    if !Rooms::between_networks(channel) {
        return Ok(None);
    }
    let held = ready(host, slot, me).await?;
    conversations_sealed::reach::<Rooms>(host, &held, channel, pressed).await
}

async fn is_sealed(host: &Host, channel: &str) -> Result<bool, Error> {
    if conversations_sealed::group::<Rooms>(host, channel)
        .await?
        .is_some()
    {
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
    let sealed = match read_room(host, slot, channel, me).await {
        Ok(Read::Sealed(seal)) => return Ok(Rc::new(RefCell::new(seal))),
        Ok(Read::Open {
            peer_live: false,
            direct,
            ..
        }) => {
            let afar = direct.and_then(|direct| direct.afar);
            return Err(Unsealed::Held(Awaits::of(afar.as_ref())));
        }
        Ok(Read::Open {
            sealable: false, ..
        }) => return Err(Unsealed::Held(Awaits::ThisDevice)),
        Ok(Read::Open { .. }) => seal_room(host, slot, channel, me).await,
        Err(refusal) => return Err(said(refusal)),
    };
    match read_room(host, slot, channel, me).await {
        Ok(Read::Sealed(seal)) => Ok(Rc::new(RefCell::new(seal))),
        Ok(Read::Open { .. }) => Err(match sealed {
            Err(refusal) => said(refusal),
            Ok(()) => Unsealed::Said(words::SEAL_PENDING.to_owned()),
        }),
        Err(refusal) => Err(said(refusal)),
    }
}

fn unsent(sent: Sent) -> Option<String> {
    match sent {
        Sent::Taken => None,
        Sent::Refused(refusal) | Sent::Unknown(refusal) => said(refusal),
    }
}

pub(crate) fn never_takes(op: &Op) -> Option<String> {
    let Op::Post { blocks, .. } = op else {
        return None;
    };
    let attached = |block: &Block| matches!(block, Block::Attachment(_));
    (blocks.iter().any(attached)).then(|| words::SEALED_NO_FILES.to_owned())
}

pub(crate) async fn post(host: &Host, seal: Shared, me: u64, op: Op) -> posting::Sent {
    let post = match op {
        Op::Post {
            at,
            message_id,
            blocks,
            in_timeline,
        } => conversations_sealed::Post {
            at,
            message_id,
            blocks,
            in_timeline,
        },
        op => {
            let sent = host
                .ask::<Submit<::conversations_contract::Contract>>(op)
                .await;
            return posting::Sent::of(design::failure(&sent));
        }
    };
    let (slot, channel, owed, unseated) = {
        let seal = seal.borrow();
        let owed = seal.standing.owed || !seal.standing.within;
        let unseated = Awaits::of(seal.afar.as_ref());
        (seal.slot.clone(), seal.channel.clone(), owed, unseated)
    };
    let posted = async {
        let held = ready(host, &slot, me).await?;
        conversations_sealed::post::<Rooms>(host, &held, &channel, owed, post).await
    }
    .await;
    match posted {
        Ok(Posted::Sent(sent)) => posting::Sent::of(unsent(sent)),
        Ok(Posted::Unseated) => posting::Sent::Held(unseated),
        Err(refusal) => posting::Sent::of(said(refusal)),
    }
}

pub(crate) fn header_line(chat: &Chat) -> Option<String> {
    let room = chat.room.as_ref()?;
    let refused = chat.seals.device.refused();
    if let Some(seal) = chat.seals.rooms.get(&room.id) {
        let waits = || refused.unwrap_or_else(|| words::SEAL_WAITS.to_owned());
        return seal.borrow().waiting().then(waits);
    }
    let me = chat.my_account()?;
    let names = chat.names();
    let peer = crate::names::direct_peer_of(names, me, &room.id)?;
    let direct = chat.seals.direct.get(&room.id);
    if direct.is_some_and(|direct| !direct.sealed_only) {
        return Some(words::not_sealed(&names.member(&peer)));
    }
    let afar = direct.and_then(|direct| direct.afar.as_ref());
    refused.or_else(|| words::sealing_with(afar?))
}

impl Chat {
    pub(crate) fn sealer(&self, channel: &str) -> Option<(Shared, u64)> {
        let seal = self.seals.rooms.get(channel)?.clone();
        let me = self.my_account()?;
        Some((seal, me))
    }

    pub(crate) fn sealable_group(&self, channel: &str) -> bool {
        let details = self.details.as_ref();
        let sealable = details.is_some_and(|details| details.sealable.ready() == Some(&true));
        sealable & self.seals.unsealed.contains(channel)
    }

    /// Only the open details offer to seal a room, so only they ask who sits in it for that.
    pub(crate) fn settle_sealable(&mut self, cx: &mut Context<Self>) {
        let id = self.room_id();
        let info = self.info(&id);
        let is_members_only = info.is_some_and(|info| info.channel.members_only());
        let details = self.details.as_ref();
        let unread = details.is_some_and(|details| details.sealable.is_idle());
        if unread & is_members_only & self.seals.unsealed.contains(&id) {
            self.read_sealable(cx);
        }
    }

    fn read_sealable(&mut self, cx: &mut Context<Self>) {
        let (Some(me), true) = (self.my_account(), self.details.is_some()) else {
            return;
        };
        let (slot, id) = (self.seals.slot.clone(), self.room_id());
        cx.reread_then(
            self,
            |chat| &mut chat.details.get_or_insert_default().sealable,
            |_, reading| seals_as_a_group(reading.host(), slot, id, me),
            Self::read_sealable,
            |chat, cx| {
                let sealable = chat.details.as_ref().map(|details| &details.sealable);
                if let Some(refusal) = sealable.and_then(|sealable| sealable.failed()) {
                    cx.log_refused("whether the room can be sealed", refusal);
                }
            },
        );
    }

    pub(crate) fn seal_group(&mut self, cx: &mut Context<Self>) {
        let id = self.room_id();
        if self.seals.unsealed.remove(&id) {
            self.seal_conversation(id, cx);
        }
    }

    pub(crate) fn sealed(&self, channel: &str) -> bool {
        self.seals.rooms.contains_key(channel)
    }

    pub(crate) fn direct(&self, channel: &str) -> Option<(u64, Option<bool>)> {
        let me = self.my_account()?;
        let read = self.seals.direct.get(channel);
        let sealed_only = read.map(|direct| direct.sealed_only);
        crate::names::direct_of_mine(me, channel).then_some((me, sealed_only))
    }

    fn read_waiting_seals(&mut self, cx: &mut Context<Self>) {
        let rooms: Vec<String> = self.frames.posts.keys().cloned().collect();
        for id in rooms {
            self.follow_seal(id, cx);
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

    pub(crate) fn device(&self) -> Option<Device> {
        Some(Device {
            slot: self.seals.slot.clone(),
            me: self.my_account()?,
            signer: self.signer()?,
        })
    }

    pub(crate) fn follow_device(&mut self, cx: &mut Context<Self>) {
        self.seals.device = Entering::Unread;
        self.seals.keeping = None;
        let Some(Device { slot, me, .. }) = self.device() else {
            return;
        };
        self.seals.keeping = Some(cx.keep(
            move |_, reading| {
                let (host, slot) = (reading.host(), slot.clone());
                async move {
                    let held = ready(&host, &slot, me).await?;
                    conversations_sealed::kept_by::<Rooms>(&host, &held).await
                }
            },
            move |chat, by, cx| match by {
                Ok(_) => chat.keep_device(false, cx),
                Err(refusal) => chat.device_kept(me, Err(refusal), cx),
            },
        ));
    }

    fn enter_opened(&mut self, cx: &mut Context<Self>) {
        if matches!(self.seals.device, Entering::Unread | Entering::Unsupported) {
            return;
        }
        let opened = self.seals.opened.as_ref();
        let Some(seal) = opened.and_then(|id| self.seals.rooms.get(id)) else {
            return;
        };
        let within = seal.borrow().standing.within;
        self.seals.opened = None;
        if !within {
            self.keep_device(true, cx);
        }
    }

    pub(crate) fn device_kept(
        &mut self,
        me: u64,
        kept: Result<bool, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.my_account() != Some(me) {
            return;
        }
        let entering = Entering::of(&kept);
        if let (Err(refusal), Entering::Refused(_)) = (&kept, &entering) {
            cx.log_refused("device key", refusal);
        }
        let just_enrolled = !self.seals.device.enrolled() && entering.enrolled();
        let just_within = self.seals.device != entering && entering == Entering::Within;
        self.seals.device = entering;
        if just_enrolled {
            self.seals.tried.clear();
            self.read_waiting_seals(cx);
        }
        if just_within {
            self.take_up_waiting(cx);
        }
        self.enter_opened(cx);
        self.read_unjoined_seals(cx);
        cx.notify();
    }

    fn keep_device(&mut self, pressed: bool, cx: &mut Context<Self>) {
        let Some(device) = self.device() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let kept = keep_account(&host, &device, pressed).await;
            let _ = this.update(cx, |chat, cx| chat.device_kept(device.me, kept, cx));
        })
        .detach();
    }

    pub(crate) fn read_seal(&mut self, id: String, cx: &mut Context<Self>) {
        if self.seal_followed(&id) {
            return self.follow_seal(id, cx);
        }
        let Some(me) = self.my_account() else {
            return;
        };
        let (host, slot, room) = (cx.host(), self.seals.slot.clone(), id.clone());
        let room_read = id.clone();
        let read = async move { read_room(&host, &slot, &room, me).await };
        let reading = cx.land(read, move |chat, read, cx| {
            chat.seal_read(room_read, read, cx)
        });
        self.seals.reading.insert(id, reading);
    }

    // A post held for a room left before it was: the room's seal is followed until the post goes.
    pub(crate) fn await_seal(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.seals.following.contains_key(&id) {
            self.read_seal(id, cx);
        }
    }

    // The next reader holds other keys: nothing the last one's opened, tried or read stands.
    pub(crate) fn seals_replaced(&mut self) {
        let last = std::mem::take(&mut self.seals);
        self.seals.slot = last.slot;
        self.seals.moved = last.moved;
        self.seals.read = last.read;
        self.seals.opened = last.opened;
    }

    fn seal_followed(&self, id: &str) -> bool {
        self.room.as_ref().is_some_and(|room| room.id == id) || self.frames.posts.contains_key(id)
    }

    pub(crate) fn let_go_of_seals(&mut self) {
        let mut followed = std::mem::take(&mut self.seals.following);
        followed.retain(|id, _| self.seal_followed(id));
        self.seals.following = followed;
    }

    fn follow_seal(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let slot = self.seals.slot.clone();
        let (room, landing) = (id.clone(), id.clone());
        let following = cx.keep(
            move |_, reading| {
                let (host, slot, room) = (reading.host(), slot.clone(), room.clone());
                async move { read_room(&host, &slot, &room, me).await }
            },
            move |chat, read, cx| chat.seal_read(landing.clone(), read, cx),
        );
        self.seals.reading.remove(&id);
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
        *self.seals.read.entry(id.clone()).or_default() += 1;
        match read {
            Ok(Read::Open {
                sealable,
                offered,
                direct,
                ..
            }) => {
                self.seals.rooms.remove(&id);
                self.seal_landed(&id, false, cx);
                let Some(direct) = direct else {
                    self.seals.unsealed.insert(id);
                    return cx.notify();
                };
                let as_a_post_goes = direct.afar.is_some() || !direct.sealed_only;
                self.seals.direct.insert(id.clone(), direct);
                if as_a_post_goes {
                    self.send_waiting(&id, cx);
                } else if sealable {
                    self.seal_offered(id, offered, cx);
                }
            }
            Ok(Read::Sealed(seal)) => {
                self.seals.unsealed.remove(&id);
                let (owes, lost) = (seal.owes(), seal.lost());
                self.seals
                    .rooms
                    .insert(id.clone(), Rc::new(RefCell::new(seal)));
                self.seal_landed(&id, true, cx);
                self.enter_opened(cx);
                if owes {
                    self.commit_owed(id, cx);
                } else if lost.is_some_and(|ended| self.seals.begun.insert(ended)) {
                    self.start_again(id, cx);
                }
            }
            Err(refusal) => {
                cx.log_refused("sealing", &refusal);
                self.seal_unread(&id, cx);
            }
        }
        cx.notify();
    }

    fn seal_offered(&mut self, id: String, offered: Offered, cx: &mut Context<Self>) {
        let tried = self.seals.tried.insert(id.clone(), offered.clone());
        if tried != Some(offered) {
            self.seal_conversation(id, cx);
        }
    }

    fn commit_owed(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let committed = match ready(&host, &slot, me).await {
                Ok(held) => conversations_sealed::commit::<Rooms>(&host, &held, &id).await,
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

    fn start_again(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(seal) = self.seals.rooms.get(&id) else {
            return;
        };
        let (Some(ended), Some(me)) = (seal.borrow().group.clone(), self.my_account()) else {
            return;
        };
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let started = match ready(&host, &slot, me).await {
                Ok(held) => conversations_sealed::restart::<Rooms>(&host, &held, &id, &ended).await,
                Err(refusal) => Err(refusal),
            };
            let _ = this.update(cx, |chat, cx| {
                if let Err(refusal) = started {
                    cx.log_refused("sealing", &refusal);
                }
                chat.read_seal(id, cx);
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

pub(crate) type Shown = (u64, Option<Vec<Block>>);

pub(crate) async fn kept(
    host: &Host,
    slot: &Slot,
    channel: &str,
    me: u64,
    seqs: &[u64],
) -> Result<BTreeMap<u64, Vec<Block>>, Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::kept_posts::<Rooms>(host, &held, channel, seqs).await
}

pub(crate) async fn shown(
    host: &Host,
    seal: &Shared,
    seqs: &[u64],
) -> Result<(Vec<Shown>, bool), Error> {
    let (slot, channel, me, keys, reads_all) = {
        let seal = seal.borrow();
        let held = (seal.slot.clone(), seal.channel.clone(), seal.me);
        (
            held.0,
            held.1,
            held.2,
            seal.keys.clone(),
            seal.standing.joined && seal.standing.reads_all,
        )
    };
    let held = ready(host, &slot, me).await?;
    let opened = conversations_sealed::open_posts::<Rooms>(host, &held, &channel, seqs).await?;
    let closed = |opened: &conversations_sealed::Opened| {
        !matches!(opened, conversations_sealed::Opened::Blocks(_))
    };
    let unopened: Vec<u64> = (opened.iter())
        .filter(|(_, opened)| closed(opened))
        .map(|(seq, _)| *seq)
        .collect();
    let old = match unopened.is_empty() {
        true => Vec::new(),
        false => {
            let asked = conversations_contract::ask::Sealed {
                resource: crate::place::resource(&channel),
                seqs: unopened,
            };
            host.query(asked).await.unwrap_or_else(|refusal| {
                host.log(format!(
                    "sealed messages: {channel}'s from before MLS are not read: {refusal:?}"
                ));
                Vec::new()
            })
        }
    };
    let mut behind = false;
    let shown = opened.into_iter().map(|(seq, opened)| {
        let before_mls = old.iter().find(|row| row.seq == seq);
        match (opened, before_mls) {
            (conversations_sealed::Opened::Blocks(blocks), _) => (seq, Some(blocks)),
            (_, Some(row)) => (seq, open_row(&keys, &channel, row)),
            (conversations_sealed::Opened::Later, None) => {
                behind |= reads_all;
                (seq, None)
            }
            (conversations_sealed::Opened::Unopenable, None) => (seq, None),
        }
    });
    Ok((shown.collect(), behind))
}

#[cfg(test)]
mod tests;
