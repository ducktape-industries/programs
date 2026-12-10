//! The open room: opening, landing, paging history, the threads open in it and
//! what the reader has read.
use crate::ChannelInfo;
use crate::heard::Heard;
use chat::{PageRequest, Principal, ask};
use conversations::MsgRow;
use conversations::view::Written;
use std::collections::{BTreeMap, BTreeSet};
use view::prelude::*;

use crate::composer::Target;
use crate::queries::{self, Side};
use crate::settle::{Moved, Settles};
use crate::stamped::Stamped;
use crate::state::ThreadScroll;
use crate::words;
use crate::{Anchor, Chat, Drawn, KeptThread, Pane, Room, Thread, Visited};

impl Chat {
    pub(crate) fn message_focused(&self, pane: Pane, seq: u64) -> bool {
        self.room.as_ref().and_then(|room| room.focused) == Some((pane, seq))
    }

    pub(crate) fn composer_hint(&self, room: &Room) -> String {
        match crate::place::is_room(&room.id) {
            true => format!("Message {}", self.room_name(&room.id)),
            false => "Add a comment".to_owned(),
        }
    }

    pub(crate) fn room_place(&self) -> Option<crate::composer::Place> {
        self.layout.room(self.fits_content())
    }

    pub(crate) fn room_height(&self) -> f32 {
        (self.room_place()).map_or(self.layout.viewport.1, |room| room.height)
    }

    pub(crate) fn fits_content(&self) -> bool {
        let Some(room) = &self.room else {
            return false;
        };
        let shown = !(self.inbox_open && self.inbox.is_some());
        let framed_part = self.framed && crate::place::is_part(&room.id);
        shown && (framed_part || self.inline_post().is_some())
    }

    pub(crate) fn inline_post(&self) -> Option<u64> {
        let room = self.room.as_ref().filter(|_| self.inline && !self.framed)?;
        let (_, seq) =
            (self.routed.as_ref()).filter(|(place, seq)| *place == room.id && *seq != 0)?;
        let rows = room.messages.ready().into_iter().flatten();
        let root = rows
            .filter(|row| row.seq == *seq)
            .find_map(|row| row.thread);
        Some(root.unwrap_or(*seq))
    }

    pub(crate) fn answering(&self, pane: Pane) -> Vec<crate::typing::Typist> {
        let Some(room) = &self.room else {
            return Vec::new();
        };
        let under = match pane {
            Pane::Timeline if !room.landed => None,
            Pane::Thread(root) if room.threads.get(&root).is_some_and(|t| !t.has_more) => {
                Some(root)
            }
            Pane::Timeline | Pane::Thread(_) => return Vec::new(),
        };
        self.typists()
            .into_iter()
            .filter(|typist| typist.thread == under)
            .filter(|typist| self.me().as_ref() != Some(&typist.author))
            .collect()
    }

    pub(crate) fn answering_under(&self, seq: u64) -> Vec<String> {
        self.typists()
            .into_iter()
            .filter(|typist| typist.thread == Some(seq))
            .filter(|typist| self.me().as_ref() != Some(&typist.author))
            .map(|typist| crate::ui::answering::name(self, &typist.author))
            .collect()
    }

    pub(crate) fn busy(&self, pane: Pane) -> Option<conversations::Holder> {
        let room = self.room.as_ref()?;
        let held = match pane {
            Pane::Timeline if !room.landed => &room.busy,
            Pane::Thread(root) => match room.threads.get(&root) {
                Some(thread) if !thread.has_more => &thread.busy,
                _ => return None,
            },
            Pane::Timeline => return None,
        };
        held.ready().cloned().flatten()
    }

    pub(crate) fn settle_busy(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let roots: Vec<u64> = room.threads.keys().copied().collect();
        self.stand_foot_busy(cx);
        for root in roots {
            self.stand_thread_busy(root, cx);
        }
    }

