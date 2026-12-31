//! A direct room of the reader's with an agent, encrypted: how the agent stands there
//! (`chat_sealed::talk`), with whose the computers are that may answer, what was said opened, the key a
//! post waits for, and what the reader presses there: asking the agent again and clearing its notes.
use std::collections::BTreeSet;

use chat_sealed::{Awaits, talk};
use conversation::frame;
use conversations_sealed::frame::{HeardKey, NextPost};
use encryption_role::device::Keys;
use futures::future::{try_join, try_join_all};
use sealed_talk_trait::act::{AskAgain, ClearNotes};
use sealed_words::feed::{Begun, Key};
use view::prelude::*;

use crate::frame::{answer, place_of};
use crate::member::Slot;
use crate::sealing::{Read, said};
use crate::state::Press;
use crate::{Chat, posting, words};

/// A computer by its key, and whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Computer {
    pub(crate) node: Vec<u8>,
    pub(crate) owner: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Talk {
    pub(crate) stands: talk::Talk,
    pub(crate) computers: Vec<Computer>,
    pub(crate) has_words: bool,
}

impl Talk {
    /// Whether everybody reads what was said so far, and the next message is the first that is encrypted.
    pub(crate) fn begins_with_the_next_message(&self) -> bool {
        self.has_words & self.stands.since.is_none()
    }
}

/// What a room stands at, and, where it is one with an agent that answers what is encrypted, how that one
/// stands there.
pub(crate) type Stood = (Read, Option<Talk>);

async fn computer(host: &Host, node: &[u8]) -> Result<Computer, Error> {
    let key = node.to_vec();
    let listed = host.query(halo_role::ask::Node { key: key.clone() });
    let owner = listed.await?.and_then(|listed| listed.owner);
    Ok(Computer { node: key, owner })
}

async fn read(host: &Host, room: &str, me: u64) -> Result<Option<Talk>, Error> {
    let Some(stands) = talk::read(host, &Keys(host.clone()), room, me).await? else {
        return Ok(None);
    };
    let computers = stands.computers.iter().map(|node| computer(host, node));
    let resources = vec![crate::place::resource(room)];
    let heads = host.query(crate::rooms::spoken_in(resources));
    let (computers, heads) = try_join(try_join_all(computers), heads).await?;
    Ok(Some(Talk {
        stands,
        computers,
        has_words: !heads.items.is_empty(),
    }))
}

pub(crate) async fn stood(host: Host, slot: Slot, room: String, me: u64) -> Result<Stood, Error> {
    let stands = chat_sealed::read_room(&host, &slot, &room, me).await?;
    let is_unsealed = match &stands {
        Read::Open { direct, .. } => direct.as_ref().is_some_and(|direct| !direct.sealed_only),
        Read::Sealed(_) => false,
    };
    let talk = match is_unsealed {
        true => read(&host, &room, me).await?,
        false => None,
    };
    Ok((stands, talk))
}

impl Chat {
    /// How the agent of the open room stands, where what is said there next is encrypted.
    pub(crate) fn talk(&self) -> Option<&Talk> {
        self.seals.talks.get(&self.room.as_ref()?.id)
    }

    /// How the next post of a direct room of this account's leaves, as far as it was read.
    pub(crate) fn next_post(&self, id: &str) -> NextPost {
        let read = self.direct(id).map(|(_, sealed_only)| sealed_only);
        let is_unread = read == Some(None) && !self.sealed(id);
        match self.seals.talks.get(id).filter(|_| read.is_some()) {
            Some(talk) => NextPost::ToAnAgent {
                agent: talk.stands.agent,
            },
            None if is_unread => NextPost::Unread,
            None => NextPost::AsItStands,
        }
    }

    /// Has the open room's conversation ask again how its next post leaves, once that is another than it was.
    pub(crate) fn settle_next_post(&mut self) {
        let Some(id) = self.room.as_ref().map(|room| room.id.clone()) else {
            return;
        };
        let next = self.next_post(&id);
        let was = self.seals.next.insert(id.clone(), next);
        if was.is_some_and(|was| was != next) {
            *self.seals.moved.entry(id).or_default() += 1;
        }
    }

    /// The first read of such a room opens what waited for one. What comes after moves nothing that was
    /// opened: whatever is said there, its conversation asks for.
    pub(crate) fn talk_read(&mut self, id: String, talk: Talk, cx: &mut Context<Self>) {
        self.wait_to_open(&id, &talk.stands.missing, cx);
        let is_first = self.seals.talks.insert(id.clone(), talk).is_none();
        if is_first {
            self.seal_landed(&id, true, cx);
        }
        cx.notify();
    }

    /// Whether this device lacks a key that something in the room is under.
    pub(crate) fn lacks_a_key(&self, id: &str) -> bool {
        self.seals.keys.lacks(&crate::place::resource(id))
    }

    fn wait_to_open(&mut self, id: &str, lacked: &BTreeSet<u32>, cx: &mut Context<Self>) {
        let (thing, room) = (crate::place::resource(id), id.to_owned());
        let again = move |chat: &mut Self, cx: &mut Context<Self>| {
            *chat.seals.moved.entry(room.clone()).or_default() += 1;
            chat.read_seal(room.clone(), cx);
            cx.notify();
        };
        self.await_keys(&thing, lacked, again, cx);
    }

