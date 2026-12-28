//! What a room stands at on this device: its group, who reads it, what this device owes it, and for a
//! direct room nothing was sealed in yet, what sealing it waits for.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use conversations_contract::Group;
use conversations_sealed::{Afar, Client, PeerKeys, Sealed};
use error::Error;
use identity_contract::DeviceKind;
use mls_keys::{Keys, Store};
use mls_view::{Device, Program, mine_live, ready, targets_of};

use crate::{Holder, Rooms, Slot, opening, sealed_only, seated};

const PEOPLE: &[DeviceKind] = &[DeviceKind::Person];

/// A sealed room as this device reads it; `keys` open what was posted before MLS.
#[derive(Clone, Debug)]
pub struct RoomSeal<S: Holder> {
    pub slot: Slot<S>,
    pub channel: String,
    pub me: u64,
    pub group: Option<Group>,
    pub there: bool,
    pub afar: Option<Afar>,
    pub standing: conversations_sealed::Standing,
    pub keys: BTreeMap<u64, [u8; 32]>,
}

pub type Shared<S> = Rc<RefCell<RoomSeal<S>>>;

impl<S: Holder> PartialEq for RoomSeal<S> {
    fn eq(&self, other: &RoomSeal<S>) -> bool {
        let read = |seal: &RoomSeal<S>| (seal.me, seal.standing);
        let across = |seal: &RoomSeal<S>| (seal.there, seal.afar.clone());
        let same = self.channel == other.channel && read(self) == read(other);
        same && self.group == other.group
            && self.keys == other.keys
            && across(self) == across(other)
    }
}

impl<S: Holder> RoomSeal<S> {
    /// The room is sealed and this device is not in its group.
    pub fn waiting(&self) -> bool {
        (self.group.is_some() || self.there) && !self.standing.joined
    }

    /// The group lacks someone or something this device may commit.
    pub fn owes(&self) -> bool {
        let standing = self.standing;
        standing.joined && standing.owed && standing.may_commit
    }

    /// The group no device can enter any more, which this one may begin again.
    pub fn lost(&self) -> Option<&Group> {
        let lost = self.standing.lost && self.standing.may_commit;
        self.group.as_ref().filter(|_| lost)
    }
}

/// A direct room nothing was sealed in yet: whether it takes sealed posts alone, as chat rules, and
/// what sealing to someone of another network waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Direct {
    pub sealed_only: bool,
    pub afar: Option<Afar>,
}

/// The key packages a room's devices offered: which package each device's next group takes.
pub type Offered = Vec<(Vec<u8>, Vec<u8>)>;

/// A room read: unsealed still, or sealed.
#[derive(Clone, PartialEq)]
pub enum Read<S: Holder> {
    Open {
        sealable: bool,
        peer_live: bool,
        offered: Offered,
        direct: Option<Direct>,
    },
    Sealed(RoomSeal<S>),
}

/// Keeps this device in its account's device group; whether it is within.
pub async fn enter<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    signer: &[u8],
    pressed: bool,
) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::keep_account::<Rooms<S>>(host, &held, signer, pressed).await
}

pub async fn send_archives<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::send_archives::<Rooms<S>>(host, &held).await;
    Ok(())
}

pub async fn seal_room<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::seal_room::<Rooms<S>>(host, &held, channel).await
}

/// Commits what the room's group owes (`RoomSeal::owes`); whether a commit landed.
pub async fn commit<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::commit::<Rooms<S>>(host, &held, channel).await
}

/// Begins the room's group again in place of the one no device can enter (`RoomSeal::lost`).
pub async fn restart<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
    ended: &Group,
) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::restart::<Rooms<S>>(host, &held, channel, ended).await
}

async fn people<H: Device>(host: &H, readers: &[u64]) -> Result<bool, Error> {
    let accounts = readers.to_vec();
    let faces = host
        .query(identity_contract::ask::Faces { accounts })
        .await?;
    let mut faces = faces.into_iter().flatten().filter_map(|face| face.read());
    let program = faces.any(|face| matches!(face.kind, identity_contract::Kind::Program { .. }));
    Ok(!program)
}

/// Whether every one of a room is a person, this one among them on a device its account holds.
pub async fn seals_as_a_group<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
) -> Result<bool, Error> {
    let held = ready(host, slot, me).await?;
    let targets = targets_of::<Sealed<Rooms<S>>>(host, &[me], PEOPLE).await?;
    if !mine_live(host, &held, &targets).await? {
        return Ok(false);
    }
    let seated = seated(host, channel).await?;
    if !seated.contains(&me) {
        return Ok(false);
    }
    people(host, &seated).await
}

pub async fn is_sealed<S: Holder>(host: &S::Host, channel: &str) -> Result<bool, Error> {
    let group = conversations_sealed::group::<Rooms<S>>(host, channel).await?;
    if group.is_some() {
        return Ok(true);
    }
    let room = Rooms::<S>::resource(channel);
    let sealing = conversations_contract::ask::Sealing {
        resources: vec![room.clone()],
    };
    let sealing = host.query(sealing).await?;
    Ok(sealing.iter().any(|(sealed, _)| *sealed == room))
}

pub async fn read_room<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
) -> Result<Read<S>, Error> {
    let resource = Rooms::<S>::resource(channel);
    let sealing = conversations_contract::ask::Sealing {
        resources: vec![resource.clone()],
    };
    let group = conversations_sealed::group::<Rooms<S>>(host, channel);
    let there = conversations_sealed::group_there::<Rooms<S>>(host, channel);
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
                    resource,
                    devices: vec![device],
                })
                .await?;
            let mut opened = BTreeMap::new();
            for row in opening::mine(device, &wraps) {
                let (wrapped, at) = (row.wrapped.clone(), channel.to_owned());
                if let Some(key) = keys.unwrap(wrapped, at, row.epoch).await? {
                    opened.insert(row.epoch, key);
                }
            }
            opened
        }
        None => BTreeMap::new(),
    };
    let readers = Rooms::<S>::readers(host, channel).await?;
    let afar = conversations_sealed::peer::<Rooms<S>>(host, &held, channel).await?;
    let standing =
        conversations_sealed::read::<Rooms<S>>(host, &held, channel, group.as_ref(), &readers)
            .await?;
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

/// A room read with what this device owed it paid first, for a client that reads once and leaves.
pub async fn settled<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
) -> Result<Read<S>, Error> {
    let read = read_room(host, slot, channel, me).await?;
    let Read::Sealed(seal) = &read else {
        return Ok(read);
    };
    let paid = match (seal.owes(), seal.lost()) {
        (true, _) => commit(host, slot, channel, me).await,
        (false, Some(ended)) => restart(host, slot, channel, me, ended).await.map(|()| true),
        (false, None) => Ok(false),
    };
    match paid {
        Ok(true) => read_room(host, slot, channel, me).await,
        Ok(false) => Ok(read),
        Err(refusal) => {
            host.log(&format!("sealed rooms: {channel}: {}", refusal.message));
            Ok(read)
        }
    }
}

async fn read_open<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
) -> Result<Read<S>, Error> {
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
    let readers = Rooms::<S>::readers(host, channel).await?;
    let accounts = readers.accounts.unwrap_or_default();
    let ours: Vec<u64> = (accounts.iter().copied())
        .filter(|account| !chat_contract::is_foreign(*account))
        .collect();
    let targets = targets_of::<Sealed<Rooms<S>>>(host, &ours, PEOPLE).await?;
    let afar = conversations_sealed::peer::<Rooms<S>>(host, &held, channel).await?;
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
        false => <Sealed<Rooms<S>> as Program>::key_packages(host, devices)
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