    fn stand_foot_busy(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(room)) = (self.my_account(), &self.room) else {
            return;
        };
        let asked = conversations::ask::Busy {
            resource: crate::place::resource(&room.id),
            thread: None,
            for_account: me,
        };
        cx.live(
            self,
            |chat| &mut room_of(chat).busy,
            asked,
            Some,
            Self::read_foot_busy,
        );
    }

    fn stand_thread_busy(&mut self, root: u64, cx: &mut Context<Self>) {
        let (Some(me), Some(room)) = (self.my_account(), &self.room) else {
            return;
        };
        if !room.threads.contains_key(&root) {
            return;
        }
        let asked = conversations::ask::Busy {
            resource: crate::place::resource(&room.id),
            thread: Some(root),
            for_account: me,
        };
        cx.live(
            self,
            move |chat| &mut thread_of(chat, root).busy,
            asked,
            Some,
            move |chat, cx| chat.read_thread_busy(root, cx),
        );
    }

    fn read_foot_busy(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(room)) = (self.my_account(), &self.room) else {
            return;
        };
        let channel = room.id.clone();
        cx.reread_then(
            self,
            |chat| &mut *room_of(chat).busy,
            move |_, cx| queries::busy(cx.host(), channel, None, me),
            Self::read_foot_busy,
            |chat, cx| chat.settle(crate::settle::Moved::BUSY, cx),
        );
    }

    fn read_thread_busy(&mut self, root: u64, cx: &mut Context<Self>) {
        let (Some(me), Some(room)) = (self.my_account(), &self.room) else {
            return;
        };
        if !room.threads.contains_key(&root) {
            return;
        }
        let channel = room.id.clone();
        cx.reread_then(
            self,
            move |chat| &mut *thread_of(chat, root).busy,
            move |_, cx| queries::busy(cx.host(), channel, Some(root), me),
            move |chat, cx| chat.read_thread_busy(root, cx),
            |chat, cx| chat.settle(crate::settle::Moved::BUSY, cx),
        );
    }

    pub(crate) fn retry_read(&mut self, pane: Pane, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        cx.notify();
        let open = pane.root().and_then(|root| room.threads.get(&root));
        match open.map(|thread| (thread.root, thread.target)) {
            Some((root, target)) => self.load_thread(root, false, target, cx),
            None => {
                let target = (room.threads.values())
                    .map(|thread| thread.target)
                    .find(|target| *target > 0)
                    .unwrap_or(room.target);
                self.open_at(room.id.clone(), target, cx);
            }
        }
    }

    /// A room the reader chose: opened here, and only here. Named to the
    /// host as a link, its route would reach another chat window too.
    pub(crate) fn choose(&mut self, id: String, cx: &mut Context<Self>) {
        self.publish_at_press(cx);
        self.create = None;
        self.trail.clear();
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

    pub(crate) fn latest_offered(&self, pane: Pane) -> bool {
        let Some(room) = &self.room else { return false };
        match pane {
            Pane::Timeline => room.filter.is_none() && (room.landed || !room.at_tail),
            Pane::Thread(root) => room.threads.get(&root).is_some_and(|thread| {
                thread.replies.ready().is_some()
                    && (thread.scroll == ThreadScroll::Reading || thread.has_more)
            }),
        }
    }

    pub(crate) fn jump_latest(&mut self, pane: Pane, cx: &mut Context<Self>) {
        let Pane::Thread(root) = pane else {
            self.jump_to_newest(cx);
            return;
        };
        let Some(room) = &mut self.room else { return };
        let Some(thread) = room.threads.get_mut(&root) else {
            return;
        };
        thread.target = 0;
        thread.scroll = match thread.has_more {
            true => ThreadScroll::SeekingLatest,
            false => ThreadScroll::AtEnd,
        };
        thread.drawn.borrow_mut().aim = Some(crate::Aim::End);
        if room.focused.is_some_and(|(focused, _)| focused == pane) {
            room.focused = None;
        }
        cx.notify();
        self.load_more_replies(root, cx);
    }

    pub(crate) fn jump_to_newest(&mut self, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let screenful = self.screenful() as u64;
        let Some(room) = self.room.as_ref() else {
            return;
        };
        let id = room.id.clone();
        let landed = room.landed;
        let newest_held = edge(room, Side::Newer);
        let reading = room.newer.is_some();
        let head = self
            .channels
            .ready()
            .and_then(|list| list.iter().find(|info| info.channel.id == id))
            .map(|info| info.head_seq);
        room_of(self).focused = None;
        self.drawn(Pane::Timeline).borrow_mut().aim = Some(crate::Aim::End);
        cx.notify();
        if !landed {
            room_of(self).at_tail = true;
            return;
        }
        let (Some(newest_held), Some(head)) = (newest_held, head) else {
            self.open(id, cx);
            return;
        };
        if newest_held >= head {
            self.reached_head(cx);
            return;
        }
        if reading {
            return;
        }
        let joins_the_held_rows = head - newest_held <= screenful;
        let read_past = match joins_the_held_rows {
            true => newest_held,
            false => head - screenful,
        };
        let newer = queries::newer(cx.host(), id.clone(), (read_past, head), viewer);
        let task = cx.land_moving(Moved::ROWS, newer, move |chat, result, cx| {
            cx.notify();
            let Some(room) = chat.room.as_mut() else {
                return;
            };
            room.newer = None;
            let beside =
                room.id == id && room.landed && edge(room, Side::Newer) == Some(newest_held);
            if !beside {
                return;
            }
            match result {
                Ok(newer) => {
                    let marks = marked(&newer);
                    match joins_the_held_rows {
                        true => room.extend(Side::Newer, newer),
                        false => {
                            room.messages = Loadable::Ready(newer.into());
                            room.has_older = true;
                            room.settle();
                        }
                    }
                    room.read_marks_of(marks, cx);
                    chat.drawn(Pane::Timeline).borrow_mut().aim = Some(crate::Aim::End);
                    chat.reached_head(cx);
                }
                Err(refusal) => {
                    chat.notice = words::unreadable_room(&design::sentence(&refusal));
                }
            }
        });
        room_of(self).newer = Some(task);
    }

    /// The room at its live tail (`land` 0) or around a landing seq.
    pub(crate) fn open_at(&mut self, id: String, land: u64, cx: &mut Context<Self>) {
        let landing = match land {
            0 => Landing::Stood,
            seq => Landing::Link(seq),
        };
        self.enter(id, landing, cx);
        self.settle(Moved::PLACE, cx);
    }

    pub(crate) fn open_routed(&mut self, id: String, land: u64, cx: &mut Context<Self>) {
        let landing = match land {
            0 => Landing::Stood,
            seq => Landing::Routed(seq),
        };
        self.enter(id, landing, cx);
        self.settle(Moved::PLACE, cx);
    }

    pub(crate) fn restore(&mut self, waypoint: crate::trail::Waypoint, cx: &mut Context<Self>) {
        self.enter(waypoint.room, Landing::At(waypoint.anchor), cx);
        self.settle(Moved::PLACE, cx);
        for root in waypoint.threads {
            self.open_thread(root, cx);
        }
    }

    fn enter(&mut self, id: String, landing: Landing, cx: &mut Context<Self>) {
        let land = landing.seq();
        let routed = matches!(landing, Landing::Routed(_));
        let link = routed || matches!(landing, Landing::Link(_));
        self.inbox_open = false;
        let viewer = self.viewer();
        let first = self.screenful();
        let same = self.room.as_ref().is_some_and(|room| room.id == id);
        let stood = !same || self.timeline_drawn.borrow().list.is_none();
        if !same {
            self.keep_room();
            self.reads.boundary = 0;
            self.reads.entering = self.reads.visible;
            self.menu = None;
            self.copy = None;
            self.details = None;
            self.find = None;
            // the next room's row at the same seq is not the one under
            // the pointer
            self.hovered = None;
            self.tapped = None;
            // a refusal is said where it happened: another room lets it go
            for draft in self.drafts.values_mut() {
                draft.hush();
            }
        }
        if !matches!(landing, Landing::Stood) {
            self.close_threads(cx);
            self.details = None;
            self.menu = None;
            self.copy = None;
            self.hovered = None;
            self.tapped = None;
        }
        if same && link && self.land_in_place(land, routed, cx) {
            return;
        }
        // a room opened this session shows what it showed at once; a link
        // lands afresh
        let kept = match (same, &landing) {
            (false, Landing::Stood) => self.visited.remove(&id),
            _ => None,
        };
        if let Some(seq) = kept.as_ref().and_then(Visited::landing) {
            let threads = kept.map(|kept| kept.threads).unwrap_or_default();
            self.open_at(id, seq, cx);
            for thread in threads {
                self.restore_thread(thread, true, cx);
            }
            return;
        }
        let pending = self.waiting_rows(&id);
        let room = self.room.get_or_insert_default();
        if !same {
            *room = Room {
                id: id.clone(),
                at_tail: true,
                pending: pending.into(),
                seal: self.seals.rooms.get(&id).cloned(),
                ..Room::default()
            };
        }
        if !same {
            self.stand_foot_busy(cx);
            self.read_seal(id.clone(), cx);
            self.read_place_title(&id, cx);
        }
        let reader = self.my_account();
        let room = self.room.get_or_insert_default();
        room.reader = reader;
        room.focused = None;
        if land > 0 {
            room.filter = None;
        }
        room.landed = land > 0;
        room.target = land;
        room.at_tail = land == 0;
        room.older = None;
        room.newer = None;
        room.read_to = 0;
        // a re-read still out is the old window's: wherever it lands, its
        // rows go over the new window or the read for it
        room.rereading = None;
        room.rereading_all = false;
        // the room is entered, or entered again at another row: the rows
        // and the roster shown go, and both read as loading
        room.messages = Loadable::Idle;
        room.members = Loadable::Idle;
        cx.notify();
        *self.timeline_drawn.borrow_mut() = Drawn::default();
        if let Landing::At(Some(anchor)) = &landing {
            self.timeline_drawn.borrow_mut().aim =
                Some(crate::Aim::Anchor(anchor.id.clone(), anchor.offset));
        }
        if land > 0 {
            let rows = queries::around(cx.host(), id.clone(), land, viewer, first);
            room.messages =
                Loadable::Loading(cx.land_moving(Moved::ROWS, rows, move |chat, read, cx| {
                    cx.notify();
                    let result = read;
                    // a reply opens in its thread, on it, and the room lands on
                    // its root: around the root when the reply's rows lack it
                    let reply = (result.as_ref().ok())
                        .filter(|_| link)
                        .and_then(|rows| reply_root(rows, land));
                    match reply {
                        Some((root, false)) => {
                            chat.open_at(id, root, cx);
                            chat.load_thread(root, false, land, cx);
                            room_of(chat).focused = Some((Pane::Thread(root), land));
                            return;
                        }
                        Some((root, true)) => chat.load_thread(root, false, land, cx),
                        None => {
                            let its_own_thread = (result.as_ref().ok())
                                .filter(|_| routed)
                                .and_then(|rows| root_with_replies(rows, land));
                            if let Some(root) = its_own_thread {
                                chat.open_thread(root, cx);
                            }
                        }
                    }
                    let room = room_of(chat);
                    if let Ok(rows) = &result {
                        room.has_older = rows.first().is_some_and(|row| row.seq > 1);
                        let pane = match reply {
                            Some((root, _)) => Pane::Thread(root),
                            None => Pane::Timeline,
                        };
                        if link && room.focused.is_none() {
                            room.focused = Some((pane, land));
                        }
                    }
                    room.messages = result.map(Stamped::from).into();
                    room.settle();
                    room.read_marks(cx);
                    if link {
                        chat.reveal_burst(Pane::Timeline, land);
                    }
                    if let Some((root, _)) = reply {
                        chat.seek(root, cx);
                        chat.reveal_burst(Pane::Thread(root), land);
                    }
                    if chat
                        .channels
                        .ready()
                        .is_some_and(|list| chat.landed_on_head(list))
                    {
                        chat.reached_head(cx);
                    }
                }));
        } else if let Some(kept) = kept {
            room.has_older = kept.has_older;
            room.messages = Loadable::Ready(kept.rows.into());
            room.reactors = kept.reactors;
            room.in_channel = kept.in_channel.into();
            room.settle();
            let members = (!kept.members_moved).then_some(kept.members);
            let held = members.is_some();
            if let Some(members) = members {
                room.members = Loadable::Ready(members);
            }
            let seats = kept.seats;
            let replied = |root: u64| kept.written.replies.iter().any(|(at, _)| *at == root);
            let open: Vec<(KeptThread, bool)> = (kept.threads.into_iter())
                .map(|thread| {
                    let newer = replied(thread.root);
                    (thread, newer)
                })
                .collect();
            room.kept_thread = kept.closed_thread;
            self.timeline_drawn.borrow_mut().aim = kept
                .anchor
                .map(|anchor| crate::Aim::Anchor(anchor.id, anchor.offset));
            // what blocks wrote to it since it was left, and nothing more
            self.catch_up(kept.written, cx);
            for (thread, newer) in open {
                self.restore_thread(thread, newer, cx);
            }
            if held {
                for principal in seats {
                    self.read_member(principal, cx);
                }
                self.read_saved(cx);
                return;
            }
        } else {
            let rows = queries::roots(
                cx.host(),
                id.clone(),
                viewer,
                None,
                first,
                self.stored.clone(),
            );
            let stored = (stood && matches!(landing, Landing::Stood))
                .then(|| view::scroll::get(&cx.host(), &id));
            let read = async move {
                let stored = match stored {
                    Some(stored) => stored.await,
                    None => Ok(None),
                };
                rows.await.map(|rows| (stored, rows))
            };
            room.messages =
                Loadable::Loading(cx.land_moving(Moved::ROWS, read, move |chat, read, cx| {
                    cx.notify();
                    let result = match read {
                        Ok((stored, rows)) => {
                            if chat.lands_where_it_stood(id, stored, &rows.0, cx) {
                                return;
                            }
                            Ok(rows)
                        }
                        Err(refusal) => Err(refusal),
                    };
                    chat.rows_arrived(result);
                    room_of(chat).read_marks(cx);
                }));
        }
        self.read_members(cx);
        self.read_saved(cx);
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

    /// The newest window landed: the rows, and whether older ones remain.
    fn rows_arrived(&mut self, result: Result<(Vec<MsgRow>, bool), Error>) {
        let Some(room) = &mut self.room else { return };
        match result {
            Ok((rows, has_older)) => {
                room.has_older = has_older;
                room.messages = Loadable::Ready(rows.into());
                room.settle();
            }
            Err(refusal) => room.messages = Loadable::Failed(refusal),
        }
    }

    fn lands_where_it_stood(
        &mut self,
        id: String,
        stored: Result<Option<Anchor>, Error>,
        rows: &[MsgRow],
        cx: &mut Context<Self>,
    ) -> bool {
        let stored = match stored {
            Ok(stored) => stored,
            Err(refusal) => {
                cx.log_refused("where the room stood", &refusal);
                return false;
            }
        };
        self.standing.known(&id, stored.clone());
        let Some(anchor) = stored else {
            return false;
        };
        let held = rows.iter().any(|row| row.message_id == anchor.id);
        if !held {
            let threads = (self.room.as_mut()).map(|room| std::mem::take(&mut room.threads));
            let details = self.details.take();
            self.open_at(id, anchor.seq, cx);
            if let (Some(room), Some(threads)) = (&mut self.room, threads) {
                room.threads = threads;
            }
            self.details = details;
            self.settle(Moved::PLACE, cx);
        }
        self.timeline_drawn.borrow_mut().aim = Some(crate::Aim::Anchor(anchor.id, anchor.offset));
        !held
    }

    /// Everything chat shows, read again: the channel list and the open
    /// room, after this reader's own op or a session change.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.changed(Heard::Whole, cx);
    }

    /// A chat block landed: the channel list and what the open room shows
    /// are read again where the block wrote to what they read, as the
    /// program declares it; `None`, a reopened node link, reads everything
    /// again.
    pub(crate) fn changed(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        self.quotes_changed(heard, cx);
        if self.names.failed().is_some() {
            self.load_names(cx);
        }
        // the rooms it wrote the row, head or meta of, each read alone; `None`, every room
        self.moved_channels.heard(heard, &self.stored);
        self.visited_heard(heard);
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
        self.reread_filter(heard, cx);
        let refused = self.room.as_ref().map(|room| {
            let failed = (room.threads.values()).filter(|thread| thread.replies.failed().is_some());
            let threads: Vec<u64> = failed.map(|thread| thread.root).collect();
            (room.messages.failed().is_some(), threads)
        });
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
        if let Some((rows, threads)) = refused {
            if rows {
                self.retry_read(Pane::Timeline, cx);
            } else {
                for root in threads {
                    self.retry_read(Pane::Thread(root), cx);
                }
            }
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
        let emojis = conversations::ask::Emojis {
            page: PageRequest::every(),
        };
        if heard.touches(&emojis) {
            self.load_emojis(cx);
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

    /// Re-read what the room shows that `change` wrote to (`None`: all of
    /// it), keeping the rows there until fresh land; rows that land as they
    /// were draw nothing. Each read is held by what it reads, so leaving the
    /// room or the thread drops it.
    fn refresh_room(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let touched = |read: &dyn program::Reads| heard.touches(read);
        let viewer = self.viewer();
        let Some(room) = &self.room else { return };
        let id = room.id.clone();
        let landed = room.landed;
        let written = (!heard.whole()).then(|| {
            conversations::view::messages_written(
                heard.talk_keys(),
                &crate::place::address(&id),
                &self.stored,
            )
        });
        let told = !heard.whole();
        let seats = chat::view::members_written(heard.chat_keys(), &id);
        let unheld = room.members.ready().is_none();
        let members_whole = heard.whole() || (!seats.is_empty() && unheld);
        let foot_busy_answered = told && room.busy.stands();
        let threads_busy_answered: BTreeSet<u64> = (room.threads.values())
            .filter(|thread| told && thread.busy.stands())
            .map(|thread| thread.root)
            .collect();
        let page = PageRequest::every();
        let rows_moved = match landed {
            true => room
                .messages
                .ready()
                .and_then(|rows| Some((rows.first()?.seq, rows.last()?.seq)))
                .filter(|(first, last)| {
                    touched(&conversations::ask::MessagesAroundAt {
                        at: crate::place::address(&id),
                        seq: first.midpoint(*last),
                        viewer: viewer.clone(),
                        page: page.clone(),
                    })
                })
                .is_some(),
            false => touched(&conversations::ask::Roots {
                at: crate::place::address(&id),
                viewer: viewer.clone(),
                page: page.clone(),
            }),
        };
        let catch_up = written.clone().filter(|_| rows_moved);
        let rows_moved_unnamed = rows_moved && written.is_none();
        if rows_moved_unnamed {
            self.reread_rows(cx);
        }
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
        let saved = (self.my_account()).map(|me| {
            let kept = self.stored.resource(&crate::place::resource(&id));
            conversations::tables::SAVED_AT.key(&(me, kept.key()))
        });
        let saved_again = saved.is_some_and(|saved| {
            heard.whole() || heard.talk_keys().iter().any(|key| key.starts_with(&saved))
        });
        if saved_again {
            self.read_saved(cx);
        }
        let peer_moved = touched(&ask::Peer {
            channel_id: id.clone(),
        });
        let deliveries_moved = touched(&ask::Deliveries {
            channel_id: id.clone(),
            message_ids: Vec::new(),
        });
        if let Some(room) = (self.room.as_mut()).filter(|_| peer_moved || deliveries_moved) {
            if peer_moved {
                room.linked = None;
            }
            room.read_deliveries(cx);
        }
        let busy_moved = self.my_account().is_some_and(|me| {
            touched(&conversations::ask::Busy {
                resource: crate::place::resource(&id),
                thread: None,
                for_account: me,
            })
        });
        let foot_busy_again = busy_moved && !foot_busy_answered;
        if foot_busy_again {
            self.read_foot_busy(cx);
        }
        let open: Vec<u64> = (self.room.iter())
            .flat_map(|room| room.threads.keys().copied())
            .collect();
        for root in open.iter().copied() {
            let thread_busy_again = busy_moved && !threads_busy_answered.contains(&root);
            if thread_busy_again {
                self.read_thread_busy(root, cx);
            }
        }
        if let Some(written) = catch_up {
            self.catch_up(written, cx);
        }
        for root in open {
            let replied = match (&written, landed) {
                (Some(written), false) => written.replies.iter().any(|(at, _)| *at == root),
                _ => true,
            };
            let asked = conversations::ask::Thread {
                resource: crate::place::resource(&id),
                root_seq: root,
                viewer: viewer.clone(),
                page: page.clone(),
            };
            let thread_again = replied && touched(&asked);
            if thread_again {
                self.reread_thread(root, written.is_some(), cx);
            }
        }
    }

    pub(crate) fn reread_rows(&mut self, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let screenful = self.screenful();
        let Some(room) = &mut self.room else { return };
        let id = room.id.clone();
        if room.landed {
            let held = (room.messages.ready())
                .and_then(|rows| Some((rows.first()?.seq, rows.last()?.seq)));
            let Some((first, last)) = held else { return };
            let rows = queries::span(cx.host(), id, (first, last), viewer);
            room.rereading = Some(cx.land_moving(Moved::ROWS, rows, |chat, rows, cx| {
                let room = room_of(chat);
                match rows {
                    Ok(rows) => {
                        let moved = room.messages.ready().map(|held| &**held) != Some(&rows);
                        if moved {
                            room.messages = Loadable::Ready(rows.into());
                        }
                        room.landed_rows(moved, cx);
                    }
                    Err(refusal) => cx.log_refused("the room", &refusal),
                }
            }));
            return;
        }
        let shown = (room.messages.ready()).map_or(screenful, |rows| rows.len().max(screenful));
        let rows = queries::roots(cx.host(), id, viewer, None, shown, self.stored.clone());
        room.rereading_all = true;
        room.rereading = Some(cx.land_moving(Moved::ROWS, rows, |chat, rows, cx| {
            let room = room_of(chat);
            room.rereading_all = false;
            match rows {
                Ok((rows, has_older)) => {
                    let moved = room.messages.ready().map(|held| &**held) != Some(&rows)
                        || room.has_older != has_older;
                    if moved {
                        room.has_older = has_older;
                        room.messages = Loadable::Ready(rows.into());
                    }
                    room.landed_rows(moved, cx);
                }
                Err(refusal) => cx.log_refused("the room", &refusal),
            }
        }));
    }

    pub(crate) fn reread_thread(&mut self, root: u64, newer: bool, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        let id = room.id.clone();
        let Some(thread) = room.threads.get_mut(&root) else {
            return;
        };
        let root = thread.root;
        let newest = thread.replies.ready().and_then(|replies| replies.last());
        let newest = newest.map(|reply| reply.seq).filter(|_| newer);
        let after = newest.map(|seq| queries::replies_after(&self.stored, &id, root, seq));
        let replies = queries::thread(cx.host(), id, root, viewer, after);
        thread.rereading = Some(
            cx.land_moving(Moved::ROWS, replies, move |chat, replies, cx| {
                let room = room_of(chat);
                let Some(thread) = room.threads.get_mut(&root) else {
                    return;
                };
                match replies {
                    Ok((fresh, next)) => {
                        let marks = marked(&fresh);
                        let replies: Vec<MsgRow> = match newest {
                            Some(newest) => {
                                let since = fresh.into_iter().filter(|reply| reply.seq > newest);
                                thread.merged_replies(since)
                            }
                            None => {
                                thread.earlier = false;
                                fresh
                            }
                        };
                        let moved = thread.replies.ready().map(|held| &**held) != Some(&replies)
                            || thread.next != next;
                        if moved {
                            thread.replies = Loadable::Ready(replies.into());
                            thread.has_more = next.is_some();
                            thread.next = next;
                        }
                        room.landed_some(moved, marks, cx);
                    }
                    Err(refusal) => cx.log_refused("the thread", &refusal),
                }
            }),
        );
    }

    // The rows of the shortest height one pane shows: the tallest pane placed this session, and
    // before any is placed the window's own height, which no pane outgrows. Every read of rows
    // is one; a list short of its pane reads the page before (`listing::edged`).
    pub(crate) fn screenful(&self) -> usize {
        let row = design::height::ROW as f32;
        let placed = self.room_place().map_or(0., |room| room.height);
        let height = match placed.max(self.layout.tallest) {
            height if height >= row => height,
            _ => self.layout.viewport.1,
        };
        (height / row).ceil() as usize + 1
    }

    // What a block wrote of the open room, read again and nothing more: each
    // row it holds, in the room or its thread, that `written` names (a span
    // at a time), and the newest page when a root came past its newest row.
    // A read still out when the room is left is the kept room's to make.
    fn catch_up(&mut self, mut written: Written, cx: &mut Context<Self>) {
        let first = self.screenful();
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        let wrote_here = written != Written::default();
        if wrote_here {
            written.merge(std::mem::take(&mut room.unread));
        }
        let replies = (room.threads.values()).filter_map(|thread| thread.replies.ready());
        let held: BTreeSet<u64> = (room.messages.ready().into_iter().chain(replies))
            .flatten()
            .map(|row| row.seq)
            .collect();
        let newest = room.messages.ready().and_then(|rows| rows.last());
        let newest = newest.map_or(0, |row| row.seq);
        let added: BTreeSet<u64> = written.replies.iter().map(|(_, reply)| *reply).collect();
        let past = |seq: &u64| *seq > newest && !added.contains(seq);
        let newer = !room.landed && (written.roots || written.seqs.iter().any(past));
        let again: Vec<u64> = written.seqs.intersection(&held).copied().collect();
        room.unsettled.merge(written);
        self.catch_ups_asked += 1;
        let asked = self.catch_ups_asked;
        let id = room.id.clone();
        if newer {
            room.reading += 1;
            let rows = queries::roots(
                cx.host(),
                id.clone(),
                viewer.clone(),
                None,
                first,
                self.stored.clone(),
            );
            let room_id = id.clone();
            cx.land_moving(Moved::ROWS, rows, move |chat, rows, cx| {
                let Some(room) = chat.room.as_mut().filter(|room| room.id == room_id) else {
                    return;
                };
                match rows {
                    Ok((fresh, has_older)) => room.tail_landed(fresh, has_older, asked, cx),
                    Err(refusal) => {
                        room.unread.roots = true;
                        cx.log_refused("the room", &refusal)
                    }
                }
                room.settled();
            })
            .detach();
        }
        for span in spans(&again) {
            room.reading += 1;
            let rows = queries::span(cx.host(), id.clone(), span, viewer.clone());
            let room_id = id.clone();
            cx.land_moving(Moved::ROWS, rows, move |chat, rows, cx| {
                let Some(room) = chat.room.as_mut().filter(|room| room.id == room_id) else {
                    return;
                };
                match rows {
                    Ok(fresh) => room.rows_landed(fresh, asked, cx),
                    Err(refusal) => {
                        room.unread.seqs.extend(span.0..=span.1);
                        cx.log_refused("the room", &refusal)
                    }
                }
                room.settled();
            })
            .detach();
        }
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

    // What a block wrote to the rooms kept this session, kept with them for
    // when they open; a reopened link (`None`) lets them all go.
    fn visited_heard(&mut self, heard: Heard<'_>) {
        if heard.whole() {
            self.visited.clear();
            return;
        }
        for (id, visited) in &mut self.visited {
            let written = conversations::view::messages_written(
                heard.talk_keys(),
                &crate::place::address(id),
                &self.stored,
            );
            visited.written.merge(written);
            for principal in chat::view::members_written(heard.chat_keys(), id) {
                if !visited.seats.contains(&principal) {
                    visited.seats.push(principal);
                }
            }
        }
    }

    pub(crate) fn keep_room(&mut self) {
        let threads = self.keep_threads();
        let page = self.screenful();
        let anchor = self.anchor(Pane::Timeline);
        let Some(mut room) = self.room.take() else {
            return;
        };
        let mut rows = match std::mem::take(&mut room.messages) {
            _ if room.rereading_all => return,
            Loadable::Ready(_) if room.landed && anchor.is_none() => return,
            Loadable::Ready(_) if room.landed => Vec::new(),
            Loadable::Ready(rows) => rows.into_inner(),
            _ => return,
        };
        let over = rows.len().saturating_sub(page);
        rows.drain(..over);
        let closed_thread = room.kept_thread.take();
        let kept_threads = threads.iter().chain(closed_thread.iter());
        let replies = kept_threads.flat_map(|thread| &thread.replies);
        let kept: BTreeSet<u64> = rows.iter().chain(replies).map(|row| row.seq).collect();
        room.keep_only(&kept);
        let reactors = room.reactors;
        let in_channel = room.in_channel.into_inner();
        let (members, members_moved) = match room.members {
            Loadable::Ready(members) => (members, false),
            _ => (Vec::new(), true),
        };
        let mut written = match room.reading {
            0 => Written::default(),
            _ => room.unsettled,
        };
        written.merge(room.unread);
        let visited = Visited {
            rows,
            has_older: room.has_older || over > 0,
            members,
            members_moved,
            seats: Vec::new(),
            reactors,
            in_channel,
            threads,
            closed_thread,
            anchor,
            written,
        };
        self.visited.insert(room.id, visited);
    }

    fn keep_threads(&mut self) -> Vec<KeptThread> {
        let open = self
            .room
            .iter()
            .flat_map(|room| room.threads.keys().copied());
        let roots: Vec<u64> = open.collect();
        (roots.into_iter())
            .filter_map(|root| self.keep_thread(root))
            .collect()
    }

    fn keep_thread(&mut self, root: u64) -> Option<KeptThread> {
        let page = self.screenful();
        let anchor = self.anchor(Pane::Thread(root));
        let thread = self.room.as_mut()?.threads.remove(&root)?;
        let Loadable::Ready(mut replies) = thread.replies else {
            return None;
        };
        let over = replies.len().saturating_sub(page);
        replies.drain(..over);
        Some(KeptThread {
            root,
            replies: replies.into_inner(),
            earlier: thread.earlier || over > 0,
            has_more: thread.has_more,
            next: thread.next,
            anchor,
        })
    }

    pub(crate) fn anchor(&self, pane: Pane) -> Option<Anchor> {
        let drawn = self.drawn(pane).borrow();
        let (_, state) = drawn.list.as_ref()?;
        if state.is_following_tail() {
            return None;
        }
        let top = state.logical_scroll_top();
        let messages = &drawn.folded.as_ref()?.messages;
        let mut below = drawn.keys.get(top.item_ix..)?.iter().enumerate();
        let (past, message) = below.find_map(|(past, key)| {
            let message = messages.iter().find(|message| &message.id == key)?;
            Some((past, message))
        })?;
        let offset = match past {
            0 => f32::from(top.offset_in_item),
            _ => 0.,
        };
        Some(Anchor {
            id: message.id.clone(),
            seq: message.seq,
            offset,
        })
    }

    /// One older page before the oldest row on screen.
    pub(crate) fn load_older(&mut self, cx: &mut Context<Self>) {
        if self.inline_post().is_some() {
            return;
        }
        if self.filtered().is_some() {
            self.filter_more(cx);
            return;
        }
        match self.room.as_ref().is_some_and(|room| room.landed) {
            true => self.page_landed(Side::Older, cx),
            false => self.page_roots(cx),
        }
    }

    fn page_roots(&mut self, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let page = self.screenful();
        let Some(room) = &mut self.room else { return };
        let Some(oldest) = room
            .messages
            .ready()
            .and_then(|rows| rows.first())
            .map(|r| r.seq)
        else {
            return;
        };
        if !room.has_older || room.older.is_some() {
            return;
        }
        let id = room.id.clone();
        let older = queries::roots(
            cx.host(),
            id.clone(),
            viewer,
            Some(oldest),
            page,
            self.stored.clone(),
        );
        let task = cx.land_moving(Moved::ROWS, older, move |chat, result, cx| {
            cx.notify();
            let Some(room) = &mut chat.room else { return };
            room.older = None;
            let beside = room.id == id && !room.landed && edge(room, Side::Older) == Some(oldest);
            if !beside {
                return;
            }
            match result {
                Ok((older, has_older)) => {
                    let marks = marked(&older);
                    room.has_older = has_older;
                    room.older_failed = None;
                    if let Some(rows) = room.messages.ready_mut() {
                        let mut all = older;
                        all.append(rows);
                        **rows = all;
                    }
                    room.settle();
                    room.read_marks_of(marks, cx);
                }
                Err(refusal) => room.older_failed = Some(design::sentence(&refusal)),
            }
        });
        room.older = Some(task);
    }

    fn page_landed(&mut self, side: Side, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let screenful = self.screenful();
        let Some(room) = &mut self.room else { return };
        let Some(at) = edge(room, side) else { return };
        let busy = match side {
            Side::Older => room.older.is_some() || !room.has_older,
            Side::Newer => room.newer.is_some(),
        };
        if busy {
            return;
        }
        let id = room.id.clone();
        let page = queries::beside(cx.host(), id.clone(), at, side, viewer, screenful);
        let task = cx.land_moving(Moved::ROWS, page, move |chat, result, cx| {
            cx.notify();
            let Some(room) = chat.room.as_mut() else {
                return;
            };
            match side {
                Side::Older => room.older = None,
                Side::Newer => room.newer = None,
            }
            let beside = room.id == id && room.landed && edge(room, side) == Some(at);
            if !beside {
                return;
            }
            let page = match result {
                Ok(read) => read,
                Err(refusal) if side == Side::Older => {
                    room.older_failed = Some(design::sentence(&refusal));
                    return;
                }
                Err(refusal) => {
                    chat.notice = words::unreadable_room(&design::sentence(&refusal));
                    return;
                }
            };
            if side == Side::Older {
                room.older_failed = None;
            }
            let at_head = side == Side::Newer && page.is_empty();
            if at_head {
                chat.reached_head(cx);
                return;
            }
            let last = page.last().map_or(at, |row| row.seq);
            let is_newer_replies_alone =
                side == Side::Newer && page.iter().all(|row| row.thread.is_some());
            if is_newer_replies_alone {
                room.read_to = last;
                room.hold_shown_replies(page, cx);
                chat.page_landed(side, cx);
                return;
            }
            let marks = marked(&page);
            room.extend(side, page);
            room.read_marks_of(marks, cx);
        });
        match side {
            Side::Older => room.older = Some(task),
            Side::Newer => room.newer = Some(task),
        }
    }

    fn reached_head(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        room.live();
        if let Some(list) = self.channels.ready().cloned() {
            self.channels_arrived(list, cx);
            self.save_reads(cx);
        }
    }

    /// Settled native list geometry drives paging and tail state. Wheel deltas
    /// are intentionally not used: remeasurement and programmatic scrolling
    /// can move the viewport without one.
    pub(crate) fn list_scrolled(
        &mut self,
        pane: Pane,
        event: &view::ListScrollEvent,
        cx: &mut Context<Self>,
    ) {
        self.list_moved(pane, event, cx);
        self.settle(Moved::VIEWPORT, cx);
    }

    fn list_moved(&mut self, pane: Pane, event: &view::ListScrollEvent, cx: &mut Context<Self>) {
        let at_foot = event.visible_range.end >= event.count;
        let page = self.screenful();
        let moved = self.drawn(pane).borrow().shown != event.visible_range;
        self.drawn(pane).borrow_mut().shown = event.visible_range.clone();
        if moved {
            cx.notify();
        }
        match pane {
            Pane::Timeline => {
                let post = self.inline_post().is_some();
                let Some(room) = &mut self.room else { return };
                if room.filter.is_some() || post {
                    return;
                }
                let route = room.id.clone();
                let at_tail = event.is_following_tail || event.visible_range.end >= event.count;
                if room.at_tail != at_tail {
                    room.at_tail = at_tail;
                    cx.notify();
                }
                if room.older_failed.take().is_some() {
                    cx.notify();
                }
                let drawn = self.timeline_drawn.borrow();
                let stood = (drawn.keys.get(event.visible_range.start..))
                    .filter(|_| event.count == drawn.keys.len())
                    .and_then(|below| below.iter().find_map(|key| room.seq_of(key)));
                drop(drawn);
                if stood.is_some_and(|stood| room.hold_from(stood, page)) {
                    cx.notify();
                }
                if room.landed && at_foot {
                    self.page_landed(Side::Newer, cx);
                }
                let drawn = self.timeline_drawn.borrow().list.is_some();
                if drawn {
                    let anchor = self.anchor(Pane::Timeline);
                    self.standing.keep(cx, &route, anchor);
                }
            }
            Pane::Thread(root) => {
                let Some(thread) = self
                    .room
                    .as_mut()
                    .and_then(|room| room.threads.get_mut(&root))
                else {
                    return;
                };
                let at_tail = event.is_following_tail || at_foot;
                let scroll = match (thread.scroll, at_tail) {
                    (ThreadScroll::SeekingLatest, true) => ThreadScroll::SeekingLatest,
                    (_, true) => ThreadScroll::AtEnd,
                    (_, false) => ThreadScroll::Reading,
                };
                if thread.scroll != scroll {
                    thread.scroll = scroll;
                    cx.notify();
                }
                if at_foot {
                    self.load_more_replies(root, cx);
                }
            }
        }
    }

    /// The thread under `root`, read and shown; the keys stay where they
    /// are.
    pub(crate) fn open_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        self.load_thread(root, false, 0, cx);
        self.settle(Moved::PLACE, cx);
    }

    fn land_in_place(&mut self, land: u64, routed: bool, cx: &mut Context<Self>) -> bool {
        let Some(rows) = self.room.as_ref().and_then(|room| room.messages.ready()) else {
            return false;
        };
        let (row, thread) = match reply_root(rows, land) {
            Some((root, true)) => (root, Some((root, land))),
            Some((_, false)) => return false,
            None if rows.iter().any(|row| row.seq == land) => {
                let own = root_with_replies(rows, land).filter(|_| routed);
                (land, own.map(|root| (root, 0)))
            }
            None => return false,
        };
        let Some(key) = (rows.iter())
            .find(|held| held.seq == row)
            .map(|held| held.message_id.clone())
        else {
            return false;
        };
        let reply = thread.filter(|(_, target)| *target > 0);
        let room = room_of(self);
        room.filter = None;
        room.landed = true;
        room.target = land;
        room.at_tail = false;
        room.focused = Some(match reply {
            Some((root, target)) => (Pane::Thread(root), target),
            None => (Pane::Timeline, land),
        });
        if let Some((root, target)) = thread {
            self.load_thread(root, false, target, cx);
        }
        self.reveal_burst(Pane::Timeline, row);
        self.drawn(Pane::Timeline).borrow_mut().aim = Some(crate::Aim::Row(key));
        if let Some((root, target)) = reply {
            self.seek(root, cx);
            self.reveal_burst(Pane::Thread(root), target);
        }
        if (self.channels.ready()).is_some_and(|list| self.landed_on_head(list)) {
            self.reached_head(cx);
        }
        cx.notify();
        true
    }

    /// The thread under `root`, its reply field taking the keys once it
    /// can be typed in.
    pub(crate) fn reply_in_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        self.load_thread(root, true, 0, cx);
        self.settle(Moved::PLACE, cx);
    }

    pub(crate) fn toggle_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        match self.thread(root).is_some() {
            true => self.close_thread(root, cx),
            false => self.open_thread(root, cx),
        }
        self.settle(Moved::PLACE, cx);
        cx.notify();
    }

    // `target`: the reply a link opened the thread on, 0 for none
    fn load_thread(&mut self, root: u64, reply: bool, target: u64, cx: &mut Context<Self>) {
        self.details = None;
        self.menu = None;
        self.copy = None;
        self.read_thread(root, reply, target, cx);
    }

    pub(crate) fn settle_flat_replies(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.room.as_ref().filter(|_| self.flat()) else {
            return;
        };
        let roots: Vec<u64> = (room.messages.ready().into_iter().flatten())
            .filter(|row| row.thread.is_none() && row.reply_count > 0)
            .filter(|row| !room.threads.contains_key(&row.seq))
            .map(|row| row.seq)
            .collect();
        for root in roots {
            self.read_thread(root, false, 0, cx);
        }
    }

    fn read_thread(&mut self, root: u64, reply: bool, target: u64, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let beside = !self.threads_below();
        let open = self
            .room
            .iter()
            .flat_map(|room| room.threads.keys().copied());
        let others: Vec<u64> = open.filter(|open| beside && *open != root).collect();
        for other in others {
            self.close_thread(other, cx);
        }
        let fresh = !reply && target == 0;
        let kept = match self.keep_thread(root) {
            Some(open) => Some(open).filter(|_| fresh),
            None => (self.room.as_mut())
                .and_then(|room| room.kept_thread.take_if(|kept| fresh && kept.root == root)),
        };
        if let Some(kept) = kept {
            self.restore_thread(kept, true, cx);
            return;
        }
        let Some(room) = &mut self.room else { return };
        let id = room.id.clone();
        let thread = Thread {
            root,
            target,
            ..Thread::default()
        };
        room.threads.insert(root, thread);
        let handle = cx.spawn(async move |this, cx| {
            let host = cx.host();
            let result = queries::thread(host, id.clone(), root, viewer, None).await;
            let _ = this.update_in(cx, |chat, window, cx| {
                cx.notify();
                let Some(thread) = chat.room.as_mut().and_then(|r| r.threads.get_mut(&root)) else {
                    return;
                };
                match result {
                    Ok((replies, next)) => {
                        let marks = marked(&replies);
                        thread.replies = Loadable::Ready(replies.into());
                        thread.has_more = next.is_some();
                        thread.next = next;
                        room_of(chat).settle();
                        room_of(chat).read_marks_of(marks, cx);
                        if let Some(thread) = chat.thread(root).filter(|_| target == 0) {
                            thread.drawn.borrow_mut().aim.get_or_insert(crate::Aim::End);
                        }
                        chat.seek(root, cx);
                        if reply {
                            let key = Target::Post {
                                channel: id,
                                thread: Some(root),
                            }
                            .key();
                            crate::composer::focus(window, &key);
                        }
                    }
                    Err(refusal) => thread.replies = Loadable::Failed(refusal),
                }
                chat.settle(Moved::ROWS, cx);
            });
        });
        let Some(thread) = self.room.as_mut().and_then(|r| r.threads.get_mut(&root)) else {
            return;
        };
        thread.replies = Loadable::Loading(handle);
        self.settle(Moved::PLACE, cx);
    }

    fn restore_thread(&mut self, kept: KeptThread, newer: bool, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let root = kept.root;
        let above = kept.anchor.as_ref().is_some_and(|anchor| {
            anchor.seq != root
                && !kept
                    .replies
                    .iter()
                    .any(|reply| reply.message_id == anchor.id)
        });
        let aim = match kept.anchor {
            Some(anchor) => crate::Aim::Anchor(anchor.id, anchor.offset),
            None => crate::Aim::End,
        };
        let drawn = Drawn {
            aim: Some(aim),
            ..Drawn::default()
        };
        let thread = Thread {
            root,
            replies: Loadable::Ready(kept.replies.into()),
            earlier: kept.earlier,
            has_more: kept.has_more,
            next: kept.next,
            drawn: std::cell::RefCell::new(drawn),
            ..Thread::default()
        };
        room.threads.insert(root, thread);
        room.settle();
        if above {
            self.load_earlier_replies(root, cx);
        } else if newer {
            self.reread_thread(root, true, cx);
        }
        self.settle(Moved::PLACE, cx);
    }

    pub(crate) fn before_first(&self, pane: Pane, at: usize) -> bool {
        let Some(room) = &self.room else { return false };
        match pane {
            Pane::Timeline => match &room.filter {
                Some(filter) => {
                    let pages = &filter.pages;
                    at == 0
                        && pages.goes_on()
                        && !pages.is_reading_more()
                        && pages.failed().is_none()
                }
                None => {
                    at == 0 && room.has_older && room.older.is_none() && room.older_failed.is_none()
                }
            },
            Pane::Thread(root) => {
                let thread = room.threads.get(&root);
                at == 1 && thread.is_some_and(|thread| thread.earlier && thread.paging.is_none())
            }
        }
    }

    pub(crate) fn reached_first(&mut self, pane: Pane, cx: &mut Context<Self>) {
        match pane {
            Pane::Timeline => self.load_older(cx),
            Pane::Thread(root) => self.load_earlier_replies(root, cx),
        }
    }

    fn load_earlier_replies(&mut self, root: u64, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        let id = room.id.clone();
        let Some(thread) = room.threads.get_mut(&root) else {
            return;
        };
        let readable = thread.earlier && thread.paging.is_none();
        if !readable {
            return;
        }
        let every = queries::thread(cx.host(), id, root, viewer, None);
        thread.paging = Some(cx.land_moving(Moved::ROWS, every, move |chat, result, cx| {
            cx.notify();
            let Some(thread) = chat.room.as_mut().and_then(|r| r.threads.get_mut(&root)) else {
                return;
            };
            thread.paging = None;
            match result {
                Ok((mut every, next)) => {
                    let marks = marked(&every);
                    let newest = every.last().map_or(0, |reply| reply.seq);
                    if next.is_none() {
                        let shown = thread.replies.ready().into_iter().flatten();
                        every.extend(shown.filter(|reply| reply.seq > newest).cloned());
                    }
                    thread.replies = Loadable::Ready(every.into());
                    thread.earlier = false;
                    thread.has_more = next.is_some();
                    thread.next = next;
                    room_of(chat).settle();
                    room_of(chat).read_marks_of(marks, cx);
                }
                Err(refusal) => {
                    chat.notice =
                        format!("Couldn’t read this thread: {}", design::sentence(&refusal))
                }
            }
        }));
    }

    pub(crate) fn load_more_replies(&mut self, root: u64, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        let id = room.id.clone();
        let Some(thread) = room.threads.get_mut(&root) else {
            return;
        };
        let readable = thread.has_more && thread.paging.is_none();
        if !readable {
            return;
        }
        let channel = id.clone();
        let after = thread.next.clone();
        let more = queries::thread(cx.host(), id, root, viewer, after);
        thread.paging = Some(cx.land_moving(Moved::ROWS, more, move |chat, result, cx| {
            cx.notify();
            let Some(thread) = chat
                .room
                .as_mut()
                .filter(|room| room.id == channel)
                .and_then(|room| room.threads.get_mut(&root))
            else {
                return;
            };
            thread.paging = None;
            match result {
                Ok((more, next)) => {
                    let seeking = !thread.reached();
                    let marks = marked(&more);
                    thread.has_more = next.is_some();
                    thread.next = next;
                    thread.replies = Loadable::Ready(thread.merged_replies(more).into());
                    match thread.scroll {
                        ThreadScroll::SeekingLatest => {
                            if !thread.has_more {
                                thread.scroll = ThreadScroll::AtEnd;
                            }
                            let mut drawn = thread.drawn.borrow_mut();
                            drawn.aim.get_or_insert(crate::Aim::End);
                        }
                        ThreadScroll::Reading | ThreadScroll::AtEnd => {}
                    }
                    room_of(chat).settle();
                    room_of(chat).read_marks_of(marks, cx);
                    if seeking {
                        chat.seek(root, cx);
                    }
                }
                Err(refusal) => {
                    chat.notice =
                        format!("Couldn’t read this thread: {}", design::sentence(&refusal))
                }
            }
        }));
    }

    // a thread opened on a reply reads its pages until the reply is in,
    // then its list opens afresh, on the reply
    fn seek(&mut self, root: u64, cx: &mut Context<Self>) {
        let Some(thread) = self.thread(root) else {
            return;
        };
        let waiting = thread.target == 0 || thread.replies.ready().is_none();
        if waiting {
            return;
        }
        if thread.reached() {
            let target = thread.target;
            *thread.drawn.borrow_mut() = Drawn::default();
            room_of(self).focused = Some((Pane::Thread(root), target));
            self.reveal_burst(Pane::Thread(root), target);
            return;
        }
        if thread.has_more {
            self.load_more_replies(root, cx);
            return;
        }
        let unavailable = Error::new("message_unavailable", "The linked message is unavailable.");
        self.notice = design::sentence(&unavailable);
        let room = room_of(self);
        room.focused = None;
        if let Some(thread) = room.threads.get_mut(&root) {
            thread.replies = Loadable::Failed(unavailable);
        }
    }

    pub(crate) fn close_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        let stood = self.anchor(Pane::Timeline);
        let kept = self.keep_thread(root);
        if let (Some(room), Some(kept)) = (&mut self.room, kept) {
            room.kept_thread = Some(kept);
        }
        if let Some(stood) = stood {
            self.timeline_drawn.borrow_mut().aim = Some(crate::Aim::Anchor(stood.id, stood.offset));
        }
        if let Some(room) = self.room.as_ref() {
            self.threads_open.closed(&room.id, root);
        }
        let pane = Pane::Thread(root);
        if self.menu.as_ref().is_some_and(|menu| menu.pane == pane) {
            self.menu = None;
        }
        if self.copy.is_some_and(|copy| copy.pane == pane) {
            self.copy = None;
        }
        self.settle(Moved::PLACE, cx);
    }

    pub(crate) fn close_threads(&mut self, cx: &mut Context<Self>) {
        let open = self
            .room
            .iter()
            .flat_map(|room| room.threads.keys().copied());
        let roots: Vec<u64> = open.collect();
        for root in roots {
            self.close_thread(root, cx);
        }
    }

    pub(crate) fn close_thread_beside(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = self.thread_beside().map(|thread| thread.root) {
            self.close_thread(root, cx);
        }
    }

    /// The channel list landed: the rooms, and what each one's head says
    /// about what the reader has read. A room landed on its newest root is
    /// the room at its head ([`Self::landed_on_head`]). The room on screen
    /// is read to its head, and the host's notices for it with it.
    pub(crate) fn channels_arrived(&mut self, channels: Vec<ChannelInfo>, cx: &mut Context<Self>) {
        if self.landed_on_head(&channels)
            && let Some(room) = &mut self.room
        {
            room.live();
            cx.notify();
        }
        let fell_behind = self.window_fell_behind(&channels);
        let reading = self
            .room
            .as_ref()
            .filter(|room| self.reads.visible && !room.landed)
            .map(|room| room.id.clone());
        let mut own = Vec::new();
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
            if let Some(&was) = self.reads.posted.get(&info.channel.id)
                && info.head_seq > was
            {
                self.reads.posted.remove(&info.channel.id);
                if info.head_seq > *cursor {
                    own.push((info.channel.id.clone(), *cursor, info.head_seq));
                }
            }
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
            cx.notify();
        }
        self.settle_filter(cx);
        for (room, from, head) in own {
            self.read_own(room, from, head, cx);
        }
        if fell_behind {
            self.page_landed(Side::Newer, cx);
        }
    }

    fn window_fell_behind(&self, channels: &[ChannelInfo]) -> bool {
        let Some(room) = self.room.as_ref().filter(|room| room.landed) else {
            return false;
        };
        let Some(last) = room.messages.ready().and_then(|rows| rows.last()) else {
            return false;
        };
        let head_in = |list: &[ChannelInfo]| {
            list.iter()
                .find(|info| info.channel.id == room.id)
                .map(|info| info.head_seq)
        };
        let was = self.channels.ready().and_then(|list| head_in(list));
        let now = head_in(channels);
        was.is_some_and(|was| last.seq >= was) && now.is_some_and(|now| now > last.seq)
    }

    fn read_own(&mut self, room: String, from: u64, head: u64, cx: &mut Context<Self>) {
        let Some(me) = self.me() else { return };
        let rows = queries::span(cx.host(), room.clone(), (from + 1, head), self.viewer());
        cx.land_moving(Moved::ROWS, rows, move |chat, rows, cx| {
            let rows = match rows {
                Ok(rows) => rows,
                Err(refusal) => return cx.log_refused("the reader's own posts", &refusal),
            };
            let Some(cursor) = chat.reads.cursors.get_mut(&room) else {
                return;
            };
            let was = *cursor;
            let mine = |seq: u64| rows.iter().any(|row| row.seq == seq && row.author == me);
            while *cursor < head && mine(*cursor + 1) {
                *cursor += 1;
            }
            if *cursor != was {
                if let Some(position) = chat.reads.places.positions.get_mut(&room) {
                    position.advance(None, *cursor);
                    position.advance_through(rows.iter());
                }
                chat.save_reads(cx);
                cx.notify();
            }
        })
        .detach();
    }

    /// Whether the room landed on its newest root, its window holding the
    /// room's head as `channels` names it. The host draws the last row at
    /// the list's foot either way, so such a room is the room at its head:
    /// nothing newer to page to, nothing to jump to. A landing with newer
    /// roots below it stays one, since only the host knows whether they fit
    /// on the screen.
    fn landed_on_head(&self, channels: &[ChannelInfo]) -> bool {
        let Some(room) = self.room.as_ref().filter(|room| room.landed) else {
            return false;
        };
        let Some(rows) = room.messages.ready() else {
            return false;
        };
        let head = channels
            .iter()
            .find(|info| info.channel.id == room.id)
            .map(|info| info.head_seq);
        let holds_head = rows
            .last()
            .zip(head)
            .is_some_and(|(row, head)| row.seq >= head);
        // the row the timeline lands on: the target, or a reply's root
        let landing = rows
            .iter()
            .find(|row| row.seq == room.target)
            .map(|row| row.thread.unwrap_or(row.seq));
        let newest_root = rows
            .iter()
            .rev()
            .find(|row| room.in_timeline(row))
            .map(|row| row.seq);
        holds_head && landing.is_some() && landing == newest_root
    }

    pub(crate) fn unread(&self, info: &ChannelInfo) -> bool {
        self.counted_unread(info).unwrap_or_else(|| {
            self.reads
                .cursors
                .get(&info.channel.id)
                .is_some_and(|cursor| info.head_seq > *cursor)
        })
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
fn reply_root(rows: &[MsgRow], seq: u64) -> Option<(u64, bool)> {
    let root = rows.iter().find(|row| row.seq == seq)?.thread?;
    Some((root, rows.iter().any(|row| row.seq == root)))
}

fn root_with_replies(rows: &[MsgRow], seq: u64) -> Option<u64> {
    let row = rows.iter().find(|row| row.seq == seq)?;
    let has_a_thread = row.thread.is_none() && row.reply_count > 0;
    has_a_thread.then_some(seq)
}

impl Thread {
    fn merged_replies(&self, fresh: impl IntoIterator<Item = MsgRow>) -> Vec<MsgRow> {
        let rows: BTreeMap<u64, MsgRow> = self
            .replies
            .ready()
            .into_iter()
            .flatten()
            .cloned()
            .chain(fresh)
            .map(|row| (row.seq, row))
            .collect();
        rows.into_values().collect()
    }

    // the reply a link opened the thread on is read, or none was named
    fn reached(&self) -> bool {
        let target = self.target;
        target == 0
            || self
                .replies
                .ready()
                .is_some_and(|rows| rows.iter().any(|row| row.seq == target))
    }
}

impl Room {
    /// The room at its head: no longer a window around a landing.
    fn live(&mut self) {
        self.landed = false;
        self.target = 0;
        self.at_tail = true;
    }

    fn seq_of(&self, key: &str) -> Option<u64> {
        let rows = self.messages.ready()?;
        rows.iter()
            .find(|row| row.message_id == key)
            .map(|row| row.seq)
    }

    pub(crate) fn hold_from(&mut self, stood: u64, page: usize) -> bool {
        let Some(rows) = self.messages.ready() else {
            return false;
        };
        let above: Vec<u64> = (rows.iter())
            .take_while(|row| row.seq < stood)
            .filter(|row| self.in_timeline(row))
            .map(|row| row.seq)
            .collect();
        if above.len() <= 2 * page {
            return false;
        }
        let kept = above[above.len() - page];
        let kept = (self.threads.keys().next()).map_or(kept, |root| kept.min(*root));
        let going = rows.partition_point(|row| row.seq < kept);
        if going == 0 {
            return false;
        }
        if let Some(rows) = self.messages.ready_mut() {
            rows.drain(..going);
        }
        self.has_older = true;
        self.settle();
        true
    }

    pub(crate) fn held_rows(&self) -> impl Iterator<Item = &MsgRow> {
        let filtered = self.filter.iter().flat_map(|filter| filter.pages.rows());
        let replies = (self.threads.values())
            .filter_map(|thread| thread.replies.ready())
            .flatten();
        (self.messages.ready().into_iter().flatten())
            .chain(filtered)
            .chain(replies)
            .chain(self.pending.iter())
    }

    fn keep_only(&mut self, held: &BTreeSet<u64>) {
        self.row_read_at.retain(|seq, _| held.contains(seq));
        self.reactors.retain(|seq, _| held.contains(seq));
        self.in_channel.retain(|seq| held.contains(seq));
        self.placement_asked.retain(|seq| held.contains(seq));
    }

    pub(crate) fn in_timeline(&self, row: &MsgRow) -> bool {
        row.thread.is_none() || self.in_channel.contains(&row.seq)
    }

    /// Fresh rows landed or a send was held: a pending send the index
    /// serves leaves, so the room never lists a message twice.
    pub(crate) fn settle(&mut self) {
        let shown = |id: &str, rows: Option<&Stamped<Vec<MsgRow>>>| {
            rows.is_some_and(|rows| rows.iter().any(|row| row.message_id == id))
        };
        let replies: Vec<&Stamped<Vec<MsgRow>>> = (self.threads.values())
            .filter_map(|t| t.replies.ready())
            .collect();
        let messages = self.messages.ready();
        self.pending.retain(|p| {
            !shown(&p.message_id, messages)
                && !replies.iter().any(|rows| shown(&p.message_id, Some(rows)))
        });
        let held: BTreeSet<u64> = self.held_rows().map(|row| row.seq).collect();
        self.keep_only(&held);
    }

    fn extend(&mut self, side: Side, page: Vec<MsgRow>) {
        let Some(rows) = self.messages.ready_mut() else {
            return;
        };
        match side {
            Side::Older => {
                self.has_older = page.first().is_some_and(|row| row.seq > 1);
                rows.splice(0..0, page);
            }
            Side::Newer => rows.extend(page),
        }
        self.settle();
    }

    // A catch-up's read landed: once none is out, nothing is left to read.
    fn settled(&mut self) {
        self.reading = self.reading.saturating_sub(1);
        if self.reading == 0 {
            self.unsettled = Written::default();
        }
    }

    fn newest_reads(&mut self, fresh: Vec<MsgRow>, asked: u64) -> Vec<MsgRow> {
        let row_read_at = &mut self.row_read_at;
        fresh
            .into_iter()
            .filter(|row| {
                let read_later = row_read_at.get(&row.seq).is_some_and(|at| *at > asked);
                if !read_later {
                    row_read_at.insert(row.seq, asked);
                }
                !read_later
            })
            .collect()
    }

    // The newest page landed over the rows held: the rows from its oldest on
    // are its, the older ones stay. A page that does not reach the rows held
    // starts the room over from it; what lies between pages in on scroll.
    pub(crate) fn tail_landed(
        &mut self,
        fresh: Vec<MsgRow>,
        has_older: bool,
        asked: u64,
        cx: &mut Context<Chat>,
    ) {
        if asked < self.tail_read_at {
            return;
        }
        self.tail_read_at = asked;
        let row_read_at = &mut self.row_read_at;
        let held = self.messages.ready_mut();
        let fresh: Vec<MsgRow> = fresh
            .into_iter()
            .map(|row| {
                let read_later = row_read_at.get(&row.seq).is_some_and(|at| *at > asked);
                if !read_later {
                    row_read_at.insert(row.seq, asked);
                    return row;
                }
                (held.as_deref())
                    .and_then(|rows| rows.iter().find(|kept| kept.seq == row.seq).cloned())
                    .unwrap_or(row)
            })
            .collect();
        let Some(rows) = held else {
            return;
        };
        let marks = marked(&fresh);
        let from = fresh.first().map_or(u64::MAX, |row| row.seq);
        let reaches = !has_older || rows.last().is_some_and(|row| row.seq >= from);
        let kept = match reaches {
            true => rows.partition_point(|row| row.seq < from),
            false => 0,
        };
        let moved = rows[kept..] != fresh[..];
        if moved {
            rows.truncate(kept);
            rows.extend(fresh);
        }
        let older = match (reaches, has_older) {
            (true, true) => self.has_older,
            (true, false) => false,
            (false, older) => older,
        };
        self.has_older = older;
        self.landed_some(moved, marks, cx);
    }

    // Rows read again by seq: each one held, in the room or its thread,
    // takes its fresh copy.
    fn rows_landed(&mut self, fresh: Vec<MsgRow>, asked: u64, cx: &mut Context<Chat>) {
        let fresh = self.newest_reads(fresh, asked);
        let mut moved = false;
        let replies = (self.threads.values_mut()).filter_map(|thread| thread.replies.ready_mut());
        for rows in self.messages.ready_mut().into_iter().chain(replies) {
            for row in rows.iter_mut() {
                if let Some(new) = fresh.iter().find(|new| new.seq == row.seq)
                    && *row != *new
                {
                    *row = new.clone();
                    moved = true;
                }
            }
        }
        self.landed_some(moved, marked(&fresh), cx);
    }

    pub(crate) fn landed_some(&mut self, moved: bool, marks: Marked, cx: &mut Context<Chat>) {
        let pending = self.pending.len();
        self.settle();
        if moved || self.pending.len() != pending {
            cx.notify();
        }
        self.read_marks_of(marks, cx);
    }

    pub(crate) fn read_marks_of(&mut self, marks: Marked, cx: &mut Context<Chat>) {
        self.read_reactors_of(marks.reacted, cx);
        self.read_sealed(cx);
        self.read_placement(cx);
    }

    fn hold_shown_replies(&mut self, replies: Vec<MsgRow>, cx: &mut Context<Chat>) {
        let seqs: Vec<u64> = replies.iter().map(|row| row.seq).collect();
        let id = self.id.clone();
        let read = queries::in_timeline(cx.host(), id.clone(), seqs);
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            let shown = match read {
                Ok(shown) => shown,
                Err(refusal) => {
                    cx.log_refused("where the replies are shown", &refusal);
                    return;
                }
            };
            let (Some(oldest), Some(newest)) = (edge(room, Side::Older), edge(room, Side::Newer))
            else {
                return;
            };
            let held_rows_span = |row: &MsgRow| oldest < row.seq && row.seq <= newest;
            let inserted: Vec<MsgRow> = replies
                .into_iter()
                .filter(|row| shown.contains(&row.seq))
                .filter(|row| held_rows_span(row))
                .collect();
            if inserted.is_empty() {
                return;
            }
            let held = inserted.iter().map(|row| row.seq);
            room.in_channel.extend(held.clone());
            room.placement_asked.extend(held);
            let Some(rows) = room.messages.ready_mut() else {
                return;
            };
            for reply in &inserted {
                if let Err(at) = rows.binary_search_by_key(&reply.seq, |row| row.seq) {
                    rows.insert(at, reply.clone());
                }
            }
            room.read_marks_of(marked(&inserted), cx);
            cx.notify();
        })
        .detach();
    }

    fn read_placement(&mut self, cx: &mut Context<Chat>) {
        let rows = self.messages.ready().into_iter().flatten();
        let unplaced: Vec<u64> = rows
            .filter(|row| row.thread.is_some())
            .map(|row| row.seq)
            .filter(|seq| !self.placement_asked.contains(seq))
            .collect();
        if unplaced.is_empty() {
            return;
        }
        self.placement_asked.extend(&unplaced);
        let id = self.id.clone();
        let read = queries::in_timeline(cx.host(), id.clone(), unplaced.clone());
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            match read {
                Ok(shown) => {
                    let moved = shown.iter().any(|seq| !room.in_channel.contains(seq));
                    if moved {
                        room.in_channel.extend(shown);
                        cx.notify();
                    }
                }
                Err(refusal) => {
                    for seq in &unplaced {
                        room.placement_asked.remove(seq);
                    }
                    cx.log_refused("where the replies are shown", &refusal);
                }
            }
        })
        .detach();
    }

    // Who chose the reactions on `seqs` alone, put over what the room holds
    // of them: the rows that landed, not the whole window again.
    fn read_reactors_of(&mut self, seqs: Vec<u64>, cx: &mut Context<Chat>) {
        if seqs.is_empty() {
            return;
        }
        let id = self.id.clone();
        let read = queries::reactors(cx.host(), id.clone(), seqs.clone());
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            match read {
                Ok(read) => {
                    let mut reactors = room.reactors.clone();
                    for seq in &seqs {
                        reactors.remove(seq);
                    }
                    reactors.extend(read);
                    if reactors != room.reactors {
                        room.reactors = reactors;
                        cx.notify();
                    }
                }
                Err(refusal) => cx.log_refused("who reacted", &refusal),
            }
        })
        .detach();
    }

    /// A re-read landed: drops the sends it shows, and draws if the rows
    /// `moved` or a send left.
    pub(crate) fn landed_rows(&mut self, moved: bool, cx: &mut Context<Chat>) {
        let pending = self.pending.len();
        self.settle();
        if moved || self.pending.len() != pending {
            cx.notify();
        }
        // a reaction one dropped and another chose in one block moves no
        // count: the rows land as they were, and who chose them is read
        // again all the same
        self.read_marks(cx);
    }

    pub(crate) fn read_marks(&mut self, cx: &mut Context<Chat>) {
        self.read_all_reactors(cx);
        self.read_sealed(cx);
        self.read_placement(cx);
        self.read_deliveries(cx);
    }

    fn read_deliveries(&mut self, cx: &mut Context<Chat>) {
        if self.linked == Some(false) {
            return;
        }
        let Some(reader) = self.reader else {
            return;
        };
        let mine: Vec<String> = (self.messages.ready().into_iter().flatten())
            .filter(|row| row.author == chat::Principal::Account(reader) && !row.deleted)
            .map(|row| row.message_id.clone())
            .collect();
        if mine.is_empty() {
            return;
        }
        let id = self.id.clone();
        let read = queries::deliveries(cx.host(), id.clone(), self.linked, mine);
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            match read {
                Ok((linked, deliveries)) => {
                    room.linked = Some(linked);
                    if deliveries != room.deliveries {
                        room.deliveries = deliveries;
                        cx.notify();
                    }
                }
                Err(refusal) => cx.log_refused("what reached the peer", &refusal),
            }
        })
        .detach();
    }

    pub(crate) fn reacted_seqs(&self) -> Vec<u64> {
        let replies = (self.threads.values()).filter_map(|thread| thread.replies.ready());
        (self.messages.ready().into_iter().chain(replies))
            .flatten()
            .filter(|row| !row.reactions.is_empty())
            .map(|row| row.seq)
            .collect()
    }

    pub(crate) fn read_all_reactors(&mut self, cx: &mut Context<Chat>) {
        let seqs = self.reacted_seqs();
        if seqs.is_empty() {
            self.reactors.clear();
            self.reading_reactors = None;
            return;
        }
        let read = queries::reactors(cx.host(), self.id.clone(), seqs);
        self.reading_reactors = Some(cx.land(read, |chat, read, cx| {
            let room = room_of(chat);
            match read {
                Ok(reactors) if reactors != room.reactors => {
                    room.reactors = reactors;
                    cx.notify();
                }
                Ok(_) => {}
                Err(refusal) => cx.log_refused("who reacted", &refusal),
            }
        }));
    }
}

