//! What a press does: the message menus, the writes (reactions and deletes), copying and links.
use conversations_contract::MsgRow;
use conversations_contract::Principal;
use view::accounts::Names;
use view::prelude::*;
use view::sentence;

use crate::composer::Target;
use crate::message::{Around, ChatMessage, chat_message, mark_message_groups, unread_seq, zone};
use crate::pressed_on::Holder;
use crate::state::{RowStamps, Spot};
use crate::{
    Closing, Control, Conversation, CopyRange, Folded, InThread, Menu, Mode, Pane, links, queries,
    words,
};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use view::stamped::Stamped;
use view::{Paged, Reading};

/// The answer a copy gives where the control it came from is gone by then, a menu's row.
pub(crate) const COPIED: &str = "chat-copied";

impl Conversation {
    // ---------- menus ----------

    pub(crate) fn press_message(&mut self, pane: Pane, seq: u64, press: &ClickEvent) {
        if seq == 0 {
            return;
        }
        match press {
            ClickEvent::Keyboard(_) => self.choose(pane, seq),
            by_hand if by_hand.modifiers().shift => {
                let starts = self.copy.filter(|range| range.pane == pane);
                let from = starts.map_or(seq, |range| range.anchor);
                self.take(pane, from, seq);
            }
            _ => {
                self.let_go();
                self.copy = Some(CopyRange::starts_at(pane, seq));
            }
        }
    }

    fn choose(&mut self, pane: Pane, seq: u64) {
        let is_chosen = self.chosen() == Some((pane, seq));
        self.let_go();
        if !is_chosen {
            self.menu = Some(Menu::new(pane, seq, Mode::Toolbar, Spot::Keys));
            self.copy = Some(CopyRange::starts_at(pane, seq));
        }
    }

    fn take(&mut self, pane: Pane, from: u64, to: u64) {
        self.menu = None;
        self.copy = Some(CopyRange {
            pane,
            anchor: from,
            head: Some(to),
        });
    }

    pub(crate) fn take_to(&mut self, pane: Pane, from: u64, to: u64) {
        let taken = self.copy.filter(|_| self.takes(pane));
        self.take(pane, taken.map_or(from, |range| range.anchor), to);
    }

    /// The chosen message and the copy range let go: Escape, a press
    /// anywhere else, the arrows moving to another message. A menu open
    /// over the message (More, the picker, the confirmation, the edit
    /// field) is dismissed by its own overlay, not here.
    pub(crate) fn let_go(&mut self) -> bool {
        let anything_showed = self.holds();
        if self.chosen().is_some() {
            self.menu = None;
        }
        self.copy = None;
        anything_showed
    }

    pub(crate) fn holds(&self) -> bool {
        self.chosen().is_some() || self.copy.is_some_and(|range| range.head.is_some())
    }

    fn chosen(&self) -> Option<Holder> {
        let menu = self.menu.as_ref()?;
        (menu.mode == Mode::Toolbar).then_some((menu.pane, menu.seq))
    }

    pub(crate) fn pointer_on_chosen(&self) -> bool {
        let pointed = self.hovered.map(|hovered| hovered.key);
        self.chosen().is_some_and(|chosen| pointed == Some(chosen))
    }

