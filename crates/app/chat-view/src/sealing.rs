//! Sealed rooms on this device, DMs and members-only groups: when this device enters its account, what
//! the room shows of its seal, and the seal read, committed and begun again as chat-sealed says.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat_sealed::{Beside, Direct, Ended, RoomSeal};
pub(crate) use conversations_sealed::Entering;
use conversations_sealed::Lost;
use conversations_sealed::frame::NextPost;
use identity_role::{Known, Nature};
use mls_view::ready;
use view::prelude::*;

use crate::Chat;
use crate::keys_awaited::KeysAwaited;
use crate::member::{InApp, Rooms, Slot};
use crate::talk::{Stood, Talk, stood};
use crate::words;

pub(crate) type Shared = chat_sealed::Shared<InApp>;
pub(crate) type Read = chat_sealed::Read<InApp>;

#[derive(Default)]
pub(crate) struct Seals {
    pub(crate) rooms: BTreeMap<String, Shared>,
    // each room's seal revision, moved each time its seal is read again (`Given::seal`)
    pub(crate) moved: BTreeMap<String, u64>,
    pub(crate) read: BTreeMap<String, u64>,
    pub(crate) direct: BTreeMap<String, Direct>,
    // the direct rooms with an agent that answers there what is encrypted (`talk.rs`)
    pub(crate) talks: BTreeMap<String, Talk>,
    // the keys of those rooms that something shown is under and this device lacks
    pub(crate) keys: KeysAwaited,
    // how the next post of each direct room leaves, as its conversation was last told
    pub(crate) next: BTreeMap<String, NextPost>,
    // the rooms whose posts wait for a key to go under
    pub(crate) awaited: BTreeMap<String, Task<()>>,
    pub(crate) begun: BTreeSet<Vec<u8>>,
    pub(crate) following: BTreeMap<String, Task<()>>,
    // the one read out of a room no read follows: a newer one takes its place
    reading: BTreeMap<String, Task<()>>,
    // what stands beside each room's posts, read once those open and followed as the room is
    beside: BTreeMap<String, Task<()>>,
    pub(crate) keeping: Option<Task<()>>,
    // the rooms of more than two read and found unsealed
    pub(crate) unsealed: BTreeSet<String>,
    pub(crate) device: Entering,
    pub(crate) opened: Option<String>,
    // the room its reader opened and this device reads not yet: that press starts its group again once,
    // where the account's own seat is lost
    pub(crate) pressed: Option<String>,
    pub(crate) slid: design::Slid,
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

fn refused(device: &Entering) -> Option<String> {
    match device {
        Entering::Unread | Entering::Within | Entering::Waiting | Entering::Taken => None,
        Entering::Unsupported => Some(words::CANT_SEAL_YET.to_owned()),
        Entering::Refused(why) => Some(words::not_in_the_account(why)),
    }
}

pub(crate) async fn keep_account(
    host: &Host,
    device: &Device,
    pressed: bool,
) -> Result<Ended, Error> {
    let Device { slot, me, signer } = device;
    chat_sealed::enter(host, slot, *me, signer, pressed).await
}

pub(crate) fn said(refusal: Error) -> Option<String> {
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

impl Seals {
    /// Whether the room's group is started again now: of itself once where no seat in it stands, and
    /// once for its reader's opening where the account's own does.
    fn starts_again(&mut self, id: &str, seal: &RoomSeal<InApp>) -> bool {
        let is_taken = waits_for_a_press(seal);
        let is_pressed = self.pressed.as_deref() == Some(id);
        let uses_the_press = is_pressed && (is_taken || seal.standing.joined);
        if uses_the_press {
            self.pressed = None;
        }
        let ended = seal.lost(Lost::NoSeat).map(|group| group.group_id.clone());
        let starts_by_itself = ended.is_some_and(|ended| self.begun.insert(ended));
        starts_by_itself || (is_pressed && is_taken)
    }
}

/// Whether the room's group starts again at its reader's press alone, from a device in its account.
fn waits_for_a_press(seal: &RoomSeal<InApp>) -> bool {
    seal.standing.within && seal.lost(Lost::OwnSeat).is_some()
}

pub(crate) fn header_line(chat: &Chat) -> Option<String> {
    let room = chat.room.as_ref()?;
    let refused = refused(&chat.seals.device);
    if let Some(seal) = chat.seals.rooms.get(&room.id) {
        let seal = seal.borrow();
        let is_taken = chat.seals.device == Entering::Taken || waits_for_a_press(&seal);
        let closed = match is_taken {
            true => Some(words::SEAL_TAKEN),
            false => seal.beside.is_some().then_some(words::SEAL_WAITS),
        };
        let says = refused.or_else(|| closed.map(|closed| closed.to_owned()));
        return says.filter(|_| seal.waiting());
    }
    let me = chat.my_account()?;
    let names = chat.names();
    let peer = crate::names::direct_peer_of(names, me, &room.id)?;
    if let Some(talk) = chat.talk() {
        let line = match chat.lacks_a_key(&room.id) {
            true if talk.stands.stopped.is_none() => words::KEY_NOT_HERE,
            false if talk.begins_with_the_next_message() => words::NEXT_IS_SEALED,
            _ => return None,
        };
        return Some(line.to_owned());
    }
    let direct = chat.seals.direct.get(&room.id);
    if direct.is_some_and(|direct| !direct.sealed_only) {
        let nature = names.face(&peer).and_then(Known::nature);
        return Some(match nature {
            Some(Nature::Agent { .. }) => words::not_sealed(&names.member(&peer)),
            _ => words::NOT_ENCRYPTED.to_owned(),
        });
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
            |_, reading| {
                let host = reading.host();
                async move { chat_sealed::seals_as_a_group(&host, &slot, &id, me).await }
            },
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

    /// Whether the room was read as one that takes posts unsealed; one not read yet says nothing of that.
    pub(crate) fn read_open(&self, channel: &str) -> bool {
        let direct = self.seals.direct.get(channel);
        self.seals.unsealed.contains(channel) || direct.is_some_and(|direct| !direct.sealed_only)
    }

    pub(crate) fn direct(&self, channel: &str) -> Option<(u64, Option<bool>)> {
        let me = self.my_account()?;
        let read = self.seals.direct.get(channel);
        let sealed_only = read.map(|direct| direct.sealed_only);
        crate::names::direct_of_mine(me, channel).then_some((me, sealed_only))
    }

    fn read_waiting_seals(&mut self, cx: &mut Context<Self>) {
        for id in self.frames.holding() {
            self.follow_seal(id, cx);
        }
    }

    /// Reads the rooms again that may open now that this account's devices moved on: those this
    /// device is not in, and the one in view, whose older posts may have been closed to it.
    fn read_closed_seals(&mut self, cx: &mut Context<Self>) {
        let closed: Vec<String> = (self.seals.rooms.iter())
            .filter(|(id, seal)| seal.borrow().waiting() || self.seal_followed(id))
            .map(|(id, _)| id.clone())
            .collect();
        for id in closed {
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
        kept: Result<Ended, Error>,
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
            self.read_waiting_seals(cx);
        }
        if just_within {
            self.take_up_waiting(cx);
        }
        self.enter_opened(cx);
        self.read_closed_seals(cx);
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
        let read = stood(host, slot, room, me);
        let reading = cx.land(read, move |chat, read, cx| {
            chat.room_stands(room_read, read, cx)
        });
        self.seals.reading.insert(id, reading);
    }

    // A post held for a room left before it was: the room's seal is followed until the post goes.
    pub(crate) fn await_seal(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.seals.following.contains_key(&id) {
            self.read_seal(id, cx);
        }
    }

    pub(crate) fn seals_replaced(&mut self) {
        let last = std::mem::take(&mut self.seals);
        self.seals.slot = last.slot;
        self.seals.moved = last.moved;
        self.seals.next = last.next;
        self.seals.read = last.read;
        self.seals.opened = last.opened;
        self.seals.pressed = last.pressed;
    }

    fn seal_followed(&self, id: &str) -> bool {
        self.room.as_ref().is_some_and(|room| room.id == id) || self.frames.holds(id)
    }

    pub(crate) fn let_go_of_seals(&mut self) {
        let followed = std::mem::take(&mut self.seals.following);
        for (id, following) in followed {
            match self.seal_followed(&id) {
                true => {
                    self.seals.following.insert(id, following);
                }
                false => {
                    self.seals.beside.remove(&id);
                }
            }
        }
    }

    fn follow_seal(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let slot = self.seals.slot.clone();
        let (room, landing) = (id.clone(), id.clone());
        let following = cx.keep(
            move |_, reading| stood(reading.host(), slot.clone(), room.clone(), me),
            move |chat, read, cx| chat.room_stands(landing.clone(), read, cx),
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
            let sent = chat_sealed::send_archives(&host, &slot, me).await;
            let _ = this.update(cx, |_, cx| {
                if let Err(refusal) = &sent {
                    cx.log_refused("archive", refusal);
                }
            });
        })
        .detach();
    }

    fn room_stands(&mut self, id: String, stood: Result<Stood, Error>, cx: &mut Context<Self>) {
        match stood {
            Ok((read, Some(talk))) => {
                if let Read::Open {
                    direct: Some(direct),
                    ..
                } = read
                {
                    self.seals.direct.insert(id.clone(), direct);
                }
                self.talk_read(id, talk, cx);
            }
            Ok((read, None)) => {
                self.seals.talks.remove(&id);
                self.seal_read(id, Ok(read), cx);
            }
            Err(refusal) => self.seal_read(id, Err(refusal), cx),
        }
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
                sealable, direct, ..
            }) => {
                self.seals.rooms.remove(&id);
                self.seals.beside.remove(&id);
                self.seal_landed(&id, false, cx);
                let Some(direct) = direct else {
                    self.seals.unsealed.insert(id.clone());
                    self.send_waiting(&id, cx);
                    return cx.notify();
                };
                let may_go = sealable || direct.afar.is_some() || !direct.sealed_only;
                self.seals.direct.insert(id.clone(), direct);
                if may_go {
                    self.send_waiting(&id, cx);
                }
            }
            Ok(Read::Sealed(mut seal)) => {
                self.seals.unsealed.remove(&id);
                let last = self.seals.rooms.get(&id);
                seal.beside = last.and_then(|last| last.borrow().beside.clone());
                self.seals
                    .rooms
                    .insert(id.clone(), Rc::new(RefCell::new(seal)));
                self.seal_landed(&id, true, cx);
                self.enter_opened(cx);
                self.read_beside(id, cx);
            }
            Err(refusal) => {
                cx.log_refused("sealing", &refusal);
                self.seal_unread(&id, cx);
                self.refuse_unread(&id, refusal, cx);
            }
        }
        cx.notify();
    }

    fn read_beside(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(seal) = self.seals.rooms.get(&id) else {
            return;
        };
        let (seal, landing) = (seal.borrow().clone(), id.clone());
        let read = move |host: Host| {
            let seal = seal.clone();
            async move { chat_sealed::beside(&host, &seal).await }
        };
        let landed = move |chat: &mut Self, beside, cx: &mut Context<Self>| {
            chat.beside_read(landing.clone(), beside, cx);
        };
        let reading = match self.seal_followed(&id) {
            true => cx.keep(move |_, reading| read(reading.host()), landed),
            false => cx.land(read(cx.host()), landed),
        };
        self.seals.beside.insert(id, reading);
    }

    fn beside_read(&mut self, id: String, read: Result<Beside, Error>, cx: &mut Context<Self>) {
        let beside = match read {
            Ok(beside) => beside,
            Err(refusal) => return cx.log_refused("sealing", &refusal),
        };
        let Some(seal) = self.seals.rooms.get(&id).cloned() else {
            return;
        };
        let afar = beside.afar.clone();
        let last = seal.borrow_mut().beside.replace(beside);
        let their_keys_moved = last.and_then(|last| last.afar) != afar;
        if their_keys_moved {
            *self.seals.read.entry(id.clone()).or_default() += 1;
            self.send_waiting(&id, cx);
        }
        let starts_again = self.seals.starts_again(&id, &seal.borrow());
        if seal.borrow().owes() {
            self.commit_owed(id, cx);
        } else if starts_again {
            self.start_again(id, cx);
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
            let committed = chat_sealed::commit(&host, &slot, &id, me).await;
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
            let started = chat_sealed::restart(&host, &slot, &id, me, &ended).await;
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
            let sealed = chat_sealed::seal_room(&host, &slot, &id, me).await;
            let failed = match sealed {
                Ok(()) => None,
                Err(refusal) => match chat_sealed::is_sealed::<InApp>(&host, &id).await {
                    Ok(true) => None,
                    Ok(false) | Err(_) => said(refusal),
                },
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

#[cfg(test)]
mod tests;
