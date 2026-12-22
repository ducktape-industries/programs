//! The open room: opening, landing, paging history, the threads open in it and
//! what the reader has read.
use crate::heard::Heard;
use chat_contract::PageRequest;
use conversations_contract::MsgRow;
use conversations_contract::reread::RowsHeld;
use conversations_contract::view::Written;
use std::collections::{BTreeMap, BTreeSet};
use view::prelude::*;

use crate::composer::Target;
use crate::queries::{self, Side};
use crate::questions::{PageQuestion, relied_on};
use crate::sight::{Opens, Sight};
use crate::stamped::Stamped;
use crate::state::ThreadScroll;
use crate::words;
use crate::{Anchor, Conversation, Drawn, KeptThread, LeftRoom, Pane, Room, Thread};

enum Reread {
    Tail,
    Span,
}

// The rows of the shortest height one pane shows: the body the host lays the view out in, which
// no pane outgrows. Every read of rows is one; a list short of its pane reads the page before
// (`listing::edged`).
pub(crate) fn screenful(cx: &App) -> usize {
    let row = design::height::ROW as f32;
    cx.measure(move |size| (f32::from(size.height) / row).ceil() as usize + 1)
}

impl Conversation {
    pub(crate) fn message_focused(&self, pane: Pane, seq: u64) -> bool {
        self.room.as_ref().and_then(|room| room.focused) == Some((pane, seq))
    }

    pub(crate) fn composer_hint(&self, room: &Room) -> String {
        let titled = crate::place::threads(&room.id);
        match self.named(&room.id).filter(|_| titled) {
            Some(title) => format!("Message {title}"),
            None => "Add a comment".to_owned(),
        }
    }

    pub(crate) fn alone(&self) -> Option<u64> {
        self.routed_thread.filter(|_| self.framed)
    }

    pub(crate) fn inline_post(&self) -> Option<u64> {
        let room = self.room.as_ref().filter(|_| self.inline)?;
        let (_, seq) =
            (self.routed.as_ref()).filter(|(place, seq)| *place == room.id && *seq != 0)?;
        let rows = room.messages.ready().into_iter().flatten();
        let root = rows
            .filter(|row| row.seq == *seq)
            .find_map(|row| row.thread);
        Some(root.unwrap_or(*seq))
    }

