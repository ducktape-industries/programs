//! The open room: opening it (on a message a link names), its roster, the thread beside it, and
//! what the channel list says the reader has read. Its messages are conversations-view's.
use crate::ChannelInfo;
use crate::heard::Heard;
use chat::{PageRequest, Principal, ask};
use view::prelude::*;

use crate::queries;
use crate::settle::{Moved, Settles};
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
        // read to the head this view knows now, not at the next list: a
        // reader who opens a room and quits has read it
        if let Some(list) = self.channels.ready().cloned() {
            self.channels_arrived(list, cx);
            self.save_reads(cx);
        }
    }

    pub(crate) fn open(&mut self, id: String, cx: &mut Context<Self>) {
        self.open_at(id, 0, cx);
    }

    /// Everything chat shows, read again: the channel list and the open
    /// room, after this reader's own op or a session change.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.changed(Heard::Whole, cx);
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
            self.invite_ask = None;
            self.deliveries_revised += 1;
            self.room = Some(Room {
                id: id.clone(),
                notes: self.deliveries_revised,
                ..Room::default()
            });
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
        landed: conversations::frame::Landed,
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
    fn refresh_room(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let touched = |read: &dyn program::Reads| heard.touches(read);
        let Some(room) = &self.room else { return };
        let id = room.id.clone();
        let seats = chat::view::members_written(heard.chat_keys(), &id);
        let unheld = room.members.ready().is_none();
        let members_whole = heard.whole() || (!seats.is_empty() && unheld);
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
        let group_seats_moved = seats_moved && members_only && !chat::is_direct(&id);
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
        let Some(room) = &self.room else { return };
        let roster = queries::members(cx.host(), room.id.clone());
        cx.load(self, roster, |chat| &mut room_of(chat).members);
    }

    fn read_member(&mut self, principal: chat::Principal, cx: &mut Context<Self>) {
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
        if self.names.failed().is_some() {
            self.load_names(cx);
        }
        // the rooms it wrote the row, head or meta of, each read alone; `None`, every room
        self.moved_channels.heard(heard, &self.stored);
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
            let seals = chat::dm_peers(id).is_some() || members_only;
            seals && crate::sealing::seal_moved(heard, id, &self.stored)
        });
        if let Some(me) = self.my_account()
            && crate::sealing::device_group_moved(heard, me, &self.stored)
        {
            self.keep_devices(cx);
        }
        if let Some(id) = resealed {
            if crate::sealing::devices_moved(heard) {
                self.seals.tried.remove(&id);
            }
            self.read_seal(id, cx);
        }
        if let Some(me) = self.my_account().filter(|_| self.listening_asked) {
            match heard {
                Heard::Whole => self.load_listening(cx),
                Heard::Chat(_) | Heard::Talk(_) => self.lists_written(me, heard.talk_keys(), cx),
            }
            let seated = ask::Seated {
                principal: chat::Principal::Account(me),
                channel_ids: Vec::new(),
            };
            if heard.wrote(&seated) {
                self.load_seated(true, cx);
            }
        }
        let counted = ask::MemberCounts {
            channel_ids: Vec::new(),
        };
        let recounted = heard.wrote(&counted);
        let browsing_recounted = self.browse.is_some() && recounted;
        if browsing_recounted {
            self.load_member_counts(cx);
        }
        let renamed = conversations::ask::Renamed {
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

    // every room read again, in place of a read under way
    pub(crate) fn reread_channels(&mut self, cx: &mut Context<Self>) {
        self.rereading_channels = None;
        self.moved_channels.every();
        self.reread_moved(cx);
    }

    // the rooms that moved, read one read at a time: what moves during a read is the next one's
    fn reread_moved(&mut self, cx: &mut Context<Self>) {
        if self.rereading_channels.is_some() {
            return;
        }
        let held = self.channels.ready().is_some();
        let Some(moved) = self.moved_channels.take(held) else {
            return;
        };
        let read = crate::notifier::read_list(cx.host(), moved.clone());
        self.rereading_channels =
            Some(
                cx.land_moving(Moved::CHANNELS, read, move |chat, read, cx| {
                    chat.rereading_channels = None;
                    match read {
                        Ok(read) => {
                            let held = chat.channels.ready().cloned();
                            chat.channels_landed(crate::notifier::landed(held, read), cx);
                            chat.reread_moved(cx);
                        }
                        Err(refusal) => {
                            chat.moved_channels.put_back(moved);
                            cx.log_refused("the channel list", &refusal);
                        }
                    }
                }),
            );
    }

    // The rooms a block posted in, at its height: what `#` offers first.
    fn active_heard(&mut self, heard: Heard<'_>) {
        let Heard::Talk(change) = heard else { return };
        for info in self.channels.ready().into_iter().flatten() {
            let kept = self
                .stored
                .resource(&crate::place::resource(&info.channel.id));
            let head = conversations::tables::HEADS.key(&kept.key());
            if change.keys.contains(&head) {
                self.active.insert(info.channel.id.clone(), change.height);
            }
        }
    }

    /// The channel list landed: the rooms, and what each one's head says about what the reader has
    /// read. The room entered on screen takes the cursor it was entered with as its unread line.
    pub(crate) fn channels_arrived(&mut self, channels: Vec<ChannelInfo>, cx: &mut Context<Self>) {
        let reading = self
            .room
            .as_ref()
            .filter(|room| self.reads.visible && room.landing.is_none())
            .map(|room| room.id.clone());
        // what the list, its unread marks and the divider draw
        let mut moved = self.channels.ready() != Some(&channels);
        for info in &channels {
            let cursor = match self.reads.cursors.entry(info.channel.id.clone()) {
                std::collections::btree_map::Entry::Occupied(cursor) => cursor.into_mut(),
                std::collections::btree_map::Entry::Vacant(cursor) => {
                    moved = true;
                    cursor.insert(info.head_seq)
                }
            };
            if reading.as_deref() == Some(info.channel.id.as_str()) {
                if self.reads.entering {
                    moved |= self.reads.boundary != *cursor;
                    self.reads.boundary = *cursor;
                }
                self.reads.entering = false;
            }
        }
        // a room gone from the list takes its cursor with it: the kept map
        // is written whole, and must not grow with every room ever seen.
        let listed: std::collections::HashSet<&str> = channels
            .iter()
            .map(|info| info.channel.id.as_str())
            .collect();
        let kept = self.reads.cursors.len();
        self.reads
            .cursors
            .retain(|room, _| listed.contains(room.as_str()));
        if moved || self.reads.cursors.len() != kept {
            self.channels = Loadable::Ready(channels);
            self.rooms_moved(cx);
        }
        self.settle_filter(cx);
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
