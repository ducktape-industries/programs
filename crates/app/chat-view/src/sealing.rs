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
use conversations_sealed::{Readers, Sent};
use mls_view::mls_keys::Keys;
use mls_view::{mine_live, ready, targets_of};
use view::prelude::*;

use crate::Chat;
use crate::member::{Held, Mls, Rooms, Slot};
use crate::words;

const PEOPLE: &[identity_contract::DeviceKind] = &[identity_contract::DeviceKind::Person];

#[derive(Clone, Debug)]
pub(crate) struct RoomSeal {
    pub(crate) slot: Slot,
    pub(crate) channel: String,
    pub(crate) me: u64,
    pub(crate) group: Option<Group>,
    pub(crate) standing: conversations_sealed::Standing,
    pub(crate) keys: BTreeMap<u64, [u8; 32]>,
}

impl PartialEq for RoomSeal {
    fn eq(&self, other: &RoomSeal) -> bool {
        let read = |seal: &RoomSeal| (seal.me, seal.standing);
        let same = self.channel == other.channel && read(self) == read(other);
        same && self.group == other.group && self.keys == other.keys
    }
}

impl RoomSeal {
    pub(crate) fn waiting(&self) -> bool {
        self.group.is_some() && !self.standing.joined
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

#[derive(Default)]
pub(crate) struct Seals {
    pub(crate) rooms: BTreeMap<String, Shared>,
    // each room's seal revision, moved each time its seal is read again (`Given::seal`)
    pub(crate) moved: BTreeMap<String, u64>,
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
    },
    Sealed(RoomSeal),
}

pub(crate) enum Unsealed {
    Held(&'static str),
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

async fn people(host: &Host, readers: &[u64], known: Option<bool>) -> Result<bool, Error> {
    if let Some(people) = known {
        return Ok(people);
    }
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
    people(&host, &seated, None).await
}

async fn read_unsealed(
    host: &Host,
    held: &Held,
    channel: &str,
    me: u64,
    known_people: Option<bool>,
) -> Result<Read, Error> {
    let Some((low, high)) = chat_contract::dm_peers(channel) else {
        return Ok(Read::Open {
            sealable: false,
            peer_live: false,
            offered: Vec::new(),
        });
    };
    let accounts = [low, high];
    let targets = targets_of::<Mls>(host, &accounts, PEOPLE).await?;
    let peer_live = (accounts.iter())
        .filter(|account| **account != me)
        .all(|account| targets.get(account).is_some_and(|held| !held.is_empty()));
    let all_people = people(host, &accounts, known_people).await?;
    let mine = mine_live(host, held, &targets).await?;
    let sealable = all_people & accounts.contains(&me) & mine & peer_live;
    let devices: Vec<Vec<u8>> = (targets.values().flatten())
        .filter(|_| sealable)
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
    })
}

async fn read_room(
    host: &Host,
    slot: &Slot,
    channel: &str,
    me: u64,
    known_people: Option<bool>,
) -> Result<Read, Error> {
    let held = ready(host, slot, me).await?;
    let resource = crate::place::resource(channel);
    let sealing = conversations_contract::ask::Sealing {
        resources: vec![resource.clone()],
    };
    let group = conversations_sealed::group::<Rooms>(host, channel);
    let (group, sealing) = futures::future::try_join(group, host.query(sealing)).await?;
    let before_mls = (sealing.into_iter()).find(|(room, _)| *room == resource);
    if let (None, None) = (&group, &before_mls) {
        return read_unsealed(host, &held, channel, me, known_people).await;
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
    let standing = match &group {
        Some(group) => {
            let readers = <Rooms as conversations_sealed::Client>::readers(host, channel).await?;
            read_group(host, &held, channel, group, &readers).await?
        }
        None => conversations_sealed::Standing {
            within: conversations_sealed::emulation::<Rooms>(&held).is_some(),
            ..Default::default()
        },
    };
    Ok(Read::Sealed(RoomSeal {
        slot: slot.clone(),
        channel: channel.to_owned(),
        me,
        group,
        standing,
        keys,
    }))
}

async fn read_group(
    host: &Host,
    held: &Held,
    channel: &str,
    group: &Group,
    readers: &Readers,
) -> Result<conversations_sealed::Standing, Error> {
    conversations_sealed::read::<Rooms>(host, held, channel, group, readers).await
}

async fn seal_room(host: &Host, slot: &Slot, channel: &str, me: u64) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::seal_room::<Rooms>(host, &held, channel).await
}

pub(crate) async fn person(host: &Host, peer: u64, known: Option<bool>) -> Result<bool, Error> {
    people(host, &[peer], known).await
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

fn unsent(sent: Sent) -> Option<String> {
    match sent {
        Sent::Taken => None,
        Sent::Refused(refusal) | Sent::Unknown(refusal) => said(refusal),
    }
}

pub(crate) async fn post(host: &Host, seal: Shared, me: u64, op: Op) -> Option<String> {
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
            return design::failure(
                &host
                    .ask::<Submit<::conversations_contract::Contract>>(op)
                    .await,
            );
        }
    };
    let attached = |block: &Block| matches!(block, Block::Attachment(_));
    if post.blocks.iter().any(attached) {
        return Some(words::SEALED_NO_FILES.to_owned());
    }
    let (slot, channel, owed) = {
        let seal = seal.borrow();
        let owed = seal.standing.owed || !seal.standing.within;
        (seal.slot.clone(), seal.channel.clone(), owed)
    };
    let posted = async {
        let held = ready(host, &slot, me).await?;
        conversations_sealed::post::<Rooms>(host, &held, &channel, owed, post).await
    }
    .await;
    match posted {
        Ok(sent) => unsent(sent),
        Err(refusal) => said(refusal),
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
    let peer = crate::names::dm_peer_of(me, &room.id)?;
    let names = chat.names();
    let peer = Principal::Account(peer);
    let program = matches!(names.kind(&peer), Some(chat_contract::Kind::Program { .. }));
    match program {
        true => Some(words::not_sealed(&names.member(&peer))),
        false => refused,
    }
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

    fn peer_kind(&self, peer: u64) -> Option<bool> {
        let kind = self.names().kind(&Principal::Account(peer))?;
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
        self.seals.device = entering;
        if just_enrolled {
            self.seals.tried.clear();
            self.read_waiting_seals(cx);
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
        let room_read = id.clone();
        let read = async move { read_room(&host, &slot, &room, me, known_people).await };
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
        match read {
            Ok(Read::Open {
                sealable, offered, ..
            }) => {
                self.seals.rooms.remove(&id);
                let direct = chat_contract::dm_peers(&id).is_some();
                if !direct {
                    self.seals.unsealed.insert(id.clone());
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
    let (slot, channel, me, keys, joined) = {
        let seal = seal.borrow();
        let held = (seal.slot.clone(), seal.channel.clone(), seal.me);
        (
            held.0,
            held.1,
            held.2,
            seal.keys.clone(),
            seal.standing.joined,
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
                behind |= joined;
                (seq, None)
            }
            (conversations_sealed::Opened::Unopenable, None) => (seq, None),
        }
    });
    Ok((shown.collect(), behind))
}

#[cfg(test)]
mod tests;