fn edge(room: &Room, side: Side) -> Option<u64> {
    let rows = room.messages.ready()?;
    match side {
        Side::Older => rows.first().map(|row| row.seq),
        Side::Newer => rows.last().map(|row| row.seq.max(room.read_to)),
    }
}

// The rows that landed, as what of them is read again: who reacted.
pub(crate) struct Marked {
    reacted: Vec<u64>,
}

pub(crate) fn marked(rows: &[MsgRow]) -> Marked {
    Marked {
        reacted: reacted(rows),
    }
}

// The seqs of `rows` that carry a reaction: who chose them is read.
fn reacted(rows: &[MsgRow]) -> Vec<u64> {
    let reacted = rows.iter().filter(|row| !row.reactions.is_empty());
    reacted.map(|row| row.seq).collect()
}

// `seqs`, ascending, in runs of neighbours: one read each, of those rows
// alone, so a block that wrote one row reads one row.
fn spans(seqs: &[u64]) -> Vec<(u64, u64)> {
    let mut spans: Vec<(u64, u64)> = Vec::new();
    for &seq in seqs {
        match spans.last_mut() {
            Some((_, last)) if seq == *last + 1 => *last = seq,
            _ => spans.push((seq, seq)),
        }
    }
    spans
}

pub(crate) fn room_of(chat: &mut Chat) -> &mut Room {
    chat.room.get_or_insert_default()
}

pub(crate) fn thread_of(chat: &mut Chat, root: u64) -> &mut Thread {
    match chat
        .room
        .as_mut()
        .and_then(|room| room.threads.get_mut(&root))
    {
        Some(thread) => thread,
        None => &mut chat.answers_after_a_thread_closed,
    }
}

enum Landing {
    Stood,
    Link(u64),
    Routed(u64),
    At(Option<Anchor>),
}

impl Landing {
    fn seq(&self) -> u64 {
        match self {
            Landing::Stood | Landing::At(None) => 0,
            Landing::Link(seq) | Landing::Routed(seq) => *seq,
            Landing::At(Some(anchor)) => anchor.seq,
        }
    }
}
