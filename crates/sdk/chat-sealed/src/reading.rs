//! What a room stands at on this device: its group and how this device stands in it, what the group
//! owes, and for a direct room nothing was sealed in yet, what sealing it waits for.
use std::cell::RefCell;
use std::rc::Rc;

use conversations_contract::Group;
use conversations_sealed::{Afar, Client, Dues, Ended, Lost, PeerKeys, Sealed, Standing};
use error::Error;
use futures::future::{try_join, try_join_all};
use identity_contract::DeviceKind;
use identity_role::{Kind, ask::Get};
use mls_keys::Store;
use mls_view::{Device, mine_live, ready, targets_of};

use crate::{Holder, Rooms, Slot, sealed_only, seated};

const PEOPLE: &[DeviceKind] = &[DeviceKind::Person];

/// What a sealed room's posts open without: what its group owes, and in a direct room between two
/// networks how far the other one's keys are, which a post held there waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beside {
    pub dues: Dues,
    pub afar: Option<Afar>,
}

/// A sealed room as this device reads it: its posts open once it is read, and `beside` is what
/// [`beside`] last found, none where that was not read yet.
#[derive(Clone, Debug)]
pub struct RoomSeal<S: Holder> {
    pub slot: Slot<S>,
    pub channel: String,
    pub me: u64,
    pub group: Option<Group>,
    pub there: bool,
    pub standing: Standing,
    pub beside: Option<Beside>,
}

pub type Shared<S> = Rc<RefCell<RoomSeal<S>>>;

impl<S: Holder> PartialEq for RoomSeal<S> {
    fn eq(&self, other: &RoomSeal<S>) -> bool {
        let read = |seal: &RoomSeal<S>| (seal.me, seal.there, seal.standing);
        let same = self.channel == other.channel && read(self) == read(other);
        same && self.group == other.group && self.beside == other.beside
    }
}

impl<S: Holder> RoomSeal<S> {
    /// The room is sealed and this device is not in its group.
    pub fn waiting(&self) -> bool {
        (self.group.is_some() || self.there) && !self.standing.joined
    }

    pub fn dues(&self) -> Option<Dues> {
        self.beside.as_ref().map(|beside| beside.dues)
    }

    /// The group lacks someone or something this device may commit.
    pub fn owes(&self) -> bool {
        let may_be_paid = |dues: Dues| dues.owed && dues.may_commit;
        self.standing.joined && self.dues().is_some_and(may_be_paid)
    }

    /// The group no device can enter any more, which this one may begin again: of itself where no
    /// seat stands in it, and at its person's press where the account's own does ([`Lost`]).
    pub fn lost(&self, how: Lost) -> Option<&Group> {
        let is_lost = |dues: Dues| dues.lost == Some(how) && dues.may_commit;
        (self.group.as_ref()).filter(|_| self.dues().is_some_and(is_lost))
    }
}

/// A direct room nothing was sealed in yet: whether it takes sealed posts alone, as chat rules, and
/// what sealing to someone of another network waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Direct {
    pub sealed_only: bool,
    pub afar: Option<Afar>,
}

/// A room read: unsealed still, or sealed.
#[derive(Clone, PartialEq)]
pub enum Read<S: Holder> {
    Open {
        sealable: bool,
        peer_live: bool,
        direct: Option<Direct>,
    },
    Sealed(RoomSeal<S>),
}

/// Keeps this device in its account's device group.
pub async fn enter<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    signer: &[u8],
    pressed: bool,
) -> Result<Ended, Error> {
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
    let accounts = readers.iter().map(|&number| host.query(Get { number }));
    let accounts = try_join_all(accounts).await?;
    let mut accounts = accounts.into_iter().flatten();
    Ok(!accounts.any(|account| matches!(account.kind(), Kind::Program { .. })))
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

/// Reads a room on, in one round to the node where nothing but posts came since. What takes more, and
/// no post waits for to open, is [`beside`].
pub async fn read_room<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
) -> Result<Read<S>, Error> {
    let held = ready(host, slot, me).await?;
    let resource = Rooms::<S>::resource(channel);
    let sealing = conversations_contract::ask::Sealing {
        resources: vec![resource.clone()],
    };
    let read = conversations_sealed::read::<Rooms<S>>(host, &held, channel);
    let (read, sealing) = try_join(read, host.query(sealing)).await?;
    let has_a_group = read.group.is_some() || read.there;
    let sealed_before_mls = sealing.iter().any(|(room, _)| *room == resource);
    if !has_a_group && !sealed_before_mls {
        return read_open(host, slot, channel, me).await;
    }
    Ok(Read::Sealed(RoomSeal {
        slot: slot.clone(),
        channel: channel.to_owned(),
        me,
        group: read.group,
        there: read.there,
        standing: read.standing,
        beside: None,
    }))
}

/// Reads what stands beside the posts of a room read by [`read_room`].
pub async fn beside<S: Holder>(host: &S::Host, seal: &RoomSeal<S>) -> Result<Beside, Error> {
    let held = ready(host, &seal.slot, seal.me).await?;
    let (channel, joined) = (&seal.channel, seal.standing.joined);
    let dues = async {
        match &seal.group {
            Some(group) => {
                conversations_sealed::dues::<Rooms<S>>(host, &held, channel, group, joined).await
            }
            None => Ok(Dues::default()),
        }
    };
    let afar = conversations_sealed::peer::<Rooms<S>>(host, &held, channel);
    let (dues, afar) = try_join(dues, afar).await?;
    Ok(Beside { dues, afar })
}

/// A room read with what this device owed it paid first, for a client that reads once and leaves.
/// Reading presses nothing, so a group lost over the account's own seat is left as it is.
pub async fn settled<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    channel: &str,
    me: u64,
) -> Result<Read<S>, Error> {
    let mut read = read_room(host, slot, channel, me).await?;
    let Read::Sealed(seal) = &mut read else {
        return Ok(read);
    };
    seal.beside = Some(beside(host, seal).await?);
    let paid = match (seal.owes(), seal.lost(Lost::NoSeat)) {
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
    Ok(Read::Open {
        sealable,
        peer_live,
        direct: Some(Direct {
            sealed_only: true,
            afar,
        }),
    })
}
