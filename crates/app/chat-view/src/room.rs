//! The open room: opening it (on a message a link names), its roster, the thread beside it, and
//! what the channel list says the reader has read. Its messages are conversations-view's.
use crate::ChannelInfo;
use chat_contract::{Principal, ask};
use view::Standing;
use view::prelude::*;

use crate::queries;
use crate::settle::Moved;
use crate::{Chat, Room};

impl Chat {
    pub(crate) fn fits_content(&self) -> bool {
        let Some(room) = &self.room else {
            return false;
        };
        let shown = !(self.inbox_open && self.inbox.is_some());
        let framed_part = self.framed && crate::place::is_part(&room.id);
        shown && (framed_part || self.inline)
    }

    /// A room the reader chose: opened here, and only here. Named to the
    /// host as a link, its route would reach another chat window too.
    pub(crate) fn choose(&mut self, id: String, cx: &mut Context<Self>) {
        self.publish_at_press(cx);
        self.create = None;
        self.search_clear();
        self.open(id, cx);
    }

    pub(crate) fn open(&mut self, id: String, cx: &mut Context<Self>) {
        self.open_at(id, 0, cx);
    }

    /// The room at its live tail (`land` 0) or on the message a link names, where
    /// conversations-view lands.
    pub(crate) fn open_at(&mut self, id: String, land: u64, cx: &mut Context<Self>) {
        self.enter(id, land, cx);
        self.settle(Moved::PLACE, cx);
    }

    pub(crate) fn restore(
        &mut self,
        id: String,
        landing: Option<u64>,
        thread: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        self.enter(id, landing.unwrap_or_default(), cx);
        if let Some(room) = &mut self.room {
            room.landing = landing;
            room.landing_untaken = room.landing_untaken.filter(|_| landing.is_some());
            room.puts_beside(thread, None);
        }
        self.details = None;
        self.settle(Moved::PLACE, cx);
    }

    fn enter(&mut self, id: String, land: u64, cx: &mut Context<Self>) {
        self.inbox_open = false;
        let same = self.room.as_ref().is_some_and(|room| room.id == id);
        if !same {
            self.reads.boundary = 0;
            self.reads.entering = self.reads.visible;
            self.details = None;
            self.room = Some(Room {
                id: id.clone(),
                _peer: self.follow_peer(&id, cx),
                ..Room::default()
            });
            self.seals.opened = Some(id.clone());
            self.let_go_of_seals();
            self.read_place_title(&id, cx);
            self.read_room(cx);
            self.read_active(cx);
        }
        let reader = self.my_account();
        let room = self.room.get_or_insert_default();
        room.reader = reader;
        if land > 0 {
            room.filter = None;
            room.puts_beside(None, None);
            room.landing = Some(land);
            room.landing_untaken = Some(land);
        }
        cx.notify();
    }

    pub(crate) fn thread_beside(&self) -> Option<u64> {
        let room = self.room.as_ref()?;
        room.thread.filter(|_| !self.threads_below())
    }

    pub(crate) fn open_thread_beside(
        &mut self,
        id: String,
        root: u64,
        landing: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        room.puts_beside(Some(root), landing);
        self.details = None;
        self.settle(Moved::PLACE, cx);
        cx.notify();
    }

    pub(crate) fn landing_taken(
        &mut self,
        landed: conversations_contract::frame::Landed,
        cx: &mut Context<Self>,
    ) {
        let id = crate::frame::place_of(&landed.at);
        let thread = landed.at.thread();
        let inline = self.inline;
        let room = self.room.as_mut().filter(|room| room.id == id);
        let Some(room) = room.filter(|_| !inline) else {
            return;
        };
        let stands = thread.is_none() || thread == room.thread;
        let untaken = match thread {
            Some(_) => &mut room.thread_landing_untaken,
            None => &mut room.landing_untaken,
        };
        let taken = stands && *untaken == Some(landed.seq);
        if taken {
            *untaken = None;
            cx.notify();
        }
    }

    pub(crate) fn close_thread_beside(&mut self, cx: &mut Context<Self>) {
        if let Some(room) = &mut self.room {
            room.puts_beside(None, None);
        }
        self.visits.replaces();
        self.settle(Moved::PLACE, cx);
        cx.notify();
    }

