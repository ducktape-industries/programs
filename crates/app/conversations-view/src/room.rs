//! The open room: opening, landing, paging history, the threads open in it and
//! what the reader has read.
use conversations_contract::MsgRow;
use conversations_contract::reread::RowsHeld;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use view::prelude::*;

use crate::compose::Replying;
use crate::queries::{self, OpenedThread, Page, Side};
use crate::questions::Tail;
use crate::sight::Opens;
use crate::state::ThreadScroll;
use crate::words;
use crate::{Anchor, Conversation, Drawn, InThread, KeptThread, LeftRoom, Pane, Room, Thread};
use view::stamped::Stamped;
use view::{CardOpens, Linked};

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

    /// Whether a message is marked as the one a link names. It is so among others alone, and the one
    /// message a link's card shows has none beside it.
    pub(crate) fn marked_as_linked(&self, pane: Pane, seq: u64) -> bool {
        let stands_alone = pane == Pane::Timeline && self.inline_post().is_some();
        self.message_focused(pane, seq) && !stands_alone
    }

    /// What to write in the open conversation's field: nothing until its title is read, since a
    /// guess would turn into the title before the reader's eyes. A direct room is made as the first
    /// message goes, so until then it has none.
    pub(crate) fn composer_hint(&self, room: &Room) -> String {
        if !crate::place::threads(&room.id) {
            return say!(add_comment).to_owned();
        }
        let is_named_by_its_embedder = self.writes_to.is_some();
        let named = match &self.writes_to {
            Some(whom) => Some(whom.as_str()).filter(|whom| !whom.is_empty()),
            None => self.named(&room.id),
        };
        match named {
            Some(name) => say!(message_name, name),
            None if is_named_by_its_embedder || self.reads_title(&room.id) => String::new(),
            None => say!(message).to_owned(),
        }
    }

    pub(crate) fn alone(&self) -> Option<u64> {
        self.routed_thread.filter(|_| self.framed)
    }

    /// The one message a card shows. The card is no room: nothing is paged beside the message or
    /// follows it, no newest is gone to, no post is written, and where the reader stands and how
    /// far they read stay the room's own.
    pub(crate) fn inline_post(&self) -> Option<u64> {
        let room = (self.room.as_ref()).filter(|room| self.is_a_card_in(&room.id))?;
        Some(room.target).filter(|target| *target != 0)
    }

    /// Whether a menu, a picker or a whole picture may open over the messages. An embedder's card
    /// is cut off at its own edge, so none does there, and a press on what opens one goes to the
    /// room.
    pub(crate) fn opens_over(&self) -> bool {
        !self.is_in_a_card()
    }

    /// Whether a link's card shows this conversation: one message of it, or the whole of it within
    /// what embeds it.
    pub(crate) fn is_in_a_card(&self) -> bool {
        self.inline | self.in_a_card
    }

    fn is_a_card_in(&self, id: &str) -> bool {
        let named = self.routed.as_ref().filter(|_| self.inline);
        named.is_some_and(|(place, seq)| place == id && *seq != 0)
    }

    /// Whether this is a card that shows nothing yet.
    pub(crate) fn is_a_card_on_its_way(&self) -> bool {
        let card = self.room.as_ref().filter(|_| self.inline);
        card.is_some_and(|room| room.card_opens.is_on_its_way())
    }

    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.room.as_mut().filter(|_| self.inline) else {
            return;
        };
        let linked = match (room.messages.ready(), room.messages.failed()) {
            (Some(_), _) => Linked::Read,
            (None, Some(_)) => Linked::Missing,
            (None, None) => Linked::ToBeRead,
        };
        (room.card_opens).settle(
            linked,
            |chat: &mut Self| Some(&mut chat.room.as_mut()?.card_opens),
            cx,
        );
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
            Pane::Thread(root) if room.threads.contains(root) => Some(root),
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
        match pane {
            Pane::Timeline if !room.landed => room.busy.ready().cloned().flatten(),
            Pane::Thread(root) => (room.threads.get(root)?.busy.ready().cloned()).flatten(),
            Pane::Timeline => None,
        }
    }

    pub(crate) fn settle_busy(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let roots: Vec<u64> = room.threads.roots().collect();
        self.follow_foot_busy(cx);
        for root in roots {
            self.follow_thread_busy(root, cx);
        }
    }

    fn follow_foot_busy(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(room)) = (self.my_account(), &self.room) else {
            return;
        };
        let asked = conversations_contract::ask::Busy {
            resource: crate::place::resource(&room.id),
            thread: None,
            for_account: me,
        };
        cx.stand(
            self,
            |chat| &mut room_of(chat).busy,
            asked,
            |holder| holder,
            |_, _| {},
        );
    }

    fn follow_thread_busy(&mut self, root: u64, cx: &mut Context<Self>) {
        let (Some(me), Some(room)) = (self.my_account(), &self.room) else {
            return;
        };
        let Some(thread) = room.threads.entity(root).cloned() else {
            return;
        };
        let asked = conversations_contract::ask::Busy {
            resource: crate::place::resource(&room.id),
            thread: Some(root),
            for_account: me,
        };
        thread.update(cx, |thread, cx| {
            cx.stand(
                thread,
                |thread| &mut thread.busy,
                asked,
                |holder| holder,
                |_, _| {},
            );
        });
    }

    pub(crate) fn retry_read(&mut self, pane: Pane, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        cx.notify();
        let open = pane.root().and_then(|root| room.threads.get(root));
        let open = open.map(|thread| (thread.root, thread.target));
        match open {
            Some((root, target)) => self.load_thread(root, target, false, cx),
            None => {
                let target = (room.threads.values())
                    .map(|thread| thread.target)
                    .find(|target| *target > 0)
                    .unwrap_or(room.target);
                self.open_at(room.id.clone(), target, cx);
            }
        }
    }

    pub(crate) fn jump_to_newest(&mut self, cx: &mut Context<Self>) {
        self.go_to_newest(crate::Aim::End, cx);
    }

    /// The reader stays where they are until the newest rows are read.
    pub(crate) fn go_to_newest(&mut self, aim: crate::Aim, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let screenful = screenful(cx) as u64;
        let Some(room) = self.room.as_ref() else {
            return;
        };
        let id = room.id.clone();
        let newest = match room.landed {
            true => edge(room, Side::Newer).zip(self.head),
            false => None,
        };
        let is_far_from_an_unknown_newest = room.landed & newest.is_none();
        let room = room_of(self);
        room.focused = None;
        room.lands = None;
        cx.notify();
        if is_far_from_an_unknown_newest {
            self.enter(id, Landing::Newest, cx);
            return;
        }
        let short = newest.filter(|(held, head)| held < head);
        let Some((newest_held, head)) = short else {
            self.drawn(Pane::Timeline).borrow_mut().aim = Some(aim);
            self.reached_head();
            return;
        };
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
                    match joins_the_held_rows {
                        true => room.extend(Side::Newer, newer),
                        false => {
                            room.messages = Loadable::Ready(newer.into());
                            room.has_older = true;
                            room.settle();
                        }
                    }
                    room.read_placement(cx);
                    chat.drawn(Pane::Timeline).borrow_mut().aim = Some(aim);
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
            (Some(room), None) => room.older.is_some() || self.opening_older(),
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
        let names_a_reply = land != root;
        let target = if names_a_reply { land } else { 0 };
        let draws_the_thread_alone = self.framed && !self.inline;
        if !draws_the_thread_alone {
            self.open_routed(id, land, cx);
            self.read_thread(root, target, cx);
            return;
        }
        let stands_here = self.room.as_ref().is_some_and(|room| room.id == id);
        if !stands_here {
            self.enter(id, Landing::ThreadAlone, cx);
        }
        self.close_threads_but(root);
        self.read_thread(root, target, cx);
        self.stand_again(cx);
    }

    pub(crate) fn routed_to(
        &mut self,
        place: String,
        seq: u64,
        thread: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let names_a_message = names_a_message(seq, thread);
        let landed_here = (self.route_landing.as_ref())
            .is_some_and(|landing| landing.place == place && landing.thread == thread);
        let drops_the_landing = landed_here && !names_a_message;
        if drops_the_landing {
            self.route_landing = None;
            return;
        }
        if self.is_put_away() {
            self.opens_once_shown(Opens::Routed { place, seq, thread });
            cx.notify();
            return;
        }
        self.routed = Some((place.clone(), seq));
        self.routed_thread = thread;
        self.route_landing = names_a_message.then(|| RouteLanding {
            place: place.clone(),
            thread,
            seq,
            shown: thread.is_some(),
            told: false,
        });
        match thread {
            Some(root) => self.open_routed_thread(place, root, seq, cx),
            None => self.open_routed(place, seq, cx),
        }
        self.tell_landing(cx);
        cx.notify();
    }

    fn landing_shown(&mut self, seq: u64, cx: &mut Context<Self>) {
        let landing = self.route_landing.as_mut();
        if let Some(landing) = landing.filter(|landing| landing.seq == seq) {
            landing.shown = true;
        }
        self.tell_landing(cx);
    }

    /// The view was routed to a message and has not told its embedder yet that it shows it.
    pub(crate) fn is_landing(&self) -> bool {
        (self.route_landing.as_ref()).is_some_and(|landing| !landing.told)
    }

    pub(crate) fn tell_landing(&mut self, cx: &mut Context<Self>) {
        let hears = self.reads.hears;
        let untold = (self.route_landing.as_mut()).filter(|landing| landing.shown && !landing.told);
        let Some(landing) = untold.filter(|_| hears) else {
            return;
        };
        let at = crate::place::in_thread(&landing.place, landing.thread);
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

    pub(crate) fn enter(&mut self, id: String, landing: Landing, cx: &mut Context<Self>) {
        let land = landing.seq();
        let routed = matches!(landing, Landing::Routed(_));
        let link = landing.is_a_link();
        let viewer = self.viewer();
        let first = screenful(cx);
        let is_a_card = self.is_a_card_in(&id);
        let same = self.room.as_ref().is_some_and(|room| room.id == id);
        let drawn = self.timeline_drawn.borrow().list.is_some();
        let read = (self.room.as_ref()).is_some_and(|room| room.messages.ready().is_some());
        let returns = matches!(landing, Landing::Stood) && self.is_returning_to(&id, None);
        let named_again = same && drawn && read && matches!(landing, Landing::Stood) && !returns;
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
            self.lets_go_of_a_pull();
            // a refusal is said where it happened: another room lets it go
            for mut draft in self.drafts.values_mut() {
                draft.hush();
            }
        }
        if link {
            self.menu = None;
            self.copy = None;
            self.hovered = None;
        }
        let back_at = match same {
            true => None,
            false => self.come_to(&id),
        };
        if matches!(landing, Landing::ThreadAlone) {
            return;
        }
        if returns {
            self.stand_again(cx);
            return;
        }
        if link && self.land_in_place(land, routed, cx) {
            return;
        }
        let stands_among_rows = same & read & !is_a_card;
        if link & stands_among_rows {
            self.land_once_read(landing, cx);
            return;
        }
        let stays_where_it_stood =
            back_at.filter(|back| land == 0 && !(self.opens_latest && back.landed));
        if let Some(back) = stays_where_it_stood {
            self.stand_back(back, cx);
            return;
        }
        if link {
            self.close_threads();
        }
        let held = self.room.get_or_insert_default().rows_held();
        self.lets_its_rows_go(land);
        let room = room_of(self);
        room.was_shown |= same & read;
        room.focused = None;
        cx.notify();
        if land > 0 {
            let host = cx.host();
            let land_on = move |chat: &mut Self, read: Result<_, Error>, cx: &mut Context<Self>| {
                cx.notify();
                match read {
                    Ok(landed) => chat.opens_among(landed, landing, cx),
                    Err(refusal) => chat.found_no_landing(refusal, landing, cx),
                }
            };
            let read = match is_a_card {
                true => cx.land(
                    queries::message_alone(host, id, land, viewer, held),
                    land_on,
                ),
                false => cx.land(
                    queries::landing(host, id, land, viewer, 2 * first, held),
                    land_on,
                ),
            };
            room.messages = Loadable::Loading(read);
        } else {
            let newest = queries::timeline(&id, viewer, (0, None), first);
            let rows = queries::once(cx.host(), newest, held);
            let stored = (stood && matches!(landing, Landing::Stood))
                .then(|| view::scroll::get(&cx.host(), &id));
            let read = async move {
                let stored = match stored {
                    Some(stored) => stored.await,
                    None => Ok(None),
                };
                let page = rows.await?;
                Ok((stored, (page.rows, page.next.is_some())))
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
                room_of(chat).read_placement(cx);
            }));
        }
    }

    /// The room is entered, or entered again at another row: the rows and the roster shown go, and
    /// both read as loading until others come.
    fn lets_its_rows_go(&mut self, land: u64) {
        let room = self.room.get_or_insert_default();
        room.landed = land > 0;
        room.has_newer = land > 0;
        room.target = land;
        room.at_tail = land == 0;
        room.older = None;
        room.newer = None;
        room.lands = None;
        room.opens_with = None;
        room.read_to = 0;
        room.followed = None;
        room.readable = false;
        room.messages = Loadable::Idle;
        room.card_opens = CardOpens::default();
        *self.timeline_drawn.borrow_mut() = Drawn::default();
    }

    /// The reader stays among the rows they read until those around the message a link names are read,
    /// and stays there for good where that message cannot be read, which is said to them.
    pub(crate) fn land_once_read(&mut self, landing: Landing, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let around = 2 * screenful(cx);
        let room = room_of(self);
        let stood: Vec<view::Entity<Thread>> = room.threads.entities().cloned().collect();
        let (id, held) = (room.id.clone(), room.rows_held());
        room.focused = None;
        self.notice.clear();
        cx.notify();
        let rows = queries::landing(cx.host(), id, landing.seq(), viewer, around, held);
        let task = cx.land(rows, move |chat, read, cx| {
            cx.notify();
            room_of(chat).lands = None;
            let landed = match read {
                Ok(landed) => landed,
                Err(refusal) => {
                    chat.notice = unlanded(&refusal);
                    chat.landing_shown(landing.seq(), cx);
                    return;
                }
            };
            let root = reply_root(&landed.rows, landing.seq());
            let is_in_the_rows = !matches!(root, Some((_, false)));
            if is_in_the_rows {
                chat.close_threads_among(&stood);
                chat.lets_its_rows_go(landing.seq());
            }
            chat.lands_among(landed, landing, cx);
        });
        room_of(self).lands = Some(Lands {
            on: landing,
            _read: Some(task),
        });
    }

    /// A room that shows nothing yet opens in one picture: where the landing opens a thread, it waits
    /// for that thread too, so nothing in it moves as the replies come.
    fn opens_among(&mut self, landed: queries::Landed, landing: Landing, cx: &mut Context<Self>) {
        let shows_nothing = self.timeline_drawn.borrow().listing.is_none();
        let root = self.lands_among(landed, landing, cx);
        if let Some(root) = root.filter(|_| shows_nothing) {
            room_of(self).opens_with = Some(root);
        }
    }

    /// Whether the thread this room opens with is still to be read, or the embedder yet to say whether
    /// it opens that thread beside the room.
    pub(crate) fn waits_for_its_thread(&self) -> bool {
        let Some(room) = &self.room else { return false };
        let Some(root) = room.opens_with else {
            return false;
        };
        match room.threads.get(root) {
            Some(thread) => matches!(thread.replies, Loadable::Loading(_)),
            None => room.pressed_threads.contains_key(&root),
        }
    }

    /// Answers the root of the thread the landing opens.
    fn lands_among(
        &mut self,
        queries::Landed { rows, head }: queries::Landed,
        landing: Landing,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let (land, link) = (landing.seq(), landing.is_a_link());
        let routed = matches!(landing, Landing::Routed(_));
        // a reply opens in its thread, on it, and the room lands on
        // its root: around the root when the reply's rows lack it
        let reply = reply_root(&rows, land).filter(|_| link);
        let opens = match reply {
            Some((root, false)) => {
                self.open_at(self.room_id(), root, cx);
                room_of(self).focused = Some((Pane::Thread(root), land));
                self.load_thread(root, land, routed, cx);
                return Some(root);
            }
            Some((root, true)) => Some((root, land)),
            None => {
                let own = root_with_replies(&rows, land).filter(|_| routed);
                own.map(|root| (root, 0))
            }
        };
        match opens {
            Some((root, target)) => self.load_thread(root, target, routed, cx),
            None => self.landing_shown(land, cx),
        }
        self.head = self.head.max(head);
        let room = room_of(self);
        room.has_older = rows.first().is_some_and(|row| row.seq > 1);
        let pane = match reply {
            Some((root, _)) => Pane::Thread(root),
            None => Pane::Timeline,
        };
        if link && room.focused.is_none() {
            room.focused = Some((pane, land));
        }
        room.messages = Loadable::Ready(rows.into());
        room.settle();
        room.read_placement(cx);
        let opened_on = room.landing().filter(|_| link);
        self.timeline_drawn.borrow_mut().opened_on = opened_on;
        match reply {
            Some((root, _)) => {
                self.seek(root, cx);
                self.reveal(Pane::Thread(root), land);
            }
            None if link => self.reveal(Pane::Timeline, land),
            None => {}
        }
        if self.holds_the_head() {
            self.reached_head();
        }
        opens.map(|(root, _)| root)
    }

    /// The conversation is there though the message is not: it opens at its newest, and whoever
    /// pressed the link is told. A card is that one message, so it says that alone.
    fn found_no_landing(&mut self, refusal: Error, landing: Landing, cx: &mut Context<Self>) {
        let is_the_message_alone = refusal.code == queries::MESSAGE_UNAVAILABLE;
        let opens_the_room = is_the_message_alone & self.inline_post().is_none();
        match opens_the_room {
            true => {
                if landing.is_a_link() {
                    self.notice = unlanded(&refusal);
                }
                self.enter(self.room_id(), Landing::Newest, cx);
            }
            false => room_of(self).refused(refusal),
        }
        self.landing_shown(landing.seq(), cx);
    }

    fn come_to(&mut self, id: &str) -> Option<BackAt> {
        self.leave_room();
        self.head = None;
        self.titles.rest();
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
        self.folds.left(&id);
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
        cx.notify();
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
            Err(refusal) => room.refused(refusal),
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
            self.enter(id, Landing::Around(anchor.seq), cx);
        }
        self.timeline_drawn.borrow_mut().aim = Some(crate::Aim::Anchor(anchor.id, anchor.offset));
        !held
    }

    fn keep_thread(&mut self, root: u64) -> Option<KeptThread> {
        let anchor = self.anchor(Pane::Thread(root));
        let thread = self.room.as_mut()?.threads.take(root)?;
        let Loadable::Ready(replies) = thread.replies else {
            return None;
        };
        Some(KeptThread {
            root,
            root_row: thread.root_row.into_inner(),
            replies: replies.into_inner(),
            has_older: thread.has_older,
            has_newer: thread.has_newer,
            anchor,
        })
    }

    pub(crate) fn anchor(&self, pane: Pane) -> Option<Anchor> {
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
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
        if self.filtered().is_some() {
            return self.filter_more(cx);
        }
        match self.room.as_ref().is_some_and(|room| room.landed) {
            true => self.page_landed(Side::Older, cx),
            false => self.page_roots(cx),
        }
    }

    pub(crate) fn reads_older_again(&mut self, cx: &mut Context<Self>) {
        if let Some(room) = &mut self.room {
            room.older_failed = None;
        }
        self.load_older(cx);
        cx.notify();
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
        let before = queries::timeline(&id, viewer, (0, Some(oldest)), page);
        let older = queries::once(cx.host(), before, RowsHeld::default());
        let task = cx.land(older, move |chat, result, cx| {
            cx.notify();
            let Some(room) = &mut chat.room else { return };
            room.older = None;
            let beside = room.id == id && !room.landed && edge(room, Side::Older) == Some(oldest);
            if !beside {
                return;
            }
            match result {
                Ok(older) => {
                    room.has_older = older.next.is_some();
                    room.older_failed = None;
                    if let Some(rows) = room.messages.ready_mut() {
                        let mut all = older.rows;
                        all.append(rows);
                        **rows = all;
                    }
                    room.settle();
                    room.read_placement(cx);
                }
                Err(refusal) => room.older_failed = Some(design::sentence(&refusal)),
            }
        });
        room.older = Some(task);
    }

    fn page_landed(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.inline_post().is_some() {
            return;
        }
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
            let is_drawn =
                |row: &MsgRow| row.thread.is_none() && !chat.leaves_out(Pane::Timeline, row);
            let draws_a_row = page.iter().any(is_drawn);
            let lies_under_its_end = side == Side::Newer
                && !chat.laid_out_whole(Pane::Timeline)
                && chat.timeline_drawn.borrow().rests_at_its_end();
            if draws_a_row && lies_under_its_end {
                // the list says where it stands once it is laid, and asks for this page then
                return;
            }
            let room = room_of(chat);
            room.extend(side, page);
            room.read_placement(cx);
            let stands_at_the_foot = room.at_tail && !chat.laid_out_whole(Pane::Timeline);
            let reads_past_it = side == Side::Newer && !draws_a_row && stands_at_the_foot;
            if reads_past_it {
                chat.page_landed(side, cx);
            }
        });
        match side {
            Side::Older => room.older = Some(task),
            Side::Newer => room.newer = Some(task),
        }
    }

    /// The room is at its head now, which moves nobody: its list goes on at the row its window
    /// stood on ([`Drawn::gives_way_to`]), or opens at the row the room landed on.
    fn reached_head(&mut self) {
        let Some(room) = &mut self.room else { return };
        let landed_on = room.landing().and_then(|landing| room.key_of(landing));
        room.live();
        let mut drawn = self.timeline_drawn.borrow_mut();
        if drawn.list.is_none() {
            let stands = landed_on.map(|row| crate::Aim::Anchor(row, 0.));
            drawn.aim = drawn.aim.take().or(stands);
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
        let at_foot = event.visible_range.end >= event.count;
        let page = screenful(cx);
        let moved = self.drawn(pane).borrow().shown != event.visible_range;
        let was = std::mem::replace(
            &mut self.drawn(pane).borrow_mut().shown,
            event.visible_range.clone(),
        );
        let left = self.drawn(pane).borrow_mut().rested(event);
        let scrolls = !self.laid_out_whole(pane);
        match pane {
            Pane::Timeline => {
                if moved || left || self.is_to_take_another_shape(pane) {
                    cx.notify();
                }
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
                let drawn = self.timeline_drawn.clone();
                let drawn = drawn.borrow();
                let drawn_whole = drawn.holds_the_rows_of(event);
                let stood = (drawn.keys.get(event.visible_range.start..))
                    .filter(|_| drawn_whole)
                    .and_then(|below| below.iter().find_map(|key| room.seq_of(key)));
                let shown_to = (drawn.keys.get(..event.visible_range.end))
                    .filter(|_| drawn_whole)
                    .and_then(|above| {
                        let newest =
                            |key: &String| drawn.newest_folded_at(key).or_else(|| room.seq_of(key));
                        above.iter().rev().find_map(newest)
                    });
                let both =
                    was.start.max(event.visible_range.start)..was.end.min(event.visible_range.end);
                let stays: BTreeSet<u64> = (drawn.keys.get(both).into_iter().flatten())
                    .filter_map(|key| room.seq_of(key))
                    .collect();
                drop(drawn);
                room.counted.retain(|seq| stays.contains(seq));
                if stood.is_some_and(|stood| room.hold_from(stood, page, self.said_alone)) {
                    cx.notify();
                }
                let kept_below =
                    shown_to.and_then(|shown_to| room.held_past(shown_to, page, self.said_alone));
                let reads_on = room.landed & at_foot & scrolls;
                if reads_on {
                    self.page_landed(Side::Newer, cx);
                }
                if let Some(kept) = kept_below {
                    self.hold_to(kept, cx);
                }
                let stands_in_the_room =
                    !self.inline && self.timeline_drawn.borrow().holds_the_rows_of(event);
                if stands_in_the_room {
                    let anchor = self.anchor(Pane::Timeline);
                    self.standing.keep(cx, &route, anchor.clone());
                    self.rested_at(pane, anchor);
                }
            }
            Pane::Thread(root) => {
                let at_tail = event.is_following_tail || at_foot;
                let scroll = match at_tail {
                    true => ThreadScroll::AtEnd,
                    false => ThreadScroll::Reading,
                };
                let threads = self.room.as_ref().map(|room| &room.threads);
                let Some(mut thread) = threads.and_then(|threads| threads.get_mut(root)) else {
                    return;
                };
                if thread.replies.ready().is_none() {
                    return;
                }
                if left || thread.older_failed || thread.scroll != scroll {
                    thread.older_failed = false;
                    thread.scroll = scroll;
                }
                let reads_on = thread.has_newer & at_foot & scrolls;
                drop(thread);
                if reads_on {
                    self.load_newer_replies(root, cx);
                }
                if self.drawn(pane).borrow().holds_the_rows_of(event) {
                    let anchor = self.anchor(pane);
                    self.rested_at(pane, anchor);
                }
            }
        }
    }

    fn hold_to(&mut self, kept: u64, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        room.keep_to(kept);
        cx.notify();
    }

    /// The room's newest rows, read again. Where more came than one read brings and the reader is up
    /// among the rows held, those stay under them as a window short of its newest.
    pub(crate) fn tail_landed(&mut self, tail: Tail, page: Page<MsgRow>, cx: &mut Context<Self>) {
        let screenful = screenful(cx);
        let Some(room) = &mut self.room else { return };
        let is_read_above = !room.at_tail;
        let held = room.messages.ready().filter(|_| is_read_above);
        let newest_held = held.and_then(|held| stops_short_of(held, &page));
        match newest_held {
            Some(newest_held) => self.hold_to(newest_held, cx),
            None => room.tail_landed(tail, page, (screenful, self.said_alone), cx),
        }
    }

    pub(crate) fn open_thread(&mut self, at: InThread, cx: &mut Context<Self>) {
        self.open_from_a_message(at, false, cx);
    }

    pub(crate) fn reply_in_thread(&mut self, at: InThread, cx: &mut Context<Self>) {
        self.open_from_a_message(at, true, cx);
    }

    pub(crate) fn toggle_thread(&mut self, at: InThread, cx: &mut Context<Self>) {
        if let Some(room) = &mut self.room {
            room.counted.remove(&at.root);
        }
        let hides = at.reply.is_none() && self.thread(at.root).is_some();
        match hides {
            true => self.close_thread(at.root),
            false => self.open_thread(at, cx),
        }
        cx.notify();
    }

    fn open_from_a_message(
        &mut self,
        InThread { root, reply }: InThread,
        to_write: bool,
        cx: &mut Context<Self>,
    ) {
        let target = reply.unwrap_or_default();
        let opening = Opening::Pressed { to_write };
        self.unless_opened_beside(root, target, opening, cx, move |chat, cx| {
            if reply.is_some() {
                chat.open_at(chat.room_id(), root, cx);
            }
            if target > 0 {
                room_of(chat).focused = Some((Pane::Thread(root), target));
            }
            chat.replying = match to_write {
                true => Replying::Here(root),
                false => Replying::No,
            };
            chat.read_thread(root, target, cx);
        });
    }

    /// A topic of the room's list opens beside it for no press of the reader's (`topics.rs`).
    pub(crate) fn open_unasked(
        &mut self,
        InThread { root, reply }: InThread,
        cx: &mut Context<Self>,
    ) {
        let target = reply.unwrap_or_default();
        self.unless_opened_beside(root, target, Opening::Unasked, cx, |_, _| {});
    }

    fn load_thread(&mut self, root: u64, target: u64, routed: bool, cx: &mut Context<Self>) {
        let opening = match routed {
            true => Opening::Landing,
            false => Opening::Pressed { to_write: false },
        };
        self.unless_opened_beside(root, target, opening, cx, move |chat, cx| {
            chat.read_thread(root, target, cx);
        });
    }

    fn unless_opened_beside(
        &mut self,
        root: u64,
        target: u64,
        opening: Opening,
        cx: &mut Context<Self>,
        opens: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let unasked = opening == Opening::Unasked;
        if !unasked {
            self.menu = None;
            self.copy = None;
            self.goes_to_a_topic(cx);
        }
        let landing = opening == Opening::Landing;
        let landed = landing.then_some(if target > 0 { target } else { root });
        let may_stand_beside = self.alone() != Some(root) && self.inline_post().is_none();
        let asks = self.reads.hears && may_stand_beside;
        let root_row = match asks {
            true => self.hands_root(root),
            false => Vec::new(),
        };
        let gets_a_field = self.writes_here();
        let Some(room) = self.room.as_mut().filter(|_| asks) else {
            opens(self, cx);
            if let Some(seq) = landed {
                self.landing_shown(seq, cx);
            }
            return;
        };
        let open = conversations_contract::frame::ThreadOpen {
            at: crate::place::address(&room.id),
            root,
            seq: (target > 0).then_some(target),
            landing,
            reply: opening == Opening::Pressed { to_write: true },
            root_row,
            unasked,
        };
        let Ok(body) = borsh::to_vec(&open) else {
            return;
        };
        if open.reply && gets_a_field {
            self.replying = Replying::Asked;
        }
        let kind = conversations_contract::frame::THREAD_OPEN.to_owned();
        let asked = cx
            .host()
            .ask::<view::methods::FrameAsk>(view::methods::FrameAsking { kind, body });
        let pressed = cx.land(asked, move |chat, answered, cx| {
            let opened = (answered.ok())
                .and_then(|body| {
                    conversations_contract::frame::decode::<
                        conversations_contract::frame::ThreadOpened,
                    >(&body)
                })
                .is_some_and(|opened| {
                    opened == conversations_contract::frame::ThreadOpened::Opened
                });
            room_of(chat).pressed_threads.remove(&root);
            if !opened {
                opens(chat, cx);
            }
            cx.notify();
            if let Some(seq) = landed {
                chat.landing_shown(seq, cx);
            }
        });
        room.pressed_threads.insert(root, pressed);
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
            .filter(|row| !room.threads.contains(row.seq))
            .filter(|row| on_screen.contains(&row.message_id))
            .map(|row| row.seq)
            .collect();
        drop(drawn);
        for root in roots {
            self.read_thread(root, 0, cx);
        }
    }

    pub(crate) fn read_thread(&mut self, root: u64, target: u64, cx: &mut Context<Self>) {
        let (viewer, screenful) = (self.viewer(), screenful(cx));
        let open = self.keep_thread(root);
        let Some(room) = &mut self.room else { return };
        if target > 0 {
            let under = room.key_of(root);
            self.timeline_drawn
                .borrow_mut()
                .lands_under(under.as_deref());
        }
        let kept = open.or_else(|| room.closed.remove(&root));
        let id = room.id.clone();
        let shows_the_target = |kept: &KeptThread| {
            let held = kept.replies.iter().any(|reply| reply.seq == target);
            target == 0 || held
        };
        let kept = match kept {
            Some(kept) if shows_the_target(&kept) => {
                return self.restore_thread(kept, target, cx);
            }
            kept => kept,
        };
        let (root_row, replies) = match kept {
            Some(kept) => (kept.root_row, kept.replies),
            None => {
                let listed = room.messages.ready().into_iter().flatten();
                let handed = self.root_handed.iter().filter(|row| room.is_of(row));
                let held = listed.chain(handed).find(|row| row.seq == root);
                (held.cloned(), Vec::new())
            }
        };
        let held = root_row.iter().chain(&replies).collect();
        let thread = Thread {
            root,
            target,
            root_row: root_row.into(),
            ..Thread::default()
        };
        let thread = room.threads.insert(thread, cx);
        let asked_for = thread.downgrade();
        let handle = cx.spawn(async move |this, cx| {
            let host = cx.host();
            let reaches = (target, screenful);
            let read = queries::opened_thread(host, (id, root), viewer, reaches, held).await;
            let _ = this.update(cx, |chat, cx| {
                if let Some(thread) = asked_for.upgrade() {
                    chat.thread_read(&thread, read, cx);
                }
            });
        });
        thread.as_mut().replies = Loadable::Loading(handle);
    }

    // What a thread's read answers lands on the thread that asked, whichever room is shown by then;
    // only the shown room moves with it.
    fn thread_read(
        &mut self,
        thread: &view::Entity<Thread>,
        read: Result<OpenedThread, Error>,
        cx: &mut Context<Self>,
    ) {
        let opened = match read {
            Ok(opened) => opened,
            Err(refusal) => {
                let mut thread = thread.as_mut();
                thread.answered(None);
                thread.replies = Loadable::Failed(refusal);
                return;
            }
        };
        let root = thread.get().root;
        let mut read = thread.as_mut();
        read.lays_its_list_anew();
        read.opened(opened);
        drop(read);
        let shown = |room: &&mut Room| room.threads.hold(thread);
        let Some(room) = self.room.as_mut().filter(shown) else {
            return;
        };
        cx.notify();
        room.settle();
        room.read_placement(cx);
        self.seek(root, cx);
    }

    fn restore_thread(&mut self, kept: KeptThread, target: u64, cx: &mut Context<Self>) {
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
            has_older: kept.has_older,
            has_newer: kept.has_newer,
            drawn: std::rc::Rc::new(std::cell::RefCell::new(drawn)),
            ..Thread::default()
        };
        room.threads.insert(thread, cx);
        room.settle();
        cx.notify();
        self.seek(root, cx);
    }

    pub(crate) fn goes_on_above(&self, pane: Pane) -> bool {
        let Some(room) = &self.room else { return false };
        match pane {
            Pane::Timeline if self.inline_post().is_some() => false,
            Pane::Timeline => {
                let is_reading = room.older.is_some() || self.opening_older();
                room.has_older && !is_reading && room.older_failed.is_none()
            }
            Pane::Thread(root) => room.threads.get(root).is_some_and(|thread| {
                let may_ask = !thread.older_failed || self.laid_out_whole(pane);
                thread.has_older && thread.older.is_none() && may_ask
            }),
        }
    }

    /// Whether a pane laid out whole ends before the newest message. Its list is as tall as its
    /// rows, so it is read on from as its last row comes into view, never by where the list stands.
    pub(crate) fn goes_on_below(&self, pane: Pane) -> bool {
        let Some(room) = &self.room else { return false };
        let ends_early = match pane {
            Pane::Timeline => room.landed && self.inline_post().is_none(),
            Pane::Thread(root) => (room.threads.get(root)).is_some_and(|thread| thread.has_newer),
        };
        ends_early && self.laid_out_whole(pane)
    }

    pub(crate) fn reached_last(&mut self, pane: Pane, cx: &mut Context<Self>) {
        match pane {
            Pane::Timeline => self.page_landed(Side::Newer, cx),
            Pane::Thread(root) => self.load_newer_replies(root, cx),
        }
    }

    pub(crate) fn reached_first(&mut self, pane: Pane, cx: &mut Context<Self>) {
        match pane {
            Pane::Timeline => self.load_older(cx),
            Pane::Thread(root) => self.load_older_replies(root, cx),
        }
    }

    fn load_older_replies(&mut self, root: u64, cx: &mut Context<Self>) {
        let (viewer, page) = (self.viewer(), screenful(cx));
        let Some(room) = &mut self.room else { return };
        let Some(thread) = room.threads.entity(root).cloned() else {
            return;
        };
        let held = thread.get();
        let may_read = held.has_older && held.older.is_none();
        let oldest = held.oldest().filter(|_| may_read);
        drop(held);
        let Some(oldest) = oldest else { return };
        let before = queries::replies((&room.id, root), viewer, (0, Some(oldest)), page);
        let older = queries::once(cx.host(), before, RowsHeld::default());
        let asked_for = thread.downgrade();
        let read = cx.land(older, move |chat, read, cx| {
            if let Some(thread) = asked_for.upgrade() {
                chat.older_replies_read(&thread, oldest, read, cx);
            }
        });
        thread.as_mut().older = Some(read);
    }

    fn older_replies_read(
        &mut self,
        thread: &view::Entity<Thread>,
        oldest: u64,
        read: Result<Page<MsgRow>, Error>,
        cx: &mut Context<Self>,
    ) {
        thread.as_mut().older = None;
        if thread.get().oldest() != Some(oldest) {
            return;
        }
        thread.as_mut().older_failed = read.is_err();
        let read = read.map(|older| thread.as_mut().extended(older));
        self.replies_moved(thread, read, cx);
    }

    fn load_newer_replies(&mut self, root: u64, cx: &mut Context<Self>) {
        let (viewer, page) = (self.viewer(), screenful(cx));
        let Some(room) = &mut self.room else { return };
        let Some(thread) = room.threads.entity(root).cloned() else {
            return;
        };
        let held = thread.get();
        let may_read = held.has_newer && held.newer.is_none();
        let newest = held.newest().filter(|_| may_read);
        drop(held);
        let Some(newest) = newest else { return };
        let after = queries::replies_from((&room.id, root), viewer, newest + 1, page);
        let newer = queries::once(cx.host(), after, RowsHeld::default());
        let asked_for = thread.downgrade();
        let read = cx.land(newer, move |chat, read, cx| {
            let Some(thread) = asked_for.upgrade() else {
                return;
            };
            thread.as_mut().newer = None;
            if thread.get().newest() == Some(newest) {
                let read = read.map(|page| thread.as_mut().reads_on(page));
                chat.replies_moved(&thread, read, cx);
            }
        });
        thread.as_mut().newer = Some(read);
    }

    pub(crate) fn read_newest_replies(
        &mut self,
        root: u64,
        aim: crate::Aim,
        cx: &mut Context<Self>,
    ) {
        let (viewer, page) = (self.viewer(), screenful(cx));
        let Some(room) = &mut self.room else { return };
        let Some(thread) = room.threads.entity(root).cloned() else {
            return;
        };
        let newest = queries::replies((&room.id, root), viewer, (0, None), page);
        let newest = queries::once(cx.host(), newest, thread.get().rows_held());
        let asked_for = thread.downgrade();
        let read = cx.land(newest, move |chat, read, cx| {
            let Some(thread) = asked_for.upgrade() else {
                return;
            };
            thread.as_mut().newer = None;
            let read = read.map(|page| thread.as_mut().starts_over(page, aim));
            chat.replies_moved(&thread, read, cx);
        });
        thread.as_mut().newer = Some(read);
    }

    fn replies_moved(
        &mut self,
        thread: &view::Entity<Thread>,
        read: Result<(), Error>,
        cx: &mut Context<Self>,
    ) {
        let shown = |room: &&mut Room| room.threads.hold(thread);
        let Some(room) = self.room.as_mut().filter(shown) else {
            return;
        };
        cx.notify();
        match read {
            Ok(()) => {
                room.settle();
                room.read_placement(cx);
            }
            Err(refusal) => self.notice = words::unreadable_thread(&design::sentence(&refusal)),
        }
    }

    /// The message is among the rows held, so none are read: the list goes to it, and a room at its
    /// newest goes on there.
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
        let Some(key) = self.room.as_ref().and_then(|room| room.key_of(row)) else {
            return false;
        };
        let reply = thread.filter(|(_, target)| *target > 0);
        self.close_threads();
        let is_in_sight = self.timeline_drawn.borrow().in_sight().contains(&key);
        let room = room_of(self);
        room.lands = None;
        if room.landed {
            room.target = land;
        }
        room.focused = Some(match reply {
            Some((root, target)) => (Pane::Thread(root), target),
            None => (Pane::Timeline, land),
        });
        match thread {
            Some((root, target)) => self.load_thread(root, target, routed, cx),
            None => self.landing_shown(land, cx),
        }
        self.reveal(Pane::Timeline, row);
        let goes_to = match is_in_sight || self.laid_out_whole(Pane::Timeline) {
            true => crate::Aim::Row(key),
            false => crate::Aim::Anchor(key, 0.),
        };
        self.timeline_drawn.borrow_mut().brings_to(row, goes_to);
        if let Some((root, target)) = reply {
            self.seek(root, cx);
            self.reveal(Pane::Thread(root), target);
        }
        if self.landed_on_head() {
            self.reached_head();
        }
        cx.notify();
        true
    }

    fn goes_on_to_a_reply(&self) -> bool {
        let lands_by_nobodys_press = self.is_in_a_card();
        let reader_went_on = self.timeline_drawn.borrow().stayed == crate::Stayed::WentOn;
        !(lands_by_nobodys_press | reader_went_on)
    }

    fn seek(&mut self, root: u64, cx: &mut Context<Self>) {
        let Some(thread) = self.thread(root) else {
            return;
        };
        let waiting = thread.target == 0 || thread.replies.ready().is_none();
        if waiting {
            return;
        }
        let target = thread.target;
        let mut replies = thread.replies.ready().into_iter().flatten();
        let reply = replies.find(|row| row.seq == target);
        let reply = reply.map(|row| crate::Aim::Row(row.message_id.clone()));
        let reached = reply.is_some();
        let shows_nothing_else = thread.root_row.is_none();
        let goes_there = reached & self.goes_on_to_a_reply();
        if reached {
            *thread.drawn.borrow_mut() = Drawn {
                opened_on: Some(target),
                aim: reply.filter(|_| goes_there),
                ..Drawn::default()
            };
        }
        drop(thread);
        if goes_there & self.laid_out_whole(Pane::Timeline) {
            let is_of_the_root = |aim: &mut crate::Aim| matches!(aim, crate::Aim::Row(_));
            self.timeline_drawn.borrow_mut().aim.take_if(is_of_the_root);
        }
        if reached {
            room_of(self).focused = Some((Pane::Thread(root), target));
            self.reveal(Pane::Thread(root), target);
            return;
        }
        let unavailable = queries::message_unavailable();
        self.notice = design::sentence(&unavailable);
        let room = room_of(self);
        room.focused = None;
        if !shows_nothing_else {
            self.jump_latest(Pane::Thread(root), cx);
            return;
        }
        if let Some(mut thread) = room.threads.get_mut(root) {
            thread.replies = Loadable::Failed(unavailable);
        }
    }

    pub(crate) fn close_thread(&mut self, root: u64) {
        let stood = self.timeline_drawn.borrow().row_the_reader_stands_at();
        let kept = self.keep_thread(root);
        if let (Some(room), Some(kept)) = (&mut self.room, kept) {
            room.closed.insert(root, kept);
        }
        if let Some((row, offset)) = stood {
            self.timeline_drawn.borrow_mut().aim = Some(crate::Aim::Anchor(row, offset));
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

    fn close_threads_among(&mut self, stood: &[view::Entity<Thread>]) {
        let held = self.room.iter().flat_map(|room| room.threads.entities());
        let stand_still = held.filter(|thread| stood.contains(thread));
        let roots: Vec<u64> = stand_still.map(|thread| thread.get().root).collect();
        self.close_threads_where(|root| roots.contains(&root));
    }

    fn close_threads_but(&mut self, kept: u64) {
        self.close_threads_where(|root| root != kept);
    }

    fn close_threads_where(&mut self, closes: impl Fn(u64) -> bool) {
        let open = self.room.iter().flat_map(|room| room.threads.roots());
        let roots: Vec<u64> = open.filter(|root| closes(*root)).collect();
        for root in roots {
            self.close_thread(root);
        }
    }

    /// Whether rows newer than those this pane holds may stand. A room's last row says it where it is
    /// the head, and not where it is older: the head may be a reply the room doesn't list.
    pub(crate) fn is_short_of_its_newest(&self, pane: Pane) -> bool {
        let Some(room) = &self.room else {
            return false;
        };
        match pane.root() {
            None => {
                let ends = edge(room, Side::Newer).zip(self.head);
                let reaches_the_head = ends.is_some_and(|(held, head)| held >= head);
                room.has_newer & !reaches_the_head
            }
            Some(root) => (room.threads.get(root)).is_some_and(|thread| thread.has_newer),
        }
    }

    pub(crate) fn is_known_to_be_short(&self) -> bool {
        let Some(room) = &self.room else {
            return false;
        };
        let ends = edge(room, Side::Newer).zip(self.head);
        room.has_newer & ends.is_some_and(|(held, head)| held < head)
    }

    /// Whether the rows of a room that landed reach the conversation's last message. As they are read
    /// that makes it a room at its head, which it then is from its first picture on.
    fn holds_the_head(&self) -> bool {
        let landed = self.room.as_ref().filter(|room| room.landed);
        let rows = landed.and_then(|room| room.messages.ready());
        let newest = rows.and_then(|rows| rows.last()).map(|row| row.seq);
        (newest.zip(self.head)).is_some_and(|(newest, head)| newest >= head)
    }

    /// Whether the room landed on its newest root and holds the head, named only once it was drawn:
    /// nothing newer to page to, nothing to jump to but what the embedder supplies below that root.
    /// One with newer roots below it goes on as it was drawn, since only the host knows whether they
    /// fit on the screen.
    fn landed_on_head(&self) -> bool {
        let Some(room) = self.room.as_ref().filter(|_| self.holds_the_head()) else {
            return false;
        };
        let Some(rows) = room.messages.ready() else {
            return false;
        };
        let newest_root = rows.iter().rev().find(|row| room.in_timeline(row));
        let landing = room.landing();
        landing.is_some() && landing == newest_root.map(|row| row.seq)
    }

    fn afar_asked(&self) -> Option<conversations_contract::ask::Nameable> {
        let room = self.room.as_ref()?;
        let known = self.names().known();
        let afar =
            known.filter(|face| matches!(face.kind, identity_contract::Kind::Foreign { .. }));
        let accounts: Vec<u64> = afar.map(|face| face.number).collect();
        if accounts.is_empty() {
            return None;
        }
        Some(conversations_contract::ask::Nameable {
            resource: crate::place::resource(&room.id),
            accounts,
        })
    }

    pub(crate) fn takes_thread_replies(&self) -> bool {
        let Some(room) = &self.room else {
            return false;
        };
        match &*room.switches {
            Loadable::Ready(switches) | Loadable::Reloading(switches, _) => {
                !switches.contains(&(conversations_contract::Switch::Threads, false))
            }
            Loadable::Failed(_) => conversations_contract::Switch::Threads.default_on(),
            Loadable::Idle | Loadable::Loading(_) => false,
        }
    }

    pub(crate) fn settle_gates(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let id = room.id.clone();
        let reads_saved = room.saved.rests() && self.my_account().is_some();
        let resource = crate::place::resource(&id);
        let program = resource.program.clone();
        cx.stand(
            self,
            |chat| &mut room_of(chat).access,
            conversations_contract::ask::Access { resource },
            |access| access,
            |_, _| {},
        );
        cx.stand(
            self,
            |chat| &mut room_of(chat).switches,
            conversations_contract::ask::Switches { program },
            |switches| switches,
            |_, _| {},
        );
        self.follow_seal(&id, cx);
        self.follow_restarts(&id, cx);
        if reads_saved {
            self.read_saved(cx);
        }
        self.follow_afar(cx);
        self.follow_place_title(&id, cx);
        self.names().want(self.my_account());
        self.follow_head(cx);
    }

    fn follow_afar(&mut self, cx: &mut Context<Self>) {
        let (Some(asked), Some(again)) = (self.afar_asked(), self.afar_asked()) else {
            return;
        };
        let room = room_of(self);
        let stands = (room.afar_followed.as_ref()).is_some_and(|held| held.asks(again));
        if stands {
            return;
        }
        let id = room.id.clone();
        let standing = cx.watch(asked, move |chat, named, cx| {
            let named = match named {
                Ok(named) => named,
                Err(refusal) => return cx.log_refused("who can be named here", &refusal),
            };
            let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                return;
            };
            if room.afar != named {
                room.afar = named;
                cx.notify();
            }
        });
        room.afar_followed = Some(standing);
    }

    fn follow_head(&mut self, cx: &mut Context<Self>) {
        if self.inline_post().is_some() {
            return;
        }
        let Some(room) = &mut self.room else { return };
        if room.head_followed.is_some() {
            return;
        }
        let id = room.id.clone();
        let Some(asked) = queries::heads(&id) else {
            return;
        };
        let standing = cx.watch(asked, move |chat, heads, cx| match heads {
            Ok(heads) if chat.room_id() == id => {
                chat.head_arrived(heads.first().map(|(_, head)| *head), cx);
            }
            Ok(_) => {}
            Err(refusal) => cx.log_refused("the conversation's head", &refusal),
        });
        room.head_followed = Some(standing);
    }

    fn head_arrived(&mut self, head: Option<u64>, cx: &mut Context<Self>) {
        let fell_behind = self.window_fell_behind(head);
        self.head = head;
        if self.landed_on_head() {
            self.reached_head();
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
        let title = match self.reports.opened {
            true => crate::words::REPORTS.to_owned(),
            false => (self.room.as_ref())
                .and_then(|room| self.named(&room.id).map(str::to_owned))
                .unwrap_or_default(),
        };
        cx.set_title(title);
    }
}

/// Whether a route names a message to stand at, and not only the place or the thread it is in.
pub(crate) fn names_a_message(seq: u64, thread: Option<u64>) -> bool {
    seq > 0 && thread != Some(seq)
}

fn unlanded(refusal: &Error) -> String {
    let why = design::sentence(refusal);
    match refusal.code == queries::MESSAGE_UNAVAILABLE {
        true => why,
        false => words::unreadable_room(&why),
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

    pub(crate) fn has_no_replies(&self) -> bool {
        match self.replies.ready() {
            Some(replies) => replies.is_empty(),
            None => {
                let row = self.root_row.as_ref();
                self.replies.is_loading() && row.is_some_and(|row| row.reply_count == 0)
            }
        }
    }

    fn lays_its_list_anew(&mut self) {
        let mut drawn = self.drawn.borrow_mut();
        let aim = drawn.aim.take();
        *drawn = Drawn {
            aim,
            ..Drawn::default()
        };
    }

    fn opened(&mut self, OpenedThread { page, has_newer }: OpenedThread) {
        self.answered(page.root);
        self.replies = Loadable::Ready(page.rows.into());
        self.has_older = page.next.is_some();
        self.has_newer = has_newer;
        if self.target == 0 {
            self.drawn.borrow_mut().aim.get_or_insert(crate::Aim::End);
        }
    }

    fn starts_over(&mut self, page: Page<MsgRow>, aim: crate::Aim) {
        self.target = 0;
        self.scroll = ThreadScroll::AtEnd;
        self.drawn.borrow_mut().aim = Some(aim);
        self.opened(OpenedThread {
            page,
            has_newer: false,
        });
    }

    // The list follows its foot from here on, and stands where its reader reads.
    fn reads_on(&mut self, newer: Page<MsgRow>) {
        self.has_newer = newer.next.is_some();
        if let Some(rows) = self.replies.ready_mut() {
            rows.extend(newer.rows);
        }
        if !self.has_newer {
            let mut drawn = self.drawn.borrow_mut();
            drawn.aim = drawn.aim.take().or(drawn.stood_at());
        }
    }

    fn extended(&mut self, older: Page<MsgRow>) {
        self.has_older = older.next.is_some();
        if let Some(rows) = self.replies.ready_mut() {
            rows.splice(0..0, older.rows);
        }
    }

    fn oldest(&self) -> Option<u64> {
        self.replies.ready()?.first().map(|row| row.seq)
    }

    fn newest(&self) -> Option<u64> {
        self.replies.ready()?.last().map(|row| row.seq)
    }

    pub(crate) fn span_landed(&mut self, span: (u64, u64), page: Page<MsgRow>) -> bool {
        let root_moved = self.answered(page.root);
        let is_held = self.has_newer && self.oldest().zip(self.newest()) == Some(span);
        let moved = is_held && self.replies.ready().is_some_and(|held| **held != page.rows);
        if moved {
            self.has_newer = !page.rows.is_empty();
            self.replies = Loadable::Ready(page.rows.into());
        }
        root_moved || moved
    }

    pub(crate) fn tail_landed(&mut self, tail: Tail, page: Page<MsgRow>) -> bool {
        let is_read_above = self.scroll == ThreadScroll::Reading;
        let held = self.replies.ready().filter(|_| is_read_above);
        let is_short_of_it = held.is_some_and(|held| stops_short_of(held, &page).is_some());
        let root_moved = self.answered(page.root);
        if is_short_of_it {
            self.has_newer = true;
            return true;
        }
        let Some(replies) = self.replies.ready_mut() else {
            return root_moved;
        };
        let laid = lay_tail(replies, tail, page.rows, page.next.is_some());
        self.has_older |= laid.starts_over;
        root_moved || laid.moved
    }
}

impl Room {
    pub(crate) fn is_of(&self, row: &MsgRow) -> bool {
        row.root_key == crate::place::address(&self.id).root_key()
    }

    pub(crate) fn is_there(&self) -> bool {
        matches!(self.access.ready(), Some(Some(_)))
    }

    /// The row a room opened at a message lands on: that message, or the root of the thread it is in.
    pub(crate) fn landing(&self) -> Option<u64> {
        let is_aimed = self.landed && self.target != 0;
        let target = is_aimed.then_some(self.target)?;
        let row = self.messages.ready()?.iter().find(|row| row.seq == target);
        Some(row.and_then(|row| row.thread).unwrap_or(target))
    }

    fn refused(&mut self, refusal: Error) {
        self.messages = Loadable::Failed(refusal);
        self.was_shown = true;
    }

    /// Nothing of the room was on the screen yet.
    pub(crate) fn is_first_read(&self) -> bool {
        self.messages.is_loading() & !self.was_shown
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
            access: rested(self.access),
            afar: self.afar,
            switches: rested(self.switches),
            speakers: rested(self.speakers),
            messages,
            has_older: self.has_older,
            in_channel: self.in_channel,
            placement_asked: self.placement_asked,
            saved: rested(self.saved),
            read_to: self.read_to,
            landed: self.landed,
            has_newer: self.has_newer,
            at_tail: self.at_tail,
            reactors: self.reactors,
            spoken: self.spoken,
            closed: self.closed,
            ..Room::default()
        }
    }

    /// The room at its head: no longer a window around a landing.
    fn live(&mut self) {
        self.landed = false;
        self.has_newer = false;
        self.target = 0;
        self.at_tail = true;
    }

    pub(crate) fn key_of(&self, seq: u64) -> Option<String> {
        let row = self.messages.ready()?.iter().find(|row| row.seq == seq)?;
        Some(row.message_id.clone())
    }

    pub(crate) fn seq_of(&self, key: &str) -> Option<u64> {
        let rows = self.messages.ready()?;
        rows.iter()
            .find(|row| row.message_id == key)
            .map(|row| row.seq)
    }

    pub(crate) fn hold_from(&mut self, stood: u64, page: usize, said_alone: bool) -> bool {
        let Some(rows) = self.messages.ready() else {
            return false;
        };
        let above: Vec<u64> = (rows.iter())
            .take_while(|row| row.seq < stood)
            .filter(|row| self.in_timeline(row) && is_told(row, said_alone))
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

    pub(crate) fn held_past(&self, shown_to: u64, page: usize, said_alone: bool) -> Option<u64> {
        let rows = self.messages.ready()?;
        let below: Vec<u64> = (rows.iter())
            .skip_while(|row| row.seq <= shown_to)
            .filter(|row| self.in_timeline(row) && is_told(row, said_alone))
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
        self.has_newer = true;
        self.at_tail = false;
        self.target = 0;
        self.read_to = 0;
        self.newer = None;
        self.settle();
    }

    fn opened_roots(&self) -> impl DoubleEndedIterator<Item = u64> + '_ {
        let place_opens_threads = crate::place::threads(&self.id);
        self.threads.roots().filter(move |_| place_opens_threads)
    }

    pub(crate) fn lists(&self, seq: u64) -> bool {
        let listed = self.messages.ready();
        listed.is_some_and(|rows| rows.binary_search_by_key(&seq, |row| row.seq).is_ok())
    }

    fn keep_only(&mut self, held: &BTreeSet<u64>) {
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
            let (lands, focused) = (self.lands.is_some(), self.focused.map(|(pane, _)| pane));
            let is_landed_on = |root| lands & (focused == Some(Pane::Thread(root)));
            (self.threads).retain(|root| roots.contains(&root) || is_landed_on(root));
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
            let thread = p.thread.and_then(|root| self.threads.get(root));
            let replied = thread.is_some_and(|thread| shown(p, thread.replies.ready()));
            let indexed = replied || shown(p, messages);
            if indexed {
                self.indexed.insert(p.message_id.clone());
            }
            !indexed
        });
        let held: BTreeSet<u64> = self.held().rows().map(|row| row.seq).collect();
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

    pub(crate) fn tail_landed(
        &mut self,
        tail: Tail,
        answer: Page<MsgRow>,
        (page, said_alone): (usize, bool),
        cx: &mut Context<Conversation>,
    ) {
        self.note_counts(&answer.rows);
        let Some(rows) = self.messages.ready_mut() else {
            return;
        };
        let laid = lay_tail(rows, tail, answer.rows, answer.next.is_some());
        self.has_older |= laid.starts_over;
        let newest = (self.messages.ready())
            .and_then(|rows| rows.last())
            .map(|row| row.seq);
        let trimmed_above =
            self.at_tail && newest.is_some_and(|newest| self.hold_from(newest, page, said_alone));
        self.rows_moved(laid.moved || trimmed_above, cx);
    }

    pub(crate) fn span_landed(
        &mut self,
        (first, last): (u64, u64),
        mut fresh: Vec<MsgRow>,
        cx: &mut Context<Conversation>,
    ) {
        let held = edge(self, Side::Older).zip(self.messages.ready().and_then(|rows| rows.last()));
        let moved_since = held.map(|(oldest, newest)| (oldest, newest.seq)) != Some((first, last));
        if moved_since {
            return;
        }
        fresh.retain(|row| (first..=last).contains(&row.seq));
        let moved = self.messages.ready().map(|held| &**held) != Some(&fresh);
        if moved {
            self.note_counts(&fresh);
            self.messages = Loadable::Ready(fresh.into());
        }
        self.rows_moved(moved, cx);
    }

    pub(crate) fn rows_moved(&mut self, moved: bool, cx: &mut Context<Conversation>) {
        let pending = self.pending.len();
        self.settle();
        if moved || self.pending.len() != pending {
            cx.notify();
        }
        self.read_placement(cx);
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
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn read_placement(&mut self, cx: &mut Context<Conversation>) {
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

    pub(crate) fn seqs_where(&self, picks: fn(&MsgRow) -> bool) -> Vec<u64> {
        let filtered = self.filter.iter().flat_map(|filter| filter.pages.rows());
        let held = self.held();
        let picked = (held.rows().chain(filtered)).filter(|row| picks(row));
        let seqs: BTreeSet<u64> = picked.map(|row| row.seq).collect();
        seqs.into_iter().collect()
    }
}

fn rested<T>(mut slot: Reread<T>) -> Reread<T> {
    slot.rest();
    slot
}

struct Laid {
    moved: bool,
    starts_over: bool,
}

/// The newest of the rows `held`, where rows stand between it and the oldest of `page` that nobody
/// read.
fn stops_short_of(held: &[MsgRow], page: &Page<MsgRow>) -> Option<u64> {
    let (newest_held, oldest_read) = (held.last()?.seq, page.rows.first()?.seq);
    let is_cut_short = page.next.is_some();
    (is_cut_short && oldest_read > newest_held).then_some(newest_held)
}

fn lay_tail(
    held: &mut Stamped<Vec<MsgRow>>,
    tail: Tail,
    mut fresh: Vec<MsgRow>,
    cut_short: bool,
) -> Laid {
    let oldest = held.first().map_or(0, |row| row.seq);
    fresh.drain(..fresh.partition_point(|row| row.seq < oldest));
    let answered_from = fresh.first().map_or(u64::MAX, |row| row.seq);
    let reaches = held.last().is_some_and(|row| row.seq >= answered_from);
    let covered_from = match (cut_short, reaches) {
        (false, _) => tail.from,
        (true, true) => answered_from,
        (true, false) => 0,
    };
    let kept = held.partition_point(|row| row.seq < covered_from);
    let moved = held[kept..] != fresh[..];
    if moved {
        held.truncate(kept);
        held.extend(fresh);
    }
    Laid {
        moved,
        starts_over: cut_short && !reaches,
    }
}

/// Whether a timeline draws `row`: one told with its words alone (`Given::said_alone`) leaves out the
/// notices nobody replied to, so they take no room on the screen and count for none.
pub(crate) fn is_told(row: &MsgRow, said_alone: bool) -> bool {
    !(said_alone && row.is_a_notice_alone())
}

fn edge(room: &Room, side: Side) -> Option<u64> {
    let rows = room.messages.ready()?;
    match side {
        Side::Older => rows.first().map(|row| row.seq),
        Side::Newer => rows.last().map(|row| row.seq.max(room.read_to)),
    }
}

pub(crate) fn room_of(chat: &mut Conversation) -> &mut Room {
    chat.room.get_or_insert_default()
}

struct BackAt {
    anchor: Option<Anchor>,
    landed: bool,
}

/// What opens a thread: the message the frame's own route named stands in it, a press, which may ask to
/// write a reply there, or the room's list of topics by itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Opening {
    Landing,
    Pressed { to_write: bool },
    Unasked,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub(crate) enum Landing {
    Stood,
    Newest,
    ThreadAlone,
    Around(u64),
    Link(u64),
    Routed(u64),
}

impl Landing {
    fn is_a_link(&self) -> bool {
        matches!(self, Landing::Link(_) | Landing::Routed(_))
    }

    fn seq(&self) -> u64 {
        match self {
            Landing::Stood | Landing::Newest | Landing::ThreadAlone => 0,
            Landing::Around(seq) | Landing::Link(seq) | Landing::Routed(seq) => *seq,
        }
    }
}

/// A landing whose rows are being read. That read ends with the code that asked, so the next asks again.
#[derive(Serialize, Deserialize)]
pub(crate) struct Lands {
    on: Landing,
    #[serde(skip)]
    _read: Option<view::Task<()>>,
}

impl Lands {
    pub(crate) fn on(&self) -> Landing {
        self.on
    }
}

/// A landing a route named, whether this view shows it yet, and whether it told its embedder so.
pub(crate) struct RouteLanding {
    place: String,
    thread: Option<u64>,
    seq: u64,
    shown: bool,
    told: bool,
}