    pub(crate) fn linear(&self) -> bool {
        let Some(room) = &self.room else {
            return false;
        };
        self.framed && !crate::place::threads(&room.id)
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

    pub(crate) fn busy(&self, pane: Pane) -> Option<conversations_contract::Holder> {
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
        let asked = conversations_contract::ask::Busy {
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
        let asked = conversations_contract::ask::Busy {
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
        cx.reread(
            self,
            |chat| &mut *room_of(chat).busy,
            move |_, cx| queries::busy(cx.host(), channel, None, me),
            Self::read_foot_busy,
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
        cx.reread(
            self,
            move |chat| &mut *thread_of(chat, root).busy,
            move |_, cx| queries::busy(cx.host(), channel, Some(root), me),
            move |chat, cx| chat.read_thread_busy(root, cx),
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

    pub(crate) fn open(&mut self, id: String, cx: &mut Context<Self>) {
        self.open_at(id, 0, cx);
    }

    pub(crate) fn latest_offered(&self, pane: Pane) -> bool {
        let Some(room) = &self.room else { return false };
        match pane {
            Pane::Timeline => !self.linear() && (room.landed || !room.at_tail),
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
        let screenful = screenful(cx) as u64;
        let Some(room) = self.room.as_ref() else {
            return;
        };
        let id = room.id.clone();
        let landed = room.landed;
        let newest_held = edge(room, Side::Newer);
        let reading = room.newer.is_some();
        let head = self.head;
        room_of(self).focused = None;
        self.drawn(Pane::Timeline).borrow_mut().aim = Some(crate::Aim::End);
        cx.notify();
        if !landed {
            room_of(self).at_tail = true;
            return;
        }
        let (Some(newest_held), Some(head)) = (newest_held, head) else {
            self.enter(id, Landing::Newest, cx);
            return;
        };
        if newest_held >= head {
            self.reached_head();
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
        let task = cx.land(newer, move |chat, result, cx| {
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
                    chat.reached_head();
                }
                Err(refusal) => {
                    chat.notice = words::unreadable_room(&design::sentence(&refusal));
                }
            }
        });
        room_of(self).newer = Some(task);
    }

    /// The room at its live tail (`land` 0) or around a landing seq.
    pub(crate) fn older_loading(&self) -> bool {
        match (self.room.as_ref(), self.filtered()) {
            (_, Some(filter)) => filter.pages.is_reading_more(),
            (Some(room), None) => room.older.is_some(),
            (None, None) => false,
        }
    }

    pub(crate) fn open_at(&mut self, id: String, land: u64, cx: &mut Context<Self>) {
        let landing = match land {
            0 => Landing::Stood,
            seq => Landing::Link(seq),
        };
        self.enter(id, landing, cx);
    }

    pub(crate) fn open_routed(&mut self, id: String, land: u64, cx: &mut Context<Self>) {
        let landing = match land {
            0 => Landing::Stood,
            seq => Landing::Routed(seq),
        };
        self.enter(id, landing, cx);
    }

    pub(crate) fn open_routed_thread(
        &mut self,
        id: String,
        root: u64,
        land: u64,
        cx: &mut Context<Self>,
    ) {
        let draws_the_thread_alone = self.framed && !self.inline;
        if !draws_the_thread_alone {
            self.open_routed(id, land, cx);
            self.read_thread(root, false, 0, cx);
            return;
        }
        let stands_here = self.room.as_ref().is_some_and(|room| room.id == id);
        if !stands_here {
            self.enter(id, Landing::ThreadAlone, cx);
        }
        self.close_threads_but(root);
        let names_a_reply = land != root;
        let target = if names_a_reply { land } else { 0 };
        self.read_thread(root, false, target, cx);
    }

    pub(crate) fn routed_to(
        &mut self,
        place: String,
        seq: u64,
        thread: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let told_here = (self.route_landing.as_ref())
            .is_some_and(|landing| landing.told && landing.place == place);
        let drops_the_told_landing = told_here && seq == 0 && thread.is_none();
        if drops_the_told_landing {
            self.route_landing = None;
            return;
        }
        if let Sight::Hidden(opens) = &mut self.sight {
            *opens = Some(Opens::Routed { place, seq, thread });
            cx.notify();
            return;
        }
        self.routed = Some((place.clone(), seq));
        self.routed_thread = thread;
        self.route_landing = None;
        match thread {
            Some(root) => self.open_routed_thread(place, root, seq, cx),
            None => {
                self.open_routed(place.clone(), seq, cx);
                if seq > 0 {
                    self.route_landing = Some(RouteLanding {
                        place,
                        seq,
                        told: false,
                    });
                    self.tell_landing(cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn tell_landing(&mut self, cx: &mut Context<Self>) {
        let hears = self.reads.hears;
        let untold = self.route_landing.as_mut().filter(|landing| !landing.told);
        let Some(landing) = untold.filter(|_| hears) else {
            return;
        };
        let at = crate::place::address(&landing.place);
        let landed = conversations_contract::frame::Landed {
            at,
            seq: landing.seq,
        };
        let Ok(body) = borsh::to_vec(&landed) else {
            return;
        };
        landing.told = true;
        let kind = conversations_contract::frame::LANDED.to_owned();
        let tell = view::methods::FrameAsking { kind, body };
        cx.host().notify::<view::methods::FrameTell>(tell);
    }

    fn enter(&mut self, id: String, landing: Landing, cx: &mut Context<Self>) {
        let land = landing.seq();
        let routed = matches!(landing, Landing::Routed(_));
        let link = routed || matches!(landing, Landing::Link(_));
        let viewer = self.viewer();
        let first = screenful(cx);
        let same = self.room.as_ref().is_some_and(|room| room.id == id);
        let drawn = self.timeline_drawn.borrow().list.is_some();
        let read = (self.room.as_ref()).is_some_and(|room| room.messages.ready().is_some());
        let named_again = same && drawn && read && matches!(landing, Landing::Stood);
        if named_again {
            self.jump_to_newest(cx);
            return;
        }
        let stood = !same || !drawn;
        if !same {
            self.menu = None;
            self.copy = None;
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
        // a link names one message: a thread or the details over the room
        // are not it, and a reply's own thread opens once its rows land
        if link {
            self.close_threads();
            self.menu = None;
            self.copy = None;
            self.hovered = None;
            self.tapped = None;
        }
        let back_at = match same {
            true => None,
            false => self.come_to(&id),
        };
        if !same {
            self.follow_room(cx);
            self.stand_foot_busy(cx);
            self.read_place_title(&id, cx);
            self.read_head(cx);
            self.read_room_gates(cx);
        }
        if matches!(landing, Landing::ThreadAlone) {
            self.hear_since(cx);
            self.read_saved(cx);
            return;
        }
        if link && self.land_in_place(land, routed, cx) {
            if !same {
                self.hear_since(cx);
                self.read_saved(cx);
            }
            return;
        }
        let stays_where_it_stood =
            back_at.filter(|back| land == 0 && !(self.opens_latest && back.landed));
        if let Some(back) = stays_where_it_stood {
            self.stand_back(back, cx);
            self.read_saved(cx);
            return;
        }
        let room = self.room.get_or_insert_default();
        let held = room.rows_held();
        room.focused = None;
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
        room.rows_question = None;
        // the room is entered, or entered again at another row: the rows
        // and the roster shown go, and both read as loading
        room.messages = Loadable::Idle;
        cx.notify();
        *self.timeline_drawn.borrow_mut() = Drawn::default();
        if land > 0 {
            let rows = queries::around(cx.host(), id.clone(), land, viewer, first, held);
            room.messages = Loadable::Loading(cx.land(rows, move |chat, read, cx| {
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
                if chat.landed_on_head() {
                    chat.reached_head();
                }
            }));
        } else {
            let rows = queries::roots(
                cx.host(),
                id.clone(),
                viewer,
                None,
                first,
                self.stored.clone(),
                held,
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
            room.messages = Loadable::Loading(cx.land(read, move |chat, read, cx| {
                cx.notify();
                let result = match read {
                    Ok((stored, rows)) => {
                        if !chat.opens_latest && chat.lands_where_it_stood(id, stored, &rows.0, cx)
                        {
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
        self.read_saved(cx);
    }

    fn come_to(&mut self, id: &str) -> Option<BackAt> {
        self.leave_room();
        self.head = None;
        let pending = self.waiting_rows(id);
        let reader = self.my_account();
        let (room, back_at) = match self.left.remove(id) {
            Some(LeftRoom { room, anchor }) => {
                let back_at = (room.messages.ready().is_some()).then_some(BackAt {
                    anchor,
                    landed: room.landed,
                });
                (room, back_at)
            }
            None => {
                let room = Room {
                    id: id.to_owned(),
                    at_tail: true,
                    ..Room::default()
                };
                (room, None)
            }
        };
        self.room = Some(Room {
            reader,
            pending: pending.into(),
            ..room
        });
        back_at
    }

    pub(crate) fn leave_room(&mut self) -> Option<String> {
        let anchor = self.anchor(Pane::Timeline);
        self.close_threads();
        *self.timeline_drawn.borrow_mut() = Drawn::default();
        let room = self.room.take()?;
        let id = room.id.clone();
        let received = room.messages.ready().is_some() || !room.closed.is_empty();
        if received {
            let room = room.received();
            (self.left).insert(id.clone(), LeftRoom { room, anchor });
        }
        Some(id)
    }

    fn stand_back(&mut self, back: BackAt, cx: &mut Context<Self>) {
        let aim = match back.anchor.filter(|_| !self.opens_latest) {
            Some(anchor) => crate::Aim::Anchor(anchor.id, anchor.offset),
            None => crate::Aim::End,
        };
        self.timeline_drawn.borrow_mut().aim = Some(aim);
        room_of(self).settle();
        self.hear_since(cx);
        cx.notify();
    }

    fn hear_since(&mut self, cx: &mut Context<Self>) {
        room_of(self).behind = true;
        let answered_by_the_question = self.questions_answered;
        if !answered_by_the_question {
            self.reread_rows(cx);
        }
    }

    pub(crate) fn hear_rows_above(&mut self, from: u64, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let behind = std::mem::take(&mut room.behind);
        let above: Option<(u64, u64)> = (room.messages.ready())
            .filter(|_| behind)
            .map(|rows| &rows[..rows.partition_point(|row| row.seq < from)])
            .and_then(|above| Some((above.first()?.seq, above.last()?.seq)));
        let Some(span) = above else { return };
        self.catch_ups_asked += 1;
        self.read_span(span, self.catch_ups_asked, cx);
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
            self.open_at(id, anchor.seq, cx);
            if let (Some(room), Some(threads)) = (&mut self.room, threads) {
                room.threads = threads;
            }
        }
        self.timeline_drawn.borrow_mut().aim = Some(crate::Aim::Anchor(anchor.id, anchor.offset));
        !held
    }

    /// The open room, read again after this reader's own op or for another reader.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.changed(Heard::Whole, cx);
    }

    /// A block wrote the open room: what it shows is read again where the
    /// block wrote what it reads, as the program declares it; `Whole`, a
    /// reopened node link, reads everything again.
    pub(crate) fn changed(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        self.check_deliveries(cx);
        if self.names.failed().is_some() {
            self.load_names(cx);
        }
        self.reread_head(heard, cx);
        self.reread_access(heard, cx);
        self.reread_afar(heard, cx);
        self.reread_switches(heard, cx);
        self.reread_seal(heard, cx);
        self.reread_filter(heard, cx);
        let refused = self.room.as_ref().map(|room| {
            let failed = (room.threads.values()).filter(|thread| thread.replies.failed().is_some());
            let threads: Vec<u64> = failed.map(|thread| thread.root).collect();
            (room.messages.failed().is_some(), threads)
        });
        self.refresh_room(heard, cx);
        if let Some((rows, threads)) = refused {
            if rows {
                self.retry_read(Pane::Timeline, cx);
            } else {
                for root in threads {
                    self.retry_read(Pane::Thread(root), cx);
                }
            }
        }
    }

    pub(crate) fn load_stored(&mut self, cx: &mut Context<Self>) {
        let read = queries::stored(cx.host());
        cx.land(read, |chat, read, cx| match read {
            Ok(stored) => {
                if chat.stored != stored {
                    chat.stored_landed(stored, cx);
                }
            }
            Err(refusal) => cx.log_refused("the renamed programs", &refusal),
        })
        .detach();
    }

    // The names moved: a room kept under another name than it was followed under is followed and
    // read again.
    fn stored_landed(
        &mut self,
        stored: conversations_contract::view::Stored,
        cx: &mut Context<Self>,
    ) {
        let kept = |chat: &Self| {
            let at = chat
                .room
                .as_ref()
                .map(|room| crate::place::address(&room.id));
            at.map(|at| chat.stored.address(&at))
        };
        let was = kept(self);
        self.stored = stored;
        cx.notify();
        self.follow_quotes(cx);
        let moved = kept(self) != was;
        if moved {
            self.follow_room(cx);
            self.refresh(cx);
        }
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
            conversations_contract::view::messages_written(
                heard.keys(),
                &crate::place::address(&id),
                &self.stored,
            )
        });
        let told = !heard.whole();
        let rows_answered = told && room.rows_relied_on();
        let threads_answered: BTreeSet<u64> = (room.threads.values())
            .filter(|thread| told && thread.relied_on())
            .map(|thread| thread.root)
            .collect();
        let page = PageRequest::every();
        let reread = match landed {
            true => room
                .messages
                .ready()
                .and_then(|rows| Some((rows.first()?.seq, rows.last()?.seq)))
                .filter(|(first, last)| {
                    touched(&conversations_contract::ask::MessagesAroundAt {
                        at: crate::place::address(&id),
                        seq: first.midpoint(*last),
                        viewer: viewer.clone(),
                        page: page.clone(),
                    })
                })
                .map(|_| Reread::Span),
            false => touched(&conversations_contract::ask::Roots {
                at: crate::place::address(&id),
                viewer: viewer.clone(),
                page: page.clone(),
            })
            .then_some(Reread::Tail),
        };
        let catch_up = match reread {
            Some(Reread::Tail) => written
                .clone()
                .map(|written| room.uncovered(written, rows_answered, &threads_answered)),
            Some(Reread::Span) | None => None,
        };
        let rows_again = match reread {
            Some(Reread::Tail) => written.is_none(),
            Some(Reread::Span) => !rows_answered,
            None => false,
        };
        if rows_again {
            self.reread_rows(cx);
        }
        let saved = (self.my_account()).map(|me| {
            let kept = self.stored.resource(&crate::place::resource(&id));
            conversations_contract::tables::SAVED_AT.key(&(me, kept.key()))
        });
        let saved_again = saved.is_some_and(|saved| {
            heard.whole() || heard.keys().iter().any(|key| key.starts_with(&saved))
        });
        if saved_again {
            self.read_saved(cx);
        }
        let open: Vec<u64> = (self.room.iter())
            .flat_map(|room| room.threads.keys().copied())
            .collect();
        if let Some(written) = catch_up {
            self.catch_up(written, cx);
        }
        for root in open {
            let replied = match (&written, landed) {
                (Some(written), false) => written.replies.iter().any(|(at, _)| *at == root),
                _ => true,
            };
            let asked = conversations_contract::ask::Thread {
                resource: crate::place::resource(&id),
                root_seq: root,
                viewer: viewer.clone(),
                page: page.clone(),
            };
            let thread_again = replied && touched(&asked) && !threads_answered.contains(&root);
            if thread_again {
                self.reread_thread(root, written.is_some(), cx);
            }
        }
    }

    pub(crate) fn reread_rows(&mut self, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let screenful = screenful(cx);
        let Some(room) = &mut self.room else { return };
        let id = room.id.clone();
        if room.messages.is_idle() {
            return;
        }
        let held = room.rows_held();
        if room.landed {
            let edges = (room.messages.ready())
                .and_then(|rows| Some((rows.first()?.seq, rows.last()?.seq)));
            let Some(edges) = edges else { return };
            let rows = queries::span(cx.host(), id, edges, viewer, held);
            room.rereading = Some(cx.land(rows, |chat, rows, cx| {
                let room = room_of(chat);
                match rows {
                    Ok(rows) => {
                        let moved = room.messages.ready().map(|held| &**held) != Some(&rows);
                        if moved {
                            room.note_counts(&rows);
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
        let stored = self.stored.clone();
        let rows = queries::roots(cx.host(), id, viewer, None, shown, stored, held);
        room.rereading_all = true;
        room.rereading = Some(cx.land(rows, |chat, rows, cx| {
            let room = room_of(chat);
            room.rereading_all = false;
            match rows {
                Ok((rows, has_older)) => {
                    let moved = room.messages.ready().map(|held| &**held) != Some(&rows)
                        || room.has_older != has_older;
                    if moved {
                        room.has_older = has_older;
                        room.note_counts(&rows);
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
        let held = thread.rows_held();
        let replies = queries::thread(cx.host(), id, root, viewer, after, held);
        thread.rereading = Some(cx.land(replies, move |chat, replies, cx| {
            let room = room_of(chat);
            let Some(thread) = room.threads.get_mut(&root) else {
                return;
            };
            match replies {
                Ok(page) => {
                    let marks = thread_marked(&page);
                    let root_moved = thread.answered(page.root);
                    let (fresh, next) = (page.replies, page.next);
                    let replies: Vec<MsgRow> = match newest {
                        Some(newest) => {
                            let since = fresh.into_iter().filter(|reply| reply.seq > newest);
                            thread.merged_replies(since)
                        }
                        None => fresh,
                    };
                    let moved = thread.replies.ready().map(|held| &**held) != Some(&replies)
                        || thread.next != next;
                    if moved {
                        thread.replies = Loadable::Ready(replies.into());
                        thread.has_more = next.is_some();
                        thread.next = next;
                    }
                    room.landed_some(moved || root_moved, marks, cx);
                }
                Err(refusal) => cx.log_refused("the thread", &refusal),
            }
        }));
    }

    // What a block wrote of the open room, read again and nothing more: each
    // row it holds, in the room or its thread, that `written` names (a span
    // at a time), and the newest page when a root came past its newest row.
    // A read still out when the room is left is the kept room's to make.
    fn catch_up(&mut self, mut written: Written, cx: &mut Context<Self>) {
        let first = screenful(cx);
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        let wrote_here = written != Written::default();
        if wrote_here {
            written.merge(std::mem::take(&mut room.unread));
        }
        let held: BTreeSet<u64> = room.held_rows().map(|row| row.seq).collect();
        let timeline_read = !room.messages.is_idle();
        let newest = room.messages.ready().and_then(|rows| rows.last());
        let newest = newest.map_or(0, |row| row.seq);
        let added: BTreeSet<u64> = written.replies.iter().map(|(_, reply)| *reply).collect();
        let past = |seq: &u64| *seq > newest && !added.contains(seq);
        let past_the_newest = written.roots || written.seqs.iter().any(past);
        let newer = timeline_read && past_the_newest;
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
                viewer,
                None,
                first,
                self.stored.clone(),
                room.rows_held(),
            );
            let room_id = id.clone();
            cx.land(rows, move |chat, rows, cx| {
                let Some(room) = chat.room.as_mut().filter(|room| room.id == room_id) else {
                    return;
                };
                match rows {
                    Ok((fresh, has_older)) => room.tail_landed(fresh, has_older, asked, first, cx),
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
            self.read_span(span, asked, cx);
        }
    }

    fn read_span(&mut self, span: (u64, u64), asked: u64, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        room.reading += 1;
        let id = room.id.clone();
        let held = (room.held_rows())
            .filter(|row| (span.0..=span.1).contains(&row.seq))
            .collect();
        let rows = queries::span(cx.host(), id.clone(), span, viewer, held);
        cx.land(rows, move |chat, rows, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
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

    fn keep_thread(&mut self, root: u64) -> Option<KeptThread> {
        let anchor = self.anchor(Pane::Thread(root));
        let thread = self.room.as_mut()?.threads.remove(&root)?;
        let Loadable::Ready(replies) = thread.replies else {
            return None;
        };
        Some(KeptThread {
            root,
            root_row: thread.root_row.into_inner(),
            replies: replies.into_inner(),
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
            return self.filter_more(cx);
        }
        match self.room.as_ref().is_some_and(|room| room.landed) {
            true => self.page_landed(Side::Older, cx),
            false => self.page_roots(cx),
        }
    }

    fn page_roots(&mut self, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let page = screenful(cx);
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
            RowsHeld::default(),
        );
        let task = cx.land(older, move |chat, result, cx| {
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
                    room.rows_question = None;
                    room.read_marks_of(marks, cx);
                }
                Err(refusal) => room.older_failed = Some(design::sentence(&refusal)),
            }
        });
        room.older = Some(task);
    }

    fn page_landed(&mut self, side: Side, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let screenful = screenful(cx);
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
        let task = cx.land(page, move |chat, result, cx| {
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
                chat.reached_head();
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

    fn reached_head(&mut self) {
        let Some(room) = &mut self.room else { return };
        room.live();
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
        let at_foot = event.visible_range.end >= event.count;
        let page = screenful(cx);
        let moved = self.drawn(pane).borrow().shown != event.visible_range;
        let was = std::mem::replace(
            &mut self.drawn(pane).borrow_mut().shown,
            event.visible_range.clone(),
        );
        if moved {
            cx.notify();
        }
        match pane {
            Pane::Timeline => {
                let Some(room) = &mut self.room else { return };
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
                let drawn_whole = event.count == drawn.keys.len();
                let stood = (drawn.keys.get(event.visible_range.start..))
                    .filter(|_| drawn_whole)
                    .and_then(|below| below.iter().find_map(|key| room.seq_of(key)));
                let shown_to = (drawn.keys.get(..event.visible_range.end))
                    .filter(|_| drawn_whole)
                    .and_then(|above| above.iter().rev().find_map(|key| room.seq_of(key)));
                let both =
                    was.start.max(event.visible_range.start)..was.end.min(event.visible_range.end);
                let stays: BTreeSet<u64> = (drawn.keys.get(both).into_iter().flatten())
                    .filter_map(|key| room.seq_of(key))
                    .collect();
                drop(drawn);
                room.counted.retain(|seq| stays.contains(seq));
                if stood.is_some_and(|stood| room.hold_from(stood, page)) {
                    cx.notify();
                }
                let kept_below = shown_to.and_then(|shown_to| room.held_past(shown_to, page));
                if room.landed && at_foot {
                    self.page_landed(Side::Newer, cx);
                }
                if let Some(kept) = kept_below {
                    self.hold_to(kept, cx);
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

    fn hold_to(&mut self, kept: u64, cx: &mut Context<Self>) {
        let anchor = self.anchor(Pane::Timeline);
        let Some(room) = &mut self.room else { return };
        let was_at_head = !room.landed;
        room.keep_to(kept);
        if was_at_head {
            self.timeline_drawn.borrow_mut().aim =
                anchor.map(|anchor| crate::Aim::Anchor(anchor.id, anchor.offset));
        }
        cx.notify();
    }

    /// The thread under `root`, read and shown; the keys stay where they
    /// are.
    pub(crate) fn open_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        self.load_thread(root, false, 0, cx);
    }

    /// The thread under `root`, its reply field taking the keys once it
    /// can be typed in.
    pub(crate) fn reply_in_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        self.load_thread(root, true, 0, cx);
    }

    pub(crate) fn toggle_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        if let Some(room) = &mut self.room {
            room.counted.remove(&root);
        }
        match self.thread(root).is_some() {
            true => self.close_thread(root),
            false => self.open_thread(root, cx),
        }
        cx.notify();
    }

    // `target`: the reply a link opened the thread on, 0 for none
    fn load_thread(&mut self, root: u64, reply: bool, target: u64, cx: &mut Context<Self>) {
        self.menu = None;
        self.copy = None;
        let asks = self.reads.hears && self.alone() != Some(root);
        let Some(room) = self.room.as_ref().filter(|_| asks) else {
            return self.read_thread(root, reply, target, cx);
        };
        let at = crate::place::address(&room.id);
        let Ok(body) = borsh::to_vec(&conversations_contract::frame::ThreadOpen { at, root })
        else {
            return;
        };
        let kind = conversations_contract::frame::THREAD_OPEN.to_owned();
        let asked = cx
            .host()
            .ask::<view::methods::FrameAsk>(view::methods::FrameAsking { kind, body });
        cx.land(asked, move |chat, answered, cx| {
            let opened = (answered.ok())
                .and_then(|body| {
                    conversations_contract::frame::decode::<
                        conversations_contract::frame::ThreadOpened,
                    >(&body)
                })
                .is_some_and(|opened| {
                    opened == conversations_contract::frame::ThreadOpened::Opened
                });
            if !opened {
                chat.read_thread(root, reply, target, cx);
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn settle_flat_replies(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.room.as_ref().filter(|_| self.flat()) else {
            return;
        };
        let drawn = self.timeline_drawn.borrow();
        let keys = drawn.keys.as_slice();
        let on_screen = &keys[drawn.shown.start.min(keys.len())..drawn.shown.end.min(keys.len())];
        let roots: Vec<u64> = (room.messages.ready().into_iter().flatten())
            .filter(|row| row.thread.is_none() && row.reply_count > 0)
            .filter(|row| !room.threads.contains_key(&row.seq))
            .filter(|row| on_screen.contains(&row.message_id))
            .map(|row| row.seq)
            .collect();
        drop(drawn);
        for root in roots {
            self.read_thread(root, false, 0, cx);
        }
    }

    fn read_thread(&mut self, root: u64, reply: bool, target: u64, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let open = self.keep_thread(root);
        let Some(room) = &mut self.room else { return };
        let kept = open.or_else(|| room.closed.remove(&root));
        let id = room.id.clone();
        let shows_the_target = |kept: &KeptThread| {
            let held = kept.replies.iter().any(|reply| reply.seq == target);
            target == 0 || held
        };
        let kept = match kept {
            Some(kept) if shows_the_target(&kept) => {
                return self.restore_thread(kept, reply, target, cx);
            }
            kept => kept,
        };
        let held = match &kept {
            Some(kept) => kept.root_row.iter().chain(&kept.replies).collect(),
            None => (room.messages.ready().into_iter().flatten())
                .filter(|row| row.seq == root)
                .collect(),
        };
        let thread = Thread {
            root,
            target,
            ..Thread::default()
        };
        room.threads.insert(root, thread);
        let handle = cx.spawn(async move |this, cx| {
            let host = cx.host();
            let result = queries::thread(host, id.clone(), root, viewer, None, held).await;
            let _ = this.update_in(cx, |chat, window, cx| {
                cx.notify();
                let Some(thread) = chat.room.as_mut().and_then(|r| r.threads.get_mut(&root)) else {
                    return;
                };
                match result {
                    Ok(page) => {
                        let marks = thread_marked(&page);
                        thread.answered(page.root);
                        thread.replies = Loadable::Ready(page.replies.into());
                        thread.has_more = page.next.is_some();
                        thread.next = page.next;
                        room_of(chat).settle();
                        room_of(chat).read_marks_of(marks, cx);
                        if let Some(thread) = chat.thread(root).filter(|_| target == 0) {
                            thread.drawn.borrow_mut().aim.get_or_insert(crate::Aim::End);
                        }
                        chat.seek(root, cx);
                        if reply {
                            chat.focus_reply(root, window);
                        }
                    }
                    Err(refusal) => thread.replies = Loadable::Failed(refusal),
                }
            });
        });
        let Some(thread) = self.room.as_mut().and_then(|r| r.threads.get_mut(&root)) else {
            return;
        };
        thread.replies = Loadable::Loading(handle);
    }

    fn focus_reply(&mut self, root: u64, window: &mut Window) {
        if !self.may_write() {
            return;
        }
        let key = Target::Post {
            channel: self.room_id(),
            thread: Some(root),
        }
        .key();
        crate::composer::focus(window, &key);
    }

    fn restore_thread(
        &mut self,
        kept: KeptThread,
        reply: bool,
        target: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(room) = &mut self.room else { return };
        let root = kept.root;
        let aim = match kept.anchor {
            Some(anchor) => crate::Aim::Anchor(anchor.id, anchor.offset),
            None => crate::Aim::End,
        };
        let drawn = Drawn {
            aim: Some(aim).filter(|_| target == 0),
            ..Drawn::default()
        };
        let thread = Thread {
            root,
            target,
            root_row: kept.root_row.into(),
            replies: Loadable::Ready(kept.replies.into()),
            has_more: kept.has_more,
            next: kept.next,
            drawn: std::cell::RefCell::new(drawn),
            ..Thread::default()
        };
        room.threads.insert(root, thread);
        room.settle();
        cx.notify();
        self.seek(root, cx);
        let answered_by_the_question = self.questions_answered;
        if !answered_by_the_question {
            self.reread_thread(root, false, cx);
        }
        if reply {
            cx.spawn(async move |this, cx| {
                let _ = this.update_in(cx, |chat, window, _| chat.focus_reply(root, window));
            })
            .detach();
        }
    }

    pub(crate) fn before_first(&self, pane: Pane, at: usize) -> bool {
        let Some(room) = &self.room else { return false };
        match pane {
            Pane::Timeline => {
                at == 0 && room.has_older && room.older.is_none() && room.older_failed.is_none()
            }
            Pane::Thread(_) => false,
        }
    }

    pub(crate) fn reached_first(&mut self, pane: Pane, cx: &mut Context<Self>) {
        match pane {
            Pane::Timeline => self.load_older(cx),
            Pane::Thread(_) => {}
        }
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
        let nothing = RowsHeld::default();
        let more = queries::thread(cx.host(), id, root, viewer, after, nothing);
        thread.paging = Some(cx.land(more, move |chat, result, cx| {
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
                Ok(page) => {
                    let seeking = !thread.reached();
                    let marks = thread_marked(&page);
                    thread.answered(page.root);
                    let (more, next) = (page.replies, page.next);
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
        if self.landed_on_head() {
            self.reached_head();
        }
        cx.notify();
        true
    }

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

    pub(crate) fn close_thread(&mut self, root: u64) {
        let stood = self.anchor(Pane::Timeline);
        let kept = self.keep_thread(root);
        if let (Some(room), Some(kept)) = (&mut self.room, kept) {
            room.closed.insert(root, kept);
        }
        if let Some(stood) = stood {
            self.timeline_drawn.borrow_mut().aim = Some(crate::Aim::Anchor(stood.id, stood.offset));
        }
        let pane = Pane::Thread(root);
        if self.menu.as_ref().is_some_and(|menu| menu.pane == pane) {
            self.menu = None;
        }
        if self.copy.is_some_and(|copy| copy.pane == pane) {
            self.copy = None;
        }
    }

    pub(crate) fn close_threads(&mut self) {
        self.close_threads_where(|_| true);
    }

    fn close_threads_but(&mut self, kept: u64) {
        self.close_threads_where(|root| root != kept);
    }

    fn close_threads_where(&mut self, closes: impl Fn(u64) -> bool) {
        let open = self
            .room
            .iter()
            .flat_map(|room| room.threads.keys().copied());
        let roots: Vec<u64> = open.filter(|root| closes(*root)).collect();
        for root in roots {
            self.close_thread(root);
        }
    }

    /// Whether the room landed on its newest root, its window holding the
    /// room's head as `channels` names it. The host draws the last row at
    /// the list's foot either way, so such a room is the room at its head:
    /// nothing newer to page to, nothing to jump to. A landing with newer
    /// roots below it stays one, since only the host knows whether they fit
    /// on the screen.
    fn landed_on_head(&self) -> bool {
        let Some(room) = self.room.as_ref().filter(|room| room.landed) else {
            return false;
        };
        let Some(rows) = room.messages.ready() else {
            return false;
        };
        let head = self.head;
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

    fn head_asked(&self) -> Option<conversations_contract::ask::Heads> {
        let room = self.room.as_ref()?;
        let at = crate::place::address(&room.id);
        let whole_resource = at.anchor.is_empty();
        whole_resource.then(|| conversations_contract::ask::Heads {
            resources: vec![at.resource],
        })
    }

    fn access_asked(&self) -> Option<conversations_contract::ask::Access> {
        let room = self.room.as_ref()?;
        Some(conversations_contract::ask::Access {
            resource: crate::place::resource(&room.id),
        })
    }

    pub(crate) fn read_room_gates(&mut self, cx: &mut Context<Self>) {
        self.read_access(cx);
        self.read_afar(cx);
        self.read_switches(cx);
        self.read_seal(cx);
    }

    fn read_access(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.access_asked() else {
            return;
        };
        let id = self.room_id();
        let read = cx.host().query(asked);
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            keep(&mut room.access, read, "who may read and post here", cx);
        })
        .detach();
    }

    fn afar_asked(&self) -> Option<conversations_contract::ask::Nameable> {
        let room = self.room.as_ref()?;
        let accounts: Vec<u64> = self.names.ready()?.foreigners().collect();
        if accounts.is_empty() {
            return None;
        }
        Some(conversations_contract::ask::Nameable {
            resource: crate::place::resource(&room.id),
            accounts,
        })
    }

    fn read_afar(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.afar_asked() else {
            return;
        };
        let id = self.room_id();
        let read = cx.host().query(asked);
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            let seated = read.map(|numbers| {
                (numbers.into_iter())
                    .map(chat_contract::Principal::Account)
                    .collect()
            });
            let offered = room.afar_offered().to_vec();
            let refused = room.afar.keep(seated);
            let offers_otherwise = room.afar_offered() != offered;
            if offers_otherwise {
                cx.notify();
            }
            if let Some(refusal) = refused {
                cx.log_refused("the room's people elsewhere", &refusal);
            }
        })
        .detach();
    }

    /// The names landed: who of another network may be named here is asked by them.
    pub(crate) fn names_moved(&mut self, cx: &mut Context<Self>) {
        let unread = self.room.as_ref().is_some_and(|room| room.afar.is_idle());
        if unread {
            self.read_afar(cx);
        }
    }

    fn reread_afar(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let unread = self.room.as_ref().is_some_and(|room| room.afar.is_idle());
        let moved = self.afar_asked().is_some_and(|asked| heard.touches(&asked));
        let reads = unread || moved;
        if reads {
            self.read_afar(cx);
        }
    }

    fn reread_access(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let moved = self
            .access_asked()
            .is_some_and(|asked| heard.touches(&asked));
        if moved {
            self.read_access(cx);
        }
    }

    fn switches_asked(&self) -> Option<conversations_contract::ask::Switches> {
        let room = self.room.as_ref()?;
        Some(conversations_contract::ask::Switches {
            program: crate::place::resource(&room.id).program,
        })
    }

    fn read_switches(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.switches_asked() else {
            return;
        };
        let id = self.room_id();
        let read = cx.host().query(asked);
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            keep(&mut room.switches, read, "the program's switches", cx);
        })
        .detach();
    }

    fn reread_switches(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let moved = self
            .switches_asked()
            .is_some_and(|asked| heard.touches(&asked));
        if moved {
            self.read_switches(cx);
        }
    }

    pub(crate) fn takes_thread_replies(&self) -> bool {
        let Some(room) = &self.room else {
            return false;
        };
        match &room.switches {
            Loadable::Ready(switches) | Loadable::Reloading(switches, _) => {
                !switches.contains(&(conversations_contract::Switch::Threads, false))
            }
            Loadable::Failed(_) => conversations_contract::Switch::Threads.default_on(),
            Loadable::Idle | Loadable::Loading(_) => false,
        }
    }

    fn seal_asked(
        &self,
    ) -> Option<(
        conversations_contract::ask::Group,
        conversations_contract::ask::Sealing,
    )> {
        let room = self.room.as_ref()?;
        let resource = crate::place::resource(&room.id);
        let group = conversations_contract::ask::Group {
            resource: resource.clone(),
        };
        let sealing = conversations_contract::ask::Sealing {
            resources: vec![resource],
        };
        Some((group, sealing))
    }

    fn read_seal(&mut self, cx: &mut Context<Self>) {
        let Some((group, sealing)) = self.seal_asked() else {
            return;
        };
        let id = self.room_id();
        let resource = crate::place::resource(&id);
        let host = cx.host();
        let read = async move {
            let grouped = host.query(group).await?.is_some();
            let sealed_rooms = host.query(sealing).await?;
            let sealed_to_peers = (sealed_rooms.iter()).any(|(room, _)| *room == resource);
            Ok::<bool, Error>(grouped || sealed_to_peers)
        };
        cx.land(read, move |chat, read, cx| {
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            keep(&mut room.sealed, read, "whether the room is sealed", cx);
        })
        .detach();
    }

    fn reread_seal(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let moved = self
            .seal_asked()
            .is_some_and(|(group, sealing)| heard.touches(&group) || heard.touches(&sealing));
        if moved {
            self.read_seal(cx);
        }
    }

    pub(crate) fn read_head(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.head_asked() else {
            self.head = None;
            return;
        };
        let id = self.room_id();
        let read = cx.host().query(asked);
        cx.land(read, move |chat, read, cx| {
            if chat.room_id() != id {
                return;
            }
            match read {
                Ok(heads) => chat.head_arrived(heads.first().map(|(_, head)| *head), cx),
                Err(refusal) => cx.log_refused("the conversation's head", &refusal),
            }
        })
        .detach();
    }

    fn reread_head(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let moved = self.head_asked().is_some_and(|asked| heard.touches(&asked));
        if moved {
            self.read_head(cx);
        }
    }

    fn head_arrived(&mut self, head: Option<u64>, cx: &mut Context<Self>) {
        let fell_behind = self.window_fell_behind(head);
        self.head = head;
        let landed_on_head = self.landed_on_head();
        if let Some(room) = self.room.as_mut().filter(|_| landed_on_head) {
            room.live();
        }
        if landed_on_head {
            cx.notify();
        }
        if fell_behind {
            self.page_landed(Side::Newer, cx);
        }
    }

    fn window_fell_behind(&self, head: Option<u64>) -> bool {
        let Some(room) = self.room.as_ref().filter(|room| room.landed) else {
            return false;
        };
        let Some(last) = room.messages.ready().and_then(|rows| rows.last()) else {
            return false;
        };
        let was_held = self.head.is_some_and(|was| last.seq >= was);
        let moved_past = head.is_some_and(|now| now > last.seq);
        was_held && moved_past
    }

    pub(crate) fn room_id(&self) -> String {
        self.room
            .as_ref()
            .map(|room| room.id.clone())
            .unwrap_or_default()
    }

    /// The window's title: the open room as its header names it, `#name`
    /// for a channel, the peer for a direct room; empty while the name is
    /// still out, never the room's id. Sent when it changes.
    pub(crate) fn settle_title(&mut self, cx: &mut Context<Self>) {
        let title = (self.room.as_ref())
            .and_then(|room| self.named(&room.id).map(str::to_owned))
            .unwrap_or_default();
        if self.title.as_deref() != Some(title.as_str()) {
            cx.host().notify::<HostTitle>(title.clone());
            self.title = Some(title);
        }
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
    fn relied_on(&self) -> bool {
        self.question.as_ref().is_some_and(PageQuestion::relied_on)
    }

    pub(crate) fn rows(&self) -> impl Iterator<Item = &MsgRow> {
        let replies = self.replies.ready().into_iter().flatten();
        self.root_row.iter().chain(replies)
    }

    pub(crate) fn rows_held(&self) -> RowsHeld {
        self.rows().collect()
    }

    pub(crate) fn answered(&mut self, root_row: Option<MsgRow>) -> bool {
        let moved = *self.root_row != root_row;
        if moved {
            *self.root_row = root_row;
        }
        moved
    }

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
    pub(crate) fn afar_offered(&self) -> &[chat_contract::Principal] {
        self.afar.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn rows_held(&self) -> RowsHeld {
        self.messages.ready().into_iter().flatten().collect()
    }

    fn received(self) -> Room {
        let messages = match self.messages {
            Loadable::Ready(rows) | Loadable::Reloading(rows, _) => Loadable::Ready(rows),
            Loadable::Idle | Loadable::Loading(_) | Loadable::Failed(_) => Loadable::Idle,
        };
        Room {
            id: self.id,
            access: self.access,
            afar: self.afar,
            switches: self.switches,
            sealed: self.sealed,
            messages,
            has_older: self.has_older,
            in_channel: self.in_channel,
            placement_asked: self.placement_asked,
            saved: self.saved,
            read_to: self.read_to,
            landed: self.landed,
            at_tail: self.at_tail,
            reactors: self.reactors,
            closed: self.closed,
            ..Room::default()
        }
    }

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
        let kept = self
            .opened_roots()
            .next()
            .map_or(kept, |root| kept.min(root));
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

    pub(crate) fn held_past(&self, shown_to: u64, page: usize) -> Option<u64> {
        let rows = self.messages.ready()?;
        let below: Vec<u64> = (rows.iter())
            .skip_while(|row| row.seq <= shown_to)
            .filter(|row| self.in_timeline(row))
            .map(|row| row.seq)
            .collect();
        if below.len() <= 2 * page {
            return None;
        }
        let kept = below[page.saturating_sub(1)];
        let kept = (self.opened_roots().next_back()).map_or(kept, |root| kept.max(root));
        let newest = rows.last()?.seq;
        (newest > kept).then_some(kept)
    }

    pub(crate) fn keep_to(&mut self, kept: u64) {
        let Some(rows) = self.messages.ready_mut() else {
            return;
        };
        let staying = rows.partition_point(|row| row.seq <= kept);
        rows.truncate(staying);
        self.landed = true;
        self.at_tail = false;
        self.target = 0;
        self.read_to = 0;
        self.newer = None;
        self.settle();
    }

    fn opened_roots(&self) -> impl DoubleEndedIterator<Item = u64> + '_ {
        let place_opens_threads = crate::place::threads(&self.id);
        (self.threads.keys().copied()).filter(move |_| place_opens_threads)
    }

    pub(crate) fn held_rows(&self) -> impl Iterator<Item = &MsgRow> {
        let listed = self.messages.ready().into_iter().flatten();
        let in_threads_alone = (self.threads.values())
            .flat_map(Thread::rows)
            .filter(move |row| !self.lists(row.seq));
        listed.chain(in_threads_alone).chain(self.pending.iter())
    }

    pub(crate) fn lists(&self, seq: u64) -> bool {
        let listed = self.messages.ready();
        listed.is_some_and(|rows| rows.binary_search_by_key(&seq, |row| row.seq).is_ok())
    }

    fn keep_only(&mut self, held: &BTreeSet<u64>) {
        self.row_read_at.retain(|seq, _| held.contains(seq));
        self.reactors.retain(|seq, _| held.contains(seq));
        self.in_channel.retain(|seq| held.contains(seq));
        self.placement_asked.retain(|seq| held.contains(seq));
        self.counted.retain(|seq| held.contains(seq));
    }

    pub(crate) fn in_timeline(&self, row: &MsgRow) -> bool {
        row.thread.is_none() || self.in_channel.contains(&row.seq)
    }

    /// Fresh rows landed or a send was held: a pending send the index
    /// serves leaves, so the room never lists a message twice.
    pub(crate) fn settle(&mut self) {
        let flat_place = !crate::place::threads(&self.id);
        let roots_held_in_a_flat_place: Option<BTreeSet<u64>> = (self.messages.ready())
            .filter(|_| flat_place)
            .map(|rows| rows.iter().map(|row| row.seq).collect());
        if let Some(roots) = roots_held_in_a_flat_place {
            self.threads.retain(|root, _| roots.contains(root));
        }
        let shown = |pending: &MsgRow, rows: Option<&Stamped<Vec<MsgRow>>>| {
            rows.is_some_and(|rows| {
                rows.iter().any(|row| {
                    row.message_id == pending.message_id
                        && row.author == pending.author
                        && row.root_key == pending.root_key
                        && row.thread == pending.thread
                })
            })
        };
        let messages = self.messages.ready();
        self.pending.retain(|p| {
            let replies = p
                .thread
                .and_then(|root| self.threads.get(&root))
                .and_then(|thread| thread.replies.ready());
            let indexed = shown(p, messages) || shown(p, replies);
            if indexed {
                self.indexed.insert(p.message_id.clone());
            }
            !indexed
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
        page: usize,
        cx: &mut Context<Conversation>,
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
        self.note_counts(&fresh);
        let Some(rows) = self.messages.ready_mut() else {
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
        let newest = (self.messages.ready())
            .and_then(|rows| rows.last())
            .map(|row| row.seq);
        let trimmed_above =
            self.at_tail && newest.is_some_and(|newest| self.hold_from(newest, page));
        self.landed_some(moved || trimmed_above, marks, cx);
    }

    // The held messages whose reply count `fresh` changes: their new count arrives when drawn,
    // once, until the row leaves the screen or its thread opens or closes.
    fn note_counts(&mut self, fresh: &[MsgRow]) {
        let held = self.messages.ready().into_iter().flatten();
        let moved = held.filter(|row| {
            let new = fresh.iter().find(|new| new.seq == row.seq);
            new.is_some_and(|new| new.reply_count != row.reply_count)
        });
        self.counted.extend(moved.map(|row| row.seq));
    }

    // Rows read again by seq: each one held, in the room or its thread,
    // takes its fresh copy.
    fn rows_landed(&mut self, fresh: Vec<MsgRow>, asked: u64, cx: &mut Context<Conversation>) {
        let fresh = self.newest_reads(fresh, asked);
        self.note_counts(&fresh);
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
        for thread in self.threads.values_mut() {
            let fresh_root = (thread.root_row.as_ref())
                .and_then(|held| fresh.iter().find(|new| new.seq == held.seq));
            let root_moved = fresh_root.is_some_and(|new| thread.root_row.as_ref() != Some(new));
            if root_moved {
                *thread.root_row = fresh_root.cloned();
            }
            moved |= root_moved;
        }
        self.landed_some(moved, marked(&fresh), cx);
    }

    pub(crate) fn landed_some(
        &mut self,
        moved: bool,
        marks: Marked,
        cx: &mut Context<Conversation>,
    ) {
        let pending = self.pending.len();
        self.settle();
        if moved || self.pending.len() != pending {
            cx.notify();
        }
        self.read_marks_of(marks, cx);
    }

    pub(crate) fn read_marks_of(&mut self, marks: Marked, cx: &mut Context<Conversation>) {
        self.read_reactors_of(marks.reacted, cx);
        self.read_placement(cx);
    }

    fn hold_shown_replies(&mut self, replies: Vec<MsgRow>, cx: &mut Context<Conversation>) {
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

    fn read_placement(&mut self, cx: &mut Context<Conversation>) {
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
    fn read_reactors_of(&mut self, seqs: Vec<u64>, cx: &mut Context<Conversation>) {
        if seqs.is_empty() {
            return;
        }
        if relied_on(&self.reactors_question) {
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
    pub(crate) fn landed_rows(&mut self, moved: bool, cx: &mut Context<Conversation>) {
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

    pub(crate) fn read_marks(&mut self, cx: &mut Context<Conversation>) {
        self.read_reactors(cx);
        self.read_placement(cx);
    }

    // Who chose each reaction on the rows shown, room and thread: read
    // again each time rows land, kept until the next read lands.
    fn read_reactors(&mut self, cx: &mut Context<Conversation>) {
        let answered = relied_on(&self.reactors_question);
        let reacted = !self.reacted_seqs().is_empty();
        let the_question_answers = answered && reacted;
        if the_question_answers {
            return;
        }
        self.read_all_reactors(cx);
    }

    pub(crate) fn reacted_seqs(&self) -> Vec<u64> {
        reacted(self.held_rows())
    }

    pub(crate) fn read_all_reactors(&mut self, cx: &mut Context<Conversation>) {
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

pub(crate) fn marked<'a>(rows: impl IntoIterator<Item = &'a MsgRow>) -> Marked {
    Marked {
        reacted: reacted(rows),
    }
}

fn thread_marked(page: &queries::ThreadPage) -> Marked {
    marked(page.root.iter().chain(&page.replies))
}

// The seqs of `rows` that carry a reaction: who chose them is read.
fn reacted<'a>(rows: impl IntoIterator<Item = &'a MsgRow>) -> Vec<u64> {
    let reacted = rows.into_iter().filter(|row| !row.reactions.is_empty());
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

pub(crate) fn room_of(chat: &mut Conversation) -> &mut Room {
    chat.room.get_or_insert_default()
}

pub(crate) fn thread_of(chat: &mut Conversation, root: u64) -> &mut Thread {
    match chat
        .room
        .as_mut()
        .and_then(|room| room.threads.get_mut(&root))
    {
        Some(thread) => thread,
        None => &mut chat.answers_after_a_thread_closed,
    }
}

struct BackAt {
    anchor: Option<Anchor>,
    landed: bool,
}

enum Landing {
    Stood,
    Newest,
    ThreadAlone,
    Link(u64),
    Routed(u64),
}

impl Landing {
    fn seq(&self) -> u64 {
        match self {
            Landing::Stood | Landing::Newest | Landing::ThreadAlone => 0,
            Landing::Link(seq) | Landing::Routed(seq) => *seq,
        }
    }
}

/// A landing a route named, and whether this view told its embedder it took it.
pub(crate) struct RouteLanding {
    place: String,
    seq: u64,
    told: bool,
}

// What a read of the room answered; a refused one leaves what is held.
fn keep<T: PartialEq>(
    held: &mut Loadable<T>,
    read: Result<T, Error>,
    what: &str,
    cx: &mut Context<Conversation>,
) {
    match read {
        Err(refusal) if held.ready().is_some() => cx.log_refused(what, &refusal),
        read => {
            if held.arrived(read) {
                cx.notify();
            }
        }
    }
}
