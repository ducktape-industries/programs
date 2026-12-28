//! The open room: opening it (on a message a link names), its roster, the thread beside it, and
//! what the channel list says the reader has read. Its messages are conversations-view's.
use crate::ChannelInfo;
use chat_contract::ask;
use view::Standing;
use view::prelude::*;

use crate::queries;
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
        let here = self.room.as_ref().is_some_and(|room| room.id == id);
        let landing = (land > 0).then(|| land.to_string());
        self.visit.opens(here, landing.as_deref());
        self.enter(id, land, cx);
    }

    pub(crate) fn stand_at(&mut self, id: String, thread: Option<u64>, cx: &mut Context<Self>) {
        self.enter(id, 0, cx);
        if let Some(room) = &mut self.room {
            room.landing = None;
            room.landing_untaken = None;
            room.puts_beside(thread, None);
            room.stands_whole = false;
        }
        self.details = None;
    }

    pub(crate) fn uncover_the_room(&mut self) {
        if let Some(room) = &mut self.room {
            room.puts_beside(None, None);
        }
        self.details = None;
    }

    pub(crate) fn enter(&mut self, id: String, land: u64, cx: &mut Context<Self>) {
        self.inbox_open = false;
        self.rooms_board.is_open = false;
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
        }
        let reader = self.my_account();
        let room = self.room.get_or_insert_default();
        room.reader = reader;
        if land > 0 {
            room.filter = None;
            room.landing = Some(land);
            room.landing_untaken = Some(land);
            room.thread_named = None;
        }
        cx.notify();
    }

    pub(crate) fn thread_beside(&self, cx: &App) -> Option<u64> {
        let room = self.room.as_ref()?;
        room.thread.filter(|_| !self.threads_below(cx))
    }

    pub(crate) fn open_thread_beside(
        &mut self,
        id: String,
        root: u64,
        landing: Option<u64>,
        root_row: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let stands_with_the_details = self.lists_topics(cx);
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        room.puts_beside(Some(root), landing);
        room.thread_root = root_row;
        if !stands_with_the_details {
            self.details = None;
        }
        cx.notify();
    }

    /// A link that names the thread its message is in shows that thread from the first drawing, where
    /// threads open beside the room. One that does not is led there once the room has found the message.
    pub(crate) fn open_the_thread_named(&mut self, root: u64, seq: u64, cx: &mut Context<Self>) {
        let is_beside = !self.threads_below(cx);
        let room = self.room.as_ref().filter(|_| is_beside);
        let Some(id) = room.map(|room| room.id.clone()) else {
            return;
        };
        let reply = (seq != root).then_some(seq);
        self.open_thread_beside(id, root, reply, Vec::new(), cx);
        if let Some(room) = &mut self.room {
            room.thread_named = Some(root);
        }
    }

    pub(crate) fn landing_led_to_a_thread(
        &mut self,
        id: String,
        root: u64,
        reply: Option<u64>,
        root_row: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let landing = Some(reply.unwrap_or(root));
        let room = self.room.as_mut().filter(|room| room.id == id);
        let Some(room) = room.filter(|room| room.landing_untaken == landing) else {
            return;
        };
        room.landing_untaken = None;
        if room.thread_named.take() == Some(root) {
            cx.notify();
            return;
        }
        self.visits.replaces();
        self.open_thread_beside(id, root, reply, root_row, cx);
    }

    pub(crate) fn reader_opened_a_page_of_the_room(&mut self) {
        self.visit.reader_moved_on();
        if let Some(room) = &mut self.room {
            room.landing_untaken = None;
        }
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
        if !taken {
            return;
        }
        *untaken = None;
        if thread.is_none() {
            room.puts_beside(None, None);
            if cx.touch() {
                self.details = None;
            }
            self.visits.replaces();
        }
        cx.notify();
    }

    pub(crate) fn close_thread_beside(&mut self, cx: &mut Context<Self>) {
        if let Some(room) = &mut self.room {
            room.puts_beside(None, None);
        }
        self.visits.replaces();
        cx.notify();
    }

    /// The pane of the thread a press opened has the keys at once, before its frame can give them to
    /// the reply field: left in the room, what is typed meanwhile would act on its messages.
    pub(crate) fn thread_takes_the_keys(
        &mut self,
        root: u64,
        to_write: bool,
        window: &mut Window,
        cx: &App,
    ) {
        if self.thread_beside(cx) != Some(root) {
            return;
        }
        if to_write {
            self.write_at(Some(root));
        }
        if !window.touch() {
            window.focus(crate::ui::side::THREAD_PANE);
        }
    }

    pub(crate) fn write_at(&mut self, thread: Option<u64>) {
        let Some(room) = &mut self.room else { return };
        self.presses_to_write += 1;
        room.to_write = Some(conversations_contract::frame::ToWrite {
            press: self.presses_to_write,
            at: crate::place::in_thread(&room.id, thread),
        });
    }

    pub(crate) fn deliveries_moved(&mut self, cx: &mut Context<Self>) {
        self.deliveries_revised += 1;
        let revised = self.deliveries_revised;
        if let Some(room) = self.room.as_mut() {
            room.accessories = revised;
        }
        cx.notify();
    }

    pub(crate) fn read_room(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.room.as_ref().map(|room| room.id.clone()) else {
            return;
        };
        self.read_seal(id, cx);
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
        self.rooms_moved(cx);
        if let Some(refusal) = self.channels.refused().or(self.channels.failed()) {
            cx.log_refused("the channel list", refusal);
        }
        self.settle_rooms_named(cx);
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
        room.accessories = 0;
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
    /// still out, never the room's id.
    pub(crate) fn settle_title(&mut self, cx: &mut Context<Self>) {
        let title = (self.room.as_ref())
            .and_then(|room| {
                let name = self.info(&room.id).map(|info| info.channel.name.as_str());
                crate::names::room_title(self.names(), self.my_account(), &room.id, name)
            })
            .unwrap_or_default();
        cx.set_title(title);
    }

    pub(crate) fn room_info(&self) -> Option<&ChannelInfo> {
        self.info(&self.room.as_ref()?.id)
    }
}

impl Room {
    fn puts_beside(&mut self, thread: Option<u64>, landing: Option<u64>) {
        self.thread_followed &= self.thread == thread;
        self.thread = thread;
        self.stands_whole &= thread.is_none();
        self.thread_root = Vec::new();
        self.thread_landing_untaken = landing;
        self.to_write = None;
    }
}

pub(crate) fn room_of(chat: &mut Chat) -> &mut Room {
    chat.room.get_or_insert_default()
}