    pub(crate) fn deliveries_moved(&mut self, cx: &mut Context<Self>) {
        self.deliveries_revised += 1;
        let revised = self.deliveries_revised;
        if let Some(room) = self.room.as_mut() {
            room.notes = revised;
        }
        cx.notify();
    }

    pub(crate) fn read_room(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.room.as_ref().map(|room| room.id.clone()) else {
            return;
        };
        self.read_members(cx);
        self.read_seal(id, cx);
    }

    pub(crate) fn read_members(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let id = room.id.clone();
        cx.reread(
            self,
            |chat| &mut room_of(chat).members,
            move |_, reading| queries::members(reading.host(), id),
            Self::read_members,
        );
    }

    pub(crate) fn read_channels(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |chat| &mut chat.channels,
            |chat, reading| queries::channels(reading.host(), chat.me()),
            Self::read_channels,
            Self::channels_landed,
        );
    }

    fn channels_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refusal) = self.channels.refused().or(self.channels.failed()) {
            cx.log_refused("the channel list", refusal);
        }
        if self.reading_active.is_none() {
            self.read_active(cx);
        }
        self.rooms_moved(cx);
        self.settle_filter(cx);
        self.rooms_moved(cx);
        self.settle(Moved::CHANNELS, cx);
    }

    fn follow_peer(&self, id: &str, cx: &mut Context<Self>) -> Option<Standing> {
        if !crate::place::is_room(id) {
            return None;
        }
        let asked = ask::Peer {
            channel_id: id.to_owned(),
        };
        let id = id.to_owned();
        Some(cx.watch(asked, move |chat, peer, cx| match peer {
            Ok(peer) => chat.peer_known(&id, peer.is_some(), cx),
            Err(refusal) => cx.log_refused("the room's other network", &refusal),
        }))
    }

    fn peer_known(&mut self, id: &str, linked: bool, cx: &mut Context<Self>) {
        let room = self.room.as_mut().filter(|room| room.id == id);
        let Some(room) = room.filter(|room| room.linked != linked) else {
            return;
        };
        room.linked = linked;
        if linked {
            return self.deliveries_moved(cx);
        }
        room.notes = 0;
        let waiting = std::mem::take(&mut room.sent_on).waiting();
        for asked in waiting {
            asked.answer(self, Vec::new(), cx);
        }
        cx.notify();
    }

    pub(crate) fn room_id(&self) -> String {
        self.room
            .as_ref()
            .map(|room| room.id.clone())
            .unwrap_or_default()
    }

    pub(crate) fn info(&self, id: &str) -> Option<&ChannelInfo> {
        let mut listed = self.channels.ready().into_iter().flatten();
        (listed.find(|info| info.channel.id == id)).or_else(|| self.named.get(id))
    }

    /// The window's title: the open room as its header names it, `#name`
    /// for a channel, the peer for a direct room; empty while the name is
    /// still out, never the room's id. Sent when it changes.
    pub(crate) fn settle_title(&mut self, cx: &mut Context<Self>) {
        let title = (self.room.as_ref())
            .and_then(|room| {
                let name = self.info(&room.id).map(|info| info.channel.name.as_str());
                crate::names::room_title(self.names.ready(), self.my_account(), &room.id, name)
            })
            .unwrap_or_default();
        if self.title.as_deref() != Some(title.as_str()) {
            cx.host().notify::<HostTitle>(title.clone());
            self.title = Some(title);
        }
    }

    pub(crate) fn room_info(&self) -> Option<&ChannelInfo> {
        self.info(&self.room.as_ref()?.id)
    }

    /// The open room's members, as the roster names them.
    pub(crate) fn roster(&self) -> Vec<(Principal, String)> {
        let (Some(names), Some(members)) = (
            self.names.ready(),
            self.room.as_ref().and_then(|room| room.members.ready()),
        ) else {
            return Vec::new();
        };
        members
            .iter()
            .filter(|row| names.listed(&row.principal))
            .map(|row| (row.principal.clone(), names.member(&row.principal)))
            .collect()
    }
}

impl Room {
    fn puts_beside(&mut self, thread: Option<u64>, landing: Option<u64>) {
        self.thread = thread;
        self.thread_landing_untaken = landing;
    }
}

pub(crate) fn room_of(chat: &mut Chat) -> &mut Room {
    chat.room.get_or_insert_default()
}