    /// Opens the menu of the message at `seq` in `mode` and hands the keys
    /// to what the desktop draws for it: the edit's field, the profile
    /// card's first button, the delete's Cancel, the menu's own focus.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn open_menu(
        &mut self,
        pane: Pane,
        seq: u64,
        mode: Mode,
        from: Spot,
        window: &mut view::Window,
        cx: &mut Context<Self>,
    ) {
        if !self.show_menu(pane, seq, mode, from, cx) {
            return;
        }
        let opens_under_the_list = mode == Mode::Editing && !cx.touch();
        self.stands_as_it_opens(opens_under_the_list, from, window);
        match self.editing() {
            // the edit field takes the keys as it opens: what is typed
            // edits, and Enter saves; left in the room's composer, the
            // typing was a new message and Enter sent it
            Some(target) => crate::composer::focus(window, &target.key()),
            None if mode == Mode::Profile => {
                window.focus(crate::ui::menu::card::focus_key(self, pane, seq))
            }
            None if mode == Mode::Proof => {}
            None => window.focus(crate::ui::menu::focus_key(pane, mode)),
        }
    }

    /// Opens the menu of the message at `seq` in `mode`, its edit's draft
    /// seeded and its picker fresh, and moves no keys. Where no menu opens
    /// over the messages, it opens the message in its room instead.
    pub(crate) fn show_menu(
        &mut self,
        pane: Pane,
        seq: u64,
        mode: Mode,
        from: Spot,
        cx: &mut Context<Self>,
    ) -> bool {
        if seq == 0 {
            return false;
        }
        if !self.opens_over() {
            self.open_in_its_room(Some(seq), cx);
            return false;
        }
        if mode == Mode::Editing {
            let Some(body) = self.edit_body(pane, seq) else {
                return false;
            };
            self.seed_edit(pane, seq, body, cx);
        }
        if mode == Mode::Reactions {
            self.picker = Default::default();
        }
        let mut menu = Menu::new(pane, seq, mode, from);
        if mode == Mode::Selecting {
            let Some(words) = self.words_to_select(pane, seq) else {
                return false;
            };
            menu.words = Some(words);
        }
        let reopened = self
            .menu
            .as_ref()
            .is_some_and(|menu| menu.pane == pane && menu.seq == seq && menu.mode == mode);
        if !reopened {
            self.menu_on = None;
        }
        self.menu = Some(menu);
        self.lift = self.lift.opened_anew();
        self.menu_cursor = 0;
        self.menu_at_pointer = false;
        true
    }

    fn seed_edit(&mut self, pane: Pane, seq: u64, body: String, cx: &mut Context<Self>) {
        let target = Target::Edit {
            channel: self.room_id(),
            seq,
        };
        let choices = self.mention_choices(&body);
        let kept = self.kept_files(pane, seq);
        let edited = self.message_id_at(pane, seq);
        let over = self.as_opened(&body);
        let mut draft = self.drafts.entry(&target.key(), cx);
        draft.seed(&body, &choices);
        draft.kept = kept;
        draft.edited = edited;
        draft.over = over;
    }

    pub(crate) fn unfold_menu(&mut self) {
        let Some(menu) = self.menu.as_mut() else {
            return;
        };
        menu.mode = match menu.mode {
            Mode::More => Mode::Lifted,
            _ => Mode::More,
        };
    }

    pub(crate) fn close_menu(&mut self) {
        self.menu = None;
        self.menu_on = None;
        self.reactors_shown = None;
    }

    pub(crate) fn who_chose(&self, seq: u64, emoji: &str, count: u64) -> String {
        let reactors = self.room.as_ref().and_then(|room| room.reactors.get(&seq));
        let Some(some) = reactors.and_then(|reactors| reactors.get(emoji)) else {
            return String::new();
        };
        let named = some.by.iter().map(|by| self.names().author(by));
        let named: Vec<String> = named.filter(|name| !name.is_empty()).collect();
        let others = count.saturating_sub(some.by.len() as u64);
        words::who_chose(&named, others.max(u64::from(some.more)))
    }

    pub(crate) fn show_reactors(
        &mut self,
        (pane, seq): Holder,
        emoji: String,
        cx: &mut Context<Self>,
    ) {
        let opened = self.show_menu(pane, seq, Mode::Reactors, self.layout.pressed(), cx);
        if !opened {
            return;
        }
        let resource = crate::place::resource(&self.room_id());
        self.reactors_of = emoji.clone();
        let read = move |reading: &Reading, after| {
            queries::reactors_page(reading.host(), resource.clone(), seq, emoji.clone(), after)
        };
        self.reactors_shown = Some(Paged::new(read, |chat| chat.reactors_shown.as_mut(), cx));
    }

    pub(crate) fn more_reactors(&mut self, cx: &mut Context<Self>) {
        if let Some(reactors) = &mut self.reactors_shown {
            reactors.more(cx);
        }
    }

    /// Presses `control` of the message at `seq`: what its click does.
    pub(crate) fn act(
        &mut self,
        (pane, seq): Holder,
        control: Control,
        from: Spot,
        window: &mut view::Window,
        cx: &mut Context<Self>,
    ) {
        match control {
            Control::Profile(_) => self.open_menu(pane, seq, Mode::Profile, from, window, cx),
            Control::Proof => self.open_menu(pane, seq, Mode::Proof, from, window, cx),
            Control::ProgramOpen(link) => self.open_link(link, cx),
            Control::Reaction { emoji, add } => self.react(seq, emoji, add, cx),
            Control::ThumbsUp => self.react(seq, "👍".into(), true, cx),
            Control::AddReaction | Control::React => {
                self.open_menu(pane, seq, Mode::Reactions, from, window, cx)
            }
            Control::More => self.open_menu(pane, seq, Mode::More, from, window, cx),
            Control::Save => self.toggle_saved(seq, cx),
            Control::Fold(id) => {
                let opens = self.toggle_fold(pane, &id, cx);
                self.text_stands_as_it_opens(Some(pane), opens, from, window);
            }
            Control::Unfold(key) => {
                let opens = self.toggle_opened(&key, cx);
                self.stands_as_it_opens(opens, from, window);
            }
            Control::Replies(at) => self.toggle_thread(at, cx),
            Control::Thread(at) => self.reply_in_thread(at, cx),
            Control::Approve => self.approve_proposal(pane, seq, cx),
            Control::Decline => self.decline_proposal(pane, seq, cx),
            Control::PostOutcome => self.post_proposal_outcome(pane, seq, cx),
            Control::Work {
                agent,
                conversation,
            } => self.open_work(agent, conversation, cx),
            Control::Accessory { message, slot } => self.act_accessory(message, slot, cx),
        }
    }

    pub(crate) fn edit_body(&self, pane: Pane, seq: u64) -> Option<String> {
        let row = self.shown(pane).row(seq)?.clone();
        let message = chat_message(row, self.names(), &links::Rooms::default(), &self.stored);
        self.editable(pane, seq).then_some(message.edit_body)
    }

    pub(crate) fn in_thread(&self, pane: Pane, seq: u64) -> InThread {
        let shown = self.shown(pane);
        InThread::of(seq, shown.row(seq).and_then(|row| row.thread))
    }

    pub(crate) fn messages(&self, pane: Pane) -> Rc<[ChatMessage]> {
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let folded = drawn.folded.as_ref();
        folded.map_or_else(|| Rc::from([]), |folded| folded.messages.clone())
    }

    pub(crate) fn leaves_out(&self, pane: Pane, row: &MsgRow) -> bool {
        pane == Pane::Timeline && !crate::room::is_told(row, self.said_alone)
    }

    pub(crate) fn looks_for_words(&self) -> bool {
        let Some(room) = self.room.as_ref().filter(|_| self.said_alone) else {
            return false;
        };
        let has_read = room.messages.ready().is_some_and(|rows| !rows.is_empty());
        let may_read_on = room.has_older && room.older_failed.is_none();
        has_read && may_read_on && self.messages(Pane::Timeline).is_empty()
    }

    pub(crate) fn settle_words(&mut self, cx: &mut Context<Self>) {
        self.fold(Pane::Timeline);
        if self.looks_for_words() {
            self.load_older(cx);
        }
    }

    pub(crate) fn fold(&self, pane: Pane) -> Rc<[ChatMessage]> {
        let names = self.names();
        let read = self.read_to(pane);
        let lay = self.laid_out(pane);
        let around = Around {
            under: self.hangs_under(pane),
            restarts: (self.room.as_ref()).map_or_else(Vec::new, |room| room.restarts.clone()),
            unfolded: self.unfolded(pane),
        };
        let (zone, spoken) = (zone(), sentence::spoken());
        let rooms = &self.rooms_shown;
        let stored = &self.stored;
        let stamps = self.row_stamps(pane);
        let facts = &self.origins.facts;
        let origin_labels = self.origin_labels();
        let held_above = pane == Pane::Timeline
            && (self.room.as_ref()).is_some_and(|room| room.filter.is_none() && room.has_older);
        let landing = self.room.as_ref().and_then(|room| room.landing());
        let locks = self.locks(pane);
        let drawn = self.drawn(pane);
        let mut drawn = drawn.borrow_mut();
        let aimed_at = drawn.aim.as_ref().and_then(|aim| aim.row());
        let aimed_at = aimed_at.map(str::to_owned);
        let is_stood_on = |row: &MsgRow| {
            landing == Some(row.seq) || aimed_at.as_deref() == Some(row.message_id.as_str())
        };
        let same = |folded: &&Folded| {
            folded.stamps == stamps
                && folded.held_above == held_above
                && folded.opened_on == drawn.opened_on
                && !folded.held_back.as_ref().is_some_and(is_stood_on)
                && folded.said_alone == self.said_alone
                && folded.read == read
                && folded.lay == lay
                && folded.around == around
                && folded.zone == zone
                && folded.spoken == spoken
                && folded.today == self.today
                && folded.locks == locks
                && folded.names == *names
                && Rc::ptr_eq(&folded.rooms, rooms)
                && folded.stored == *stored
                && folded.facts == *facts
                && folded.origin_labels == origin_labels
        };
        if let Some(folded) = drawn.folded.as_ref().filter(same) {
            return folded.messages.clone();
        }
        if self.opens_anew(pane, drawn.folded.as_ref()) {
            drawn.folded = None;
            return Rc::from([]);
        }
        let forming = self.forming(pane);
        let shown = self.shown(pane);
        let mut timeline = crate::read::Timeline::default();
        let listed_then_forming = (shown.rows()).chain(forming.iter().map(|one| &one.row));
        let (sealed, mut rows): (Vec<bool>, Vec<MsgRow>) =
            view::keyed(listed_then_forming, |row| row.message_id.clone())
                .filter(|(_, row)| {
                    let is_left_out = self.leaves_out(pane, row);
                    if is_left_out {
                        timeline.leave_out(row);
                    }
                    !is_left_out
                })
                .map(|(_, row)| (locks.seals(row), self.opened_row(row)))
                .unzip();
        // a row as it was folded last, under the same names and rooms, keeps its message: a
        // change folds only the rows it moved, however many the room holds
        let before = drawn.folded.as_ref().filter(|folded| {
            folded.names == *names
                && folded.spoken == spoken
                && Rc::ptr_eq(&folded.rooms, rooms)
                && folded.stored == *stored
        });
        let before: BTreeMap<&str, (&MsgRow, &ChatMessage)> = before
            .into_iter()
            .flat_map(|folded| folded.rows.iter().zip(folded.messages.iter()))
            .map(|(row, message)| (row.message_id.as_str(), (row, message)))
            .collect();
        let opened_the_list = drawn.folded.as_ref().and_then(|was| was.messages.first());
        let is_held_back = |row: &MsgRow| {
            let stands_there = opened_the_list.is_some_and(|first| first.id == row.message_id);
            held_above && rows.len() > 1 && !stands_there && !is_stood_on(row)
        };
        let context = usize::from(rows.first().is_some_and(is_held_back));
        let closing = self.closing(pane, &rows[context..], drawn.folded.as_ref(), names);
        let mut messages: Vec<ChatMessage> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let on_timeline = pane == Pane::Timeline && index >= context;
                if on_timeline {
                    timeline.include(row);
                }
                match before.get(row.message_id.as_str()) {
                    Some((was, message)) if *was == row => (*message).clone(),
                    _ => chat_message(row.clone(), names, rooms, stored),
                }
            })
            .collect();
        let whence = crate::origins::Whence {
            names,
            labels: &origin_labels,
            shown_at: self.shown_at(),
            chain: &self.session.chain_id,
        };
        for (row, message) in rows.iter().zip(&mut messages) {
            let answer = (forming.iter()).find(|one| one.row.message_id == row.message_id);
            message.unlisted = answer.map(|one| one.unlisted());
            let labelled = message.agent && !message.deleted;
            let post = labelled.then(|| facts.post(row)).flatten();
            message.origin = post
                .filter(|post| post.message == message.id)
                .map(|post| crate::origins::origin(&post.work, &message.from, &whence));
            message.post = post.cloned();
            let led = labelled.then(|| self.led(row)).flatten();
            message.led = led.map(Rc::new);
            let delivery = (message.pending)
                .then(|| self.delivery_for(&message.id, message.thread))
                .flatten();
            message.failed = delivery.as_ref().is_some_and(|post| post.stopped());
            message.waits =
                (delivery.as_ref()).is_some_and(|post| self.waits_for_the_network(post));
            message.sent_at = delivery.as_ref().and_then(|post| post.sent_at);
            message.is_sent = delivery.is_some_and(|post| post.counts_as_sent());
            message.opened_on = drawn.opened_on == Some(row.seq);
        }
        for (message, sealed) in messages.iter_mut().zip(sealed) {
            message.sealed = sealed;
            message.just_sealed = false;
            message.took = Default::default();
        }
        if let (Some(row), Some(message)) = (rows.last(), messages.last_mut()) {
            message.just_sealed = message.sealed && locks.stands_by(row);
        }
        if let Some(root) = pane.root() {
            count_what_stands(root, &rows, &mut messages);
        }
        mark_message_groups(&mut messages, read.as_ref(), &around, self.today, &lay);
        let held_back = rows.drain(..context).next();
        messages.drain(..context);
        if let Some(was) = &drawn.folded {
            let line = (
                unread_seq(&was.messages, was.read.as_ref()),
                unread_seq(&messages, read.as_ref()),
            );
            for place in &closing {
                let Some(next) = messages.get_mut(place.above) else {
                    continue;
                };
                let Some(stood) = was.messages.iter().find(|was| was.id == next.id) else {
                    continue;
                };
                next.takes_over(stood, line);
            }
        }
        let messages: Rc<[ChatMessage]> = messages.into();
        drawn.folded = Some(Folded {
            timeline: Rc::new(timeline),
            stamps,
            held_above,
            held_back,
            opened_on: drawn.opened_on,
            said_alone: self.said_alone,
            rows,
            names: names.clone(),
            rooms: rooms.clone(),
            stored: stored.clone(),
            facts: facts.clone(),
            origin_labels,
            read,
            lay,
            around,
            zone,
            spoken,
            today: self.today,
            locks,
            messages: messages.clone(),
            closing,
        });
        messages
    }

    fn closing(
        &self,
        pane: Pane,
        rows: &[MsgRow],
        before: Option<&Folded>,
        names: &Names,
    ) -> Vec<Closing> {
        let Some(before) = before else {
            return Vec::new();
        };
        let stood = before.rows.iter().map(|row| &row.message_id);
        let closed = before.closing.iter().map(|place| &place.id);
        let drawn: BTreeSet<&String> = stood.chain(closed).collect();
        let mut above = 0;
        let mut closing = Vec::new();
        let shown = self.shown(pane);
        for row in shown.held() {
            let stands_next =
                (rows.get(above)).is_some_and(|next| next.message_id == row.message_id);
            let by_a_person = names.program(&row.author).is_none();
            let left = !row.stands() && by_a_person && drawn.contains(&row.message_id);
            match (stands_next, left) {
                (true, _) => above += 1,
                (false, true) => closing.push(Closing {
                    id: row.message_id.clone(),
                    above,
                    time: row.time,
                }),
                (false, false) => {}
            }
        }
        closing
    }

    pub(crate) fn row_stamps(&self, pane: Pane) -> RowStamps {
        let Some(room) = &self.room else {
            return RowStamps::default();
        };
        RowStamps {
            messages: room.messages.ready().map(Stamped::stamp),
            pending: (!self.is_short_of_its_newest(pane)).then(|| room.pending.stamp()),
            thread: (pane.root().and_then(|root| room.threads.get(root))).map(|thread| {
                let root_row = (self.has_root_row(pane)).then(|| thread.root_row.stamp());
                let replies = thread.replies.ready().map(Stamped::stamp);
                (thread.root, replies, root_row)
            }),
            in_channel: Some(room.in_channel.stamp()),
            opened: self.opened.stamp(&room.id),
            hears: self.may_open(),
            filter: room.filter.as_ref().map(|filter| filter.stamp),
            forming: room.answers.forming.stamp(),
            story: room.telling.stamp,
        }
    }

    /// Who wrote the message at `seq`.
    pub(crate) fn author(&self, pane: Pane, seq: u64) -> Option<Principal> {
        (self.shown(pane).row(seq)).map(|row| row.author.clone())
    }

    // Whether the reader wrote the message at `seq`: who edits it before policies (`may_edit`).
    pub(crate) fn wrote(&self, pane: Pane, seq: u64) -> bool {
        let Some(me) = self.me() else { return false };
        (self.shown(pane).rows()).any(|row| row.seq == seq && row.author == me)
    }

    pub(crate) fn editable(&self, pane: Pane, seq: u64) -> bool {
        self.shown(pane)
            .rows()
            .any(|row| row.seq == seq && !row.deleted && row.notice().is_none() && !row.is_sealed())
    }

    pub(crate) fn may_delete(&self, pane: Pane, seq: u64) -> bool {
        self.wrote(pane, seq) && self.may_edit(pane, seq)
    }

    // ---------- writes ----------

    pub(crate) fn react(&mut self, seq: u64, emoji: String, add: bool, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        if channel_id.is_empty() || seq == 0 {
            return;
        }
        if self
            .menu
            .as_ref()
            .is_some_and(|m| m.mode == Mode::Reactions)
        {
            self.menu = None;
        }
        if add {
            crate::emoji::remember(&mut self.recent_emoji, &emoji);
            self.save_emoji(cx);
        }
        let op = if add {
            conversations_contract::Op::React {
                resource: crate::place::resource(&channel_id),
                seq,
                emoji,
                on: true,
            }
        } else {
            conversations_contract::Op::React {
                resource: crate::place::resource(&channel_id),
                seq,
                emoji,
                on: false,
            }
        };
        self.submit(op, cx);
    }

    pub(crate) fn delete_armed(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.as_mut() else {
            return;
        };
        let asks_to_delete = menu.mode == Mode::Delete && !menu.sent;
        if !asks_to_delete {
            return;
        }
        menu.sent = true;
        let menu = menu.clone();
        let delete = conversations_contract::Op::Delete {
            resource: crate::place::resource(&self.room_id()),
            seq: menu.seq,
        };
        let deleted = self.message_id_at(menu.pane, menu.seq);
        let seq = menu.seq;
        self.submit_then(
            delete,
            move |chat, cx| {
                chat.answered_delete(seq);
                chat.read_refused(deleted, cx)
            },
            move |chat, _| chat.answered_delete(seq),
            cx,
        );
    }

    pub(crate) fn settle_delete(&mut self, cx: &mut Context<Self>) {
        let is_done = |menu: &Menu| {
            let shown = self.shown(menu.pane);
            let is_deleted = |row: &MsgRow| row.seq == menu.seq && row.deleted;
            menu.mode == Mode::Delete && shown.held().any(is_deleted)
        };
        if self.menu.as_ref().is_some_and(is_done) {
            self.close_menu();
            cx.notify();
        }
    }

    fn answered_delete(&mut self, seq: u64) {
        let asked = |menu: &Menu| menu.sent && menu.seq == seq;
        if self.menu.as_ref().is_some_and(asked) {
            self.close_menu();
        }
    }

    // ---------- copying and links ----------

    pub(crate) fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
        if !text.is_empty() {
            let written = cx.host().ask::<ClipboardWrite>(text);
            self.copying(written, words::copied(label), cx);
        }
    }

    /// Says `said` over the messages for a moment once the clipboard holds it, or why it does not.
    pub(crate) fn copying(
        &mut self,
        written: impl Future<Output = Result<(), Error>> + 'static,
        said: String,
        cx: &mut Context<Self>,
    ) {
        self.notice.clear();
        cx.notify();
        let landed = cx.land(written, move |chat, written, cx| {
            match written {
                Ok(()) => {
                    chat.copied = said;
                    chat.answers.give(COPIED, cx);
                }
                Err(refusal) => chat.notice = design::sentence(&refusal),
            }
            cx.notify();
        });
        landed.detach();
    }

    pub(crate) fn copy_code(&mut self, text: String, control: &str, cx: &mut Context<Self>) {
        design::copies(text, control.to_owned(), |chat| &mut chat.answers, cx);
    }

    /// The copy range as one run of text, to the clipboard.
    pub(crate) fn copy_range(&mut self, cx: &mut Context<Self>) {
        let Some(range) = self.copy else { return };
        let lines: Vec<String> = self
            .messages(range.pane)
            .iter()
            .filter(|m| range.holds(range.pane, m.seq))
            .map(|m| format!("{}: {}", m.author, self.text_of(m)))
            .collect();
        if lines.is_empty() {
            return;
        }
        let label = say!(count_of_messages, count = lines.len());
        self.copy_text(lines.join("\n"), &label, cx);
    }

    pub(crate) fn copy_count(&self) -> usize {
        let Some(range) = self.copy else { return 0 };
        (self.shown(range.pane).rows())
            .filter(|row| range.holds(range.pane, row.seq))
            .count()
    }

    /// None before the session names a chain: Copy message link is not offered.
    pub(crate) fn message_link(&self, seq: u64) -> Option<String> {
        let id = self.room_id();
        let chain = &self.session.chain_id;
        links::conversation_link(chain, &crate::place::address(&id), Some(seq))
    }

    pub(crate) fn open_in_its_room(&self, seq: Option<u64>, cx: &mut Context<Self>) {
        let address = crate::place::address(&self.room_id());
        match links::conversation_link(&self.session.chain_id, &address, seq) {
            Some(link) => cx.host().open_link(&link),
            None => cx.host().log("no link to open: the session names no chain"),
        }
    }

    fn direct_room_with(&self, author: &Principal) -> Option<String> {
        let mine = self.my_account()?;
        let face = self.names().face(author)?;
        self.chat.program()?;
        rooms_trait::direct::offers(mine, face).then(|| rooms_trait::direct::with(mine, face))
    }

    pub(crate) fn may_message(&self, author: &Principal) -> bool {
        self.direct_room_with(author).is_some()
    }

    pub(crate) fn message_author(&mut self, author: Principal, cx: &mut Context<Self>) {
        self.close_menu();
        let room = self.direct_room_with(&author);
        let link = room.and_then(|room| self.stored.room_link(&self.session.chain_id, &room));
        match link {
            Some(link) => cx.host().open_link(&link),
            None => cx
                .host()
                .log("no direct room to open: the session names no chain or reader"),
        }
    }

    pub(crate) fn settle_rooms(&mut self) {
        let rooms = links::Rooms::new(&self.session.chain_id)
            .with_names(self.named.links())
            .with_previews(self.preview_labels())
            .with_programs(self.stored.clone());
        let quotes = self.quote_spans(&rooms);
        let rooms = rooms.with_quotes(quotes);
        if *self.rooms_shown != rooms {
            self.rooms_shown = Rc::new(rooms);
        }
    }

    pub(crate) fn open_link(&mut self, link: String, cx: &mut Context<Self>) {
        match self.pressed_link(link) {
            Some(url) => cx.host().open_link(&url),
            None => cx.host().log("no link to open: the session names no chain"),
        }
    }

    pub(crate) fn open_in_pane(&mut self, link: String, cx: &mut Context<Self>) {
        self.close_menu();
        match self.pressed_link(link) {
            Some(url) => cx.host().open_link_beside(&url),
            None => cx.host().log("no link to open: the session names no chain"),
        }
    }

    pub(crate) fn message_links(
        &self,
        message: &crate::message::ChatMessage,
    ) -> Vec<(String, String)> {
        let chain = &self.session.chain_id;
        let mut found: Vec<(String, String)> = Vec::new();
        let blocks = self.rooms_shown.blocks(message.blocks.clone());
        for block in conversations_contract::every_block(&blocks) {
            let spans = match block {
                conversations_contract::Block::Paragraph(spans)
                | conversations_contract::Block::Quote(spans) => spans.clone(),
                conversations_contract::Block::Details { summary, .. } => summary.clone(),
                conversations_contract::Block::Notice(notice) => {
                    crate::message::notice_spans(notice, chain)
                }
                conversations_contract::Block::Citations(citations) => citations
                    .iter()
                    .enumerate()
                    .flat_map(|(at, citation)| crate::message::citation_spans(citation, at))
                    .collect(),
                _ => continue,
            };
            for span in spans {
                let link = span.marks.iter().find_map(|mark| match mark {
                    conversations_contract::Mark::Link(url) => Some(url.clone()),
                    _ => None,
                });
                let Some(link) = link else {
                    continue;
                };
                let listed = found.iter().any(|(_, seen)| *seen == link);
                if !listed {
                    found.push((span.text, link));
                }
            }
        }
        found
    }

    // ---------- submitting ----------

    /// One op to the chat program; a refusal lands in the banner.
    pub(crate) fn submit<O: Write>(&mut self, op: O, cx: &mut Context<Self>) {
        self.submit_or(op, |_, _| {}, cx);
    }

    pub(crate) fn submit_or<O: Write>(
        &mut self,
        op: O,
        undo: impl FnOnce(&mut Conversation, &mut Context<Conversation>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.submit_then(op, |_, _| {}, undo, cx);
    }

    pub(crate) fn submit_then<O: Write>(
        &mut self,
        op: O,
        landed: impl FnOnce(&mut Conversation, &mut Context<Conversation>) + 'static,
        undo: impl FnOnce(&mut Conversation, &mut Context<Conversation>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.notice.clear();
        let sent = op.sent(cx.host());
        cx.land(sent, |chat, result, cx| {
            cx.notify();
            match design::failure(&result) {
                None => landed(chat, cx),
                Some(said) => {
                    chat.notice = said;
                    undo(chat, cx);
                }
            }
        })
        .detach();
    }
}

fn count_what_stands(root: u64, rows: &[MsgRow], messages: &mut [ChatMessage]) {
    let stands = |message: &&ChatMessage| {
        message.thread == Some(root) && !message.deleted && !message.failed
    };
    let standing = messages.iter().filter(stands).count() as u64;
    let of_the_root = rows.iter().zip(messages).find(|(row, _)| row.seq == root);
    if let Some((row, message)) = of_the_root {
        message.reply_count = row.reply_count.max(standing);
    }
}

/// What a press sends, to the program that takes it.
pub(crate) trait Write {
    fn sent(self, host: Host) -> impl Future<Output = Result<Submitted, Error>> + 'static;
}

impl Write for conversations_contract::Op {
    fn sent(self, host: Host) -> impl Future<Output = Result<Submitted, Error>> + 'static {
        host.ask::<Submit<::conversations_contract::Contract>>(self)
    }
}