    /// Whether what is encrypted in a room opens by a key of the room's own: one with an agent, as its
    /// face says where the room was not read yet.
    pub(crate) fn opens_by_its_key(&self, id: &str) -> bool {
        let peer =
            (self.my_account()).and_then(|me| crate::names::direct_peer_of(self.names(), me, id));
        let is_an_agents = peer.is_some_and(|peer| crate::names::agent(self.names(), &peer));
        self.seals.talks.contains_key(id) || is_an_agents
    }

    /// Whether how the agent of the open room stands there was read, or will not be.
    pub(crate) fn is_talk_read(&self) -> bool {
        let is_an_agents = self.dm_peer().is_some_and(|(_, is_agent)| is_agent);
        let was_read = self.seal_reads(&self.room_id()) > 0;
        !is_an_agents | was_read | self.talk().is_some()
    }

    pub(crate) fn open_talk(
        &mut self,
        ask: u64,
        id: String,
        seqs: Vec<u64>,
        cx: &mut Context<Self>,
    ) {
        let (host, room, asked) = (cx.host(), id.clone(), seqs.clone());
        let whose = self.whose.clone();
        let shown = async move {
            let keys = Keys(host.clone());
            talk::shown(&host, &keys, &room, &asked).await
        };
        cx.land(shown, move |chat, shown, cx| {
            if chat.whose != whose {
                return chat.open_asked(ask, id, seqs, cx);
            }
            let opened = match shown {
                Ok(None) if !chat.seals.talks.contains_key(&id) => {
                    return chat.open_kept(ask, id, seqs, cx);
                }
                Ok(None) => crate::frame::unopened(&seqs),
                Ok(Some((rows, lacked))) => {
                    chat.wait_to_open(&id, &lacked, cx);
                    crate::frame::opened(rows)
                }
                Err(refusal) => {
                    cx.log_refused("what was said with the agent", &refusal);
                    crate::frame::unopened(&seqs)
                }
            };
            answer(cx.host(), ask, frame::encode(&opened), cx);
        })
        .detach();
    }

    /// Answers the key that an answer being written is heard by, or none where it does not open here.
    pub(crate) fn key_asked(&mut self, ask: u64, heard: HeardKey, cx: &mut Context<Self>) {
        let (keys, room) = (Keys(cx.host()), place_of(&heard.at));
        let opened = async move {
            let begun = frame::decode::<Begun>(&heard.begun);
            let unread = || view::host::malformed(as_is!("no answer begins so").to_owned());
            talk::heard_by(&keys, &room, begun.ok_or_else(unread)?).await
        };
        cx.land(opened, move |_, opened: Result<Key, Error>, cx| {
            if let Err(refusal) = &opened {
                cx.log_refused("the key of an answer being written", refusal);
            }
            answer(cx.host(), ask, frame::encode(&opened.ok()), cx);
        })
        .detach();
    }

    /// Sends what waits in the room once it has a key after `after`, which chat has made where nobody
    /// did yet.
    fn await_key(
        &mut self,
        id: String,
        (after, is_made): (Option<u32>, bool),
        cx: &mut Context<Self>,
    ) {
        let make = match is_made {
            true => None,
            false => self.op_to_open(&id),
        };
        let (host, thing) = (cx.host().unfelt(), crate::place::resource(&id));
        let came = async move {
            posting::open_dm(&host, make).await?;
            let came = Keys(host).wait_for_next(&thing, after).await;
            came.map(|_| ())
                .map_err(|why| said(why.into()).unwrap_or_default())
        };
        let room = id.clone();
        let waiting = cx.hear(came, move |chat, came: Result<(), String>, cx| {
            chat.seals.awaited.remove(&room);
            match came {
                Ok(()) => chat.send_waiting(&room, cx),
                Err(why) => chat.refuse_waiting(&room, why, cx),
            }
        });
        self.seals.awaited.insert(id, waiting);
    }

    /// Follows what the posts held for a room wait for, until they go.
    pub(crate) fn await_what_holds(&mut self, id: String, cx: &mut Context<Self>) {
        match self.frames.awaits(&id) {
            Some(&Awaits::Key { after, is_made }) => self.await_key(id, (after, is_made), cx),
            _ => self.await_seal(id, cx),
        }
    }

    pub(crate) fn ask_the_agent_again(&mut self, cx: &mut Context<Self>) {
        let id = self.room_id();
        let resource = crate::place::resource(&id);
        let from = (id, Press::AskAgain);
        let op = AskAgain { resource };
        self.submit_from(Some(from), op, words::ASKED_AGAIN, |_, _| {}, cx);
    }

    pub(crate) fn clear_notes(&mut self, cx: &mut Context<Self>) {
        let id = self.room_id();
        let resource = crate::place::resource(&id);
        let from = (id, Press::ClearNotes);
        let op = ClearNotes { resource };
        self.submit_from(Some(from), op, words::NOTES_CLEARED, |_, _| {}, cx);
    }
}
