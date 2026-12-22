//! The open room: opening it (on a message a link names), its roster, the thread beside it, and
//! what the channel list says the reader has read. Its messages are conversations-view's.
use crate::heard::Heard;
use crate::listed::{self, ChannelInfo};
use chat_contract::{PageRequest, Principal, ask};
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
            room.thread = thread;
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
            self.deliveries_revised += 1;
            self.room = Some(Room {
                id: id.clone(),
                notes: self.deliveries_revised,
                ..Room::default()
            });
            self.seals.opened = Some(id.clone());
            self.read_seal(id.clone(), cx);
            self.read_place_title(&id, cx);
            self.read_members(cx);
        }
        let reader = self.my_account();
        let room = self.room.get_or_insert_default();
        room.reader = reader;
        if land > 0 {
            room.filter = None;
            room.thread = None;
            room.landing = Some(land);
            room.landing_untaken = Some(land);
        }
        cx.notify();
    }

    pub(crate) fn thread_beside(&self) -> Option<u64> {
        let room = self.room.as_ref()?;
        room.thread.filter(|_| !self.threads_below())
    }

    pub(crate) fn open_thread_beside(&mut self, id: String, root: u64, cx: &mut Context<Self>) {
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        room.thread = Some(root);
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
        let inline = self.inline;
        let room = self.room.as_mut().filter(|room| room.id == id);
        let untaken = Some(landed.seq);
        let Some(room) = room.filter(|room| !inline && room.landing_untaken == untaken) else {
            return;
        };
        room.landing_untaken = None;
        cx.notify();
    }

    pub(crate) fn close_thread_beside(&mut self, cx: &mut Context<Self>) {
        if let Some(room) = &mut self.room {
            room.thread = None;
        }
        self.visits.replaces();
        self.settle(Moved::PLACE, cx);
        cx.notify();
    }

    /// What a block wrote to the open room: its roster, read again where the block seated or
    /// unseated someone, its seal when a members-only room's seats moved, and the delivery lines
    /// conversations-view asks for again while the room may be linked to another network.
    /// The open room read whole.
    pub(crate) fn read_room(&mut self, cx: &mut Context<Self>) {
        self.refresh_room(Heard::Chat(None), cx);
    }

    fn refresh_room(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let touched = |read: &dyn program::Reads| heard.touches(read);
        let Some(room) = &self.room else { return };
        let id = room.id.clone();
        let seats = chat_contract::view::members_written(heard.chat_keys(), &id);
        let unheld = room.members.ready().is_none();
        let members_whole = heard.chat_missed() || (!seats.is_empty() && unheld);
        if members_whole {
            self.read_members(cx);
        } else {
            for principal in seats.iter().cloned() {
                self.read_member(principal, cx);
            }
        }
        let seats_moved = members_whole || !seats.is_empty();
        let members_only = self
            .room_info()
            .is_some_and(|info| info.channel.members_only());
        let group_seats_moved = seats_moved && members_only && !chat_contract::is_direct(&id);
        if group_seats_moved {
            self.read_seal(id.clone(), cx);
        }
        let peer_moved = touched(&ask::Peer {
            channel_id: id.clone(),
        });
        let deliveries_moved = touched(&ask::Deliveries {
            channel_id: id,
            message_ids: Vec::new(),
        });
        let Some(room) = self.room.as_mut() else {
            return;
        };
        if peer_moved {
            room.linked = None;
        }
        let notes_moved = (peer_moved || deliveries_moved) && room.linked != Some(false);
        if notes_moved {
            room.sent_on.written_again();
            self.deliveries_moved(cx);
        }
    }

    pub(crate) fn deliveries_moved(&mut self, cx: &mut Context<Self>) {
        self.deliveries_revised += 1;
        let revised = self.deliveries_revised;
        if let Some(room) = self.room.as_mut() {
            room.notes = revised;
        }
        cx.notify();
    }

    pub(crate) fn read_members(&mut self, cx: &mut Context<Self>) {
        if self.room.is_none() {
            return;
        }
        cx.reread(
            self,
            |chat| &mut room_of(chat).members,
            |chat, cx| queries::members(cx.host(), chat.room_id()),
            Self::read_members,
        );
    }

    fn read_member(&mut self, principal: chat_contract::Principal, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let id = room.id.clone();
        let read = cx.host().query(ask::Member {
            channel_id: id.clone(),
            principal: principal.clone(),
        });
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            let seat = match read {
                Ok(seat) => seat,
                Err(refusal) => return cx.log_refused("the members", &refusal),
            };
            let Some(members) = room.members.ready_mut() else {
                return;
            };
            let at = members.iter().position(|row| row.principal == principal);
            let moved = match (at, seat) {
                (Some(at), Some(seat)) if members[at] == seat => false,
                (Some(at), Some(seat)) => {
                    members[at] = seat;
                    true
                }
                (Some(at), None) => {
                    members.remove(at);
                    true
                }
                (None, Some(seat)) => {
                    members.push(seat);
                    true
                }
                (None, None) => false,
            };
            if moved {
                cx.notify();
            }
        })
        .detach();
    }

    /// A chat block landed: the channel list and what the open room shows
    /// are read again where the block wrote to what they read, as the
    /// program declares it; `None`, a reopened node link, reads everything
    /// again.
    pub(crate) fn changed(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let roster_unsettled = self.roster.failed().is_some() || self.roster.refused().is_some();
        if roster_unsettled {
            self.read_roster(cx);
        }
        let reader = self.me();
        (self.moved_channels).heard(heard, reader.as_ref(), &self.stored);
        self.active_heard(heard);
        self.reread_moved(cx);
        // the reader's choices, and those of the accounts it manages, show in the details alone
        let managed = self.managed_choices.ready().into_iter().flatten();
        let managed: Vec<u64> = managed.map(|(account, _)| *account).collect();
        if let Some(me) = self.my_account()
            && self.details.is_some()
            && std::iter::once(me)
                .chain(managed.iter().copied())
                .any(|account| crate::choices::choices_moved(heard, account))
        {
            self.load_choices(cx);
        }
        self.refresh_room(heard, cx);
        let members_only = self
            .room_info()
            .is_some_and(|info| info.channel.members_only());
        let resealed = self.room.as_ref().map(|room| room.id.clone()).filter(|id| {
            let seals = chat_contract::dm_peers(id).is_some() || members_only;
            seals && crate::sealing::seal_moved(heard, id, &self.stored)
        });
        if let Some(me) = self.my_account()
            && crate::sealing::device_group_moved(heard, me, &self.stored)
        {
            self.keep_devices(false, cx);
        }
        if let Some(id) = resealed {
            if crate::sealing::devices_moved(heard) {
                self.seals.tried.remove(&id);
            }
            self.read_seal(id, cx);
        }
        if let Some(me) = self.my_account().filter(|_| self.listening_asked) {
            match heard.talk_missed() {
                true => self.load_listening(cx),
                false => self.lists_written(me, heard.talk_keys(), cx),
            }
        }
        let counted = ask::MemberCounts {
            channel_ids: Vec::new(),
        };
        let recounted = heard.touches(&counted);
        let browsing_recounted = self.browse.is_some() && recounted;
        if browsing_recounted {
            self.load_member_counts(cx);
        }
        let renamed = conversations_contract::ask::Renamed {
            page: PageRequest::every(),
        };
        if heard.touches(&renamed) {
            self.load_stored(cx);
        }
    }

    pub(crate) fn load_stored(&mut self, cx: &mut Context<Self>) {
        let read = queries::stored(cx.host());
        cx.land(read, |chat, read, cx| match read {
            Ok(stored) => {
                if chat.stored != stored {
                    chat.stored = stored;
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the renamed programs", &refusal),
        })
        .detach();
    }

    /// Every room read again; the ones held stay shown meanwhile.
    pub(crate) fn load_channels(&mut self, cx: &mut Context<Self>) {
        if self.channels.failed().is_some() {
            self.channels = Loadable::Idle;
        }
        self.moved_channels.every();
        self.reread_moved(cx);
    }

    // the rooms that moved, one read at a time: what moves during a read is the next one's
    fn reread_moved(&mut self, cx: &mut Context<Self>) {
        let asks = self.session.connected && self.reading_channels.is_none();
        if !asks {
            return;
        }
        let held = self.channels.ready().map(Vec::as_slice);
        let Some(asked) = self.moved_channels.take(held, &self.beside) else {
            return;
        };
        let read = listed::read(cx.host(), self.me(), asked.clone());
        self.reading_channels = Some(cx.land(read, move |chat, read, cx| {
            chat.reading_channels = None;
            match read {
                Ok(read) => {
                    chat.channels_landed(read, cx);
                    chat.reread_moved(cx);
                }
                Err(refusal) => {
                    chat.moved_channels.put_back(asked);
                    cx.log_refused("the channel list", &refusal);
                    if chat.channels.ready().is_none() {
                        chat.channels = Loadable::Failed(refusal);
                        chat.settle(Moved::CHANNELS, cx);
                        cx.notify();
                    }
                }
            }
        }));
    }

    // the open room, and the ones the inbox names, where the list leaves them out
    pub(crate) fn read_beside(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.channels.ready() else {
            return;
        };
        let open = (self.room.iter()).map(|room| room.id.clone());
        let named = (self.inbox.iter())
            .filter(|_| self.inbox_open)
            .flat_map(|inbox| inbox.read(|inbox| inbox.saved_rooms()));
        let rooms: Vec<String> = (open.chain(named))
            .filter(|id| crate::place::is_room(id))
            .collect();
        let unread = self.beside.want(list, rooms);
        if self.moved_channels.ask(unread) {
            self.reread_moved(cx);
        }
    }

    // The rooms a block posted in, at its height: what `#` offers first.
    fn active_heard(&mut self, heard: Heard<'_>) {
        let Heard::Talk(Some(change)) = heard else {
            return;
        };
        let heads = conversations_contract::view::heads_written(&change.keys, &self.stored);
        let rooms = (heads.iter()).filter_map(|room| chat_contract::room_of(&room.key()));
        self.active.extend(rooms.map(|room| (room, change.height)));
    }

    pub(crate) fn channels_arrived(&mut self, read: listed::Read, cx: &mut Context<Self>) -> Moved {
        let (mut rooms, first) = match self.channels.take() {
            Loadable::Ready(rooms) | Loadable::Reloading(rooms, _) => (rooms, false),
            _ => (Vec::new(), true),
        };
        let moved = listed::landed(&mut rooms, &mut self.beside, read) || first;
        self.channels = Loadable::Ready(rooms);
        if !moved {
            return Moved::HEADS;
        }
        self.rooms_moved(cx);
        self.settle_filter(cx);
        Moved::CHANNELS
    }

    /// The rows a search page reads: as many as the window stands tall, and one more.
    pub(crate) fn screenful(&self) -> usize {
        let row = design::height::ROW as f32;
        (self.layout.viewport.1 / row).ceil() as usize + 1
    }

    pub(crate) fn room_id(&self) -> String {
        self.room
            .as_ref()
            .map(|room| room.id.clone())
            .unwrap_or_default()
    }

    pub(crate) fn info(&self, id: &str) -> Option<&ChannelInfo> {
        self.channels
            .ready()?
            .iter()
            .find(|info| info.channel.id == id)
            .or_else(|| self.beside.get(id))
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

// The root of the reply at `seq` among `rows`, and whether `rows` hold it.

pub(crate) fn room_of(chat: &mut Chat) -> &mut Room {
    chat.room.get_or_insert_default()
}
