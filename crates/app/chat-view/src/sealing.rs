//! Sealed rooms on this device, DMs and members-only groups: which rooms seal and when, this device's
//! chat entry, and what the room shows of its seal, over conversations-sealed's groups and posts; a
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
use mls_view::{is_live, mine_live, publish, ready, targets_of};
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
    pub(crate) starting: bool,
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

    pub(crate) fn restarts(&self) -> bool {
        self.waiting() && self.standing.within && self.standing.may_commit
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
    conversations_sealed::keep_account::<Rooms>(host, &held, pressed).await
}

pub(crate) async fn publish_entry(host: &Host, device: &Device) -> Result<(), Error> {
    if device.published == Some(true) {
        return Ok(());
    }
    let held = ready(host, &device.slot, device.me).await?;
    let _publishing = held.local.entry.lock().await;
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
    let readers = <Rooms as conversations_sealed::Client>::readers(host, channel).await?;
    let accounts = readers.accounts.clone().unwrap_or_default();
    let targets = targets_of::<Mls>(host, &accounts, PEOPLE).await?;
    let group = conversations_sealed::group::<Rooms>(host, channel).await?;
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
        let all_people = match readers.accounts {
            Some(accounts) => people(host, &accounts, known_people).await?,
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
    let standing = match &group {
        Some(group) => read_group(host, &held, channel, group, &readers).await?,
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
        starting: false,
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
    if let Some(seal) = chat.seals.rooms.get(&room.id) {
        let seal = seal.borrow();
        let line = match seal.waiting() {
            true => conversations_sealed::waited_for::<Rooms>(seal.standing.within),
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
        let within = seal.borrow().standing.within;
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
                let (owes, lost) = (seal.owes(), seal.lost());
                self.seals
                    .rooms
                    .insert(id.clone(), Rc::new(RefCell::new(seal)));
                self.seal_landed(&id, true, cx);
                self.enter_opened(cx);
                if owes {
                    self.commit_owed(id, cx);
                } else if lost.is_some_and(|ended| self.seals.begun.insert(ended)) {
                    self.start_again(id, false, cx);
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

    pub(crate) fn start_again(&mut self, id: String, pressed: bool, cx: &mut Context<Self>) {
        let Some(seal) = self.seals.rooms.get(&id) else {
            return;
        };
        let (Some(ended), Some(me)) = (seal.borrow().group.clone(), self.my_account()) else {
            return;
        };
        if std::mem::replace(&mut seal.borrow_mut().starting, true) {
            return;
        }
        cx.notify();
        let slot = self.seals.slot.clone();
        cx.spawn(async move |this, cx| {
            let host = cx.host();
            let started = match ready(&host, &slot, me).await {
                Ok(held) => conversations_sealed::restart::<Rooms>(&host, &held, &id, &ended).await,
                Err(refusal) => Err(refusal),
            };
            let _ = this.update(cx, |chat, cx| {
                if let Some(seal) = chat.seals.rooms.get(&id) {
                    seal.borrow_mut().starting = false;
                }
                if let Err(refusal) = started {
                    cx.log_refused("sealing", &refusal);
                    if pressed {
                        chat.notice = said(refusal).unwrap_or_default();
                        cx.notify();
                    }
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

pub(crate) enum Shown {
    Blocks(u64, Vec<Block>),
    Later(u64),
    Unopenable(u64),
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
            host.query(asked).await?
        }
    };
    let mut behind = false;
    let shown = opened.into_iter().map(|(seq, opened)| {
        let before_mls = old.iter().find(|row| row.seq == seq);
        match (opened, before_mls) {
            (conversations_sealed::Opened::Blocks(blocks), _) => Shown::Blocks(seq, blocks),
            (_, Some(row)) => match open_row(&keys, &channel, row) {
                Opened::Blocks(blocks) => Shown::Blocks(seq, blocks),
                Opened::NoKey => Shown::Later(seq),
                Opened::Unopenable => Shown::Unopenable(seq),
            },
            (conversations_sealed::Opened::Later, None) => {
                behind |= joined;
                Shown::Later(seq)
            }
            (conversations_sealed::Opened::Unopenable, None) => Shown::Unopenable(seq),
        }
    });
    Ok((shown.collect(), behind))
}

#[cfg(test)]
mod tests;
