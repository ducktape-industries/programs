//! The room drawn in an embed by whoever keeps the conversations: what chat hands it (`conversation::frame::Given`)
//! and its answers to the frame's asks, each read from the room fact chat owns.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use abi::open::Later;
use chat_sealed::{Awaits, Shown};
use conversation::frame::{
    self, ACCESSORIES, ACCESSORY_ACT, Accessories, AccessoriesAsk, Accessory, AccessoryAct,
    FilesHere, Given, LANDED, Landed, NamedRoom, NamedRooms, POST, Piece, PostAsk, Posted, ROOMS,
    ROOMS_OFFERED, RoomsAsk, SEALED_OPEN, SealedOpen, SealedOpened, Slot, THREAD_FOLLOWED,
    THREAD_OPEN, ThreadFollowed, ThreadOpen, ThreadOpened,
};
use conversations_sealed::frame::{HEARD_KEY, HeardKey, NEXT_POST, NextPostAsk};
use messaging_trait::Address;
use view::methods::{FrameAnswer, FrameAnswering, FrameAsk, FrameAsking};
use view::prelude::*;
use view::{Div, Stateful, relative};

use crate::delivered::{Outcome, Screen, Waiting};
use crate::posting::Sent;
use crate::{Chat, words};

pub(crate) const STOP: &str = "post.stop";

#[derive(Default)]
pub(crate) struct Frames {
    pub(crate) opens: BTreeMap<String, Vec<(u64, Vec<u64>)>>,
    pub(crate) posts: BTreeMap<String, Line>,
    pub(crate) room_stood: Option<String>,
    pub(crate) thread_stood: Option<(String, u64)>,
}

/// The posts of one place that are not over. They go one after another, in the order they were written in, so
/// they stand in it: the first is on its way, or all of them wait until the place is read or can be sealed.
#[derive(Default)]
pub(crate) struct Line {
    pub(crate) posts: VecDeque<Waits>,
    pub(crate) is_going: bool,
}

impl Line {
    /// Those not on their way, which their writer can still take back.
    fn resting(&self) -> impl Iterator<Item = &Waits> {
        self.posts.iter().skip(usize::from(self.is_going))
    }
}

/// A post handed to chat, and the asks its going out answers.
pub(crate) struct Waits {
    pub(crate) asks: Vec<u64>,
    pub(crate) post: PostAsk,
    /// What it waits for, once it could not be sealed: the line under it says so, and it goes sealed or not at all.
    pub(crate) awaits: Option<Awaits>,
    /// Its writer pressed send and nothing was tried by that press yet.
    pub(crate) is_pressed: bool,
}

/// One going out of the first post of a line.
pub(crate) struct Attempt {
    pub(crate) message_id: String,
    pub(crate) is_pressed: bool,
    pub(crate) may_wait: bool,
    /// How often the place's seal had been read as it began.
    pub(crate) read_at: u64,
}

impl Waits {
    fn line(&self) -> Option<Accessory> {
        let why = words::awaits(self.awaits.as_ref()?);
        Some(Accessory {
            message: self.post.message_id.clone(),
            slot: Slot::Under,
            pieces: vec![
                Piece::Text(why.clone()),
                Piece::Text(words::DONT_SEND.to_owned()),
            ],
            hint: words::press_not_to_send(&why),
            action: Some(STOP.to_owned()),
        })
    }
}

impl Frames {
    pub(crate) fn forget_stood(&mut self) {
        self.room_stood = None;
        self.thread_stood = None;
    }

    pub(crate) fn forget_posts(&mut self) {
        self.posts.clear();
    }

    pub(crate) fn asks_for(&mut self, post: &PostAsk) -> Option<&mut Vec<u64>> {
        let line = self.posts.get_mut(&place_of(&post.at))?;
        let mut posts = line.posts.iter_mut();
        let waits = posts.find(|waits| waits.post.message_id == post.message_id)?;
        Some(&mut waits.asks)
    }

    /// Whether a post waits until the place `id` names is read or can be sealed.
    pub(crate) fn holds(&self, id: &str) -> bool {
        let line = self.posts.get(id);
        line.is_some_and(|line| {
            !line.is_going || line.posts.iter().any(|waits| waits.awaits.is_some())
        })
    }

    fn is_pressed(&self, id: &str) -> bool {
        let line = self.posts.get(id);
        line.is_some_and(|line| line.posts.iter().any(|waits| waits.is_pressed))
    }

    /// What the posts of the place `id` names wait for, since the first could not be sealed.
    pub(crate) fn awaits(&self, id: &str) -> Option<&Awaits> {
        self.posts.get(id)?.posts.front()?.awaits.as_ref()
    }

    pub(crate) fn holding(&self) -> Vec<String> {
        let places = self.posts.keys().filter(|id| self.holds(id));
        places.cloned().collect()
    }
}

pub(crate) fn answer(host: Host, ask: u64, body: Vec<u8>, cx: &mut Context<Chat>) {
    let answered = host.ask::<FrameAnswer>(FrameAnswering { ask, body });
    cx.spawn(async move |_, _| {
        let _ = answered.await;
    })
    .detach();
}

fn files_here(channel: &str) -> FilesHere {
    match chat_contract::foreign_dm_peers(channel) {
        Some(_) => FilesHere::Refused(words::NO_FILES_ACROSS.to_owned()),
        None => FilesHere::Sent,
    }
}

pub(crate) fn place_of(at: &Address) -> String {
    let mut place = at.clone();
    if at.thread().is_some() {
        place.anchor.pop();
    }
    chat_contract::place(&place)
}

pub(crate) fn opened(shown: Vec<Shown>) -> SealedOpened {
    let mut files = Vec::new();
    let rows = shown.into_iter().map(|(seq, said)| {
        let blocks = said.map(|said| {
            files.extend(said.files);
            said.blocks
        });
        (seq, blocks)
    });
    SealedOpened {
        rows: rows.collect(),
        files: Later(files),
    }
}

pub(crate) fn unopened(seqs: &[u64]) -> SealedOpened {
    opened(seqs.iter().map(|seq| (*seq, None)).collect())
}

/// `pane`, kept for the place it shows next. It lies whole under the lower edge of a box that shows
/// nothing past its edges: so the host finds it off the screen, once nothing that slides holds it any
/// more, and tells the view in it. In a box of no display that view would keep the last answer it had.
pub(crate) fn out_of_sight(pane: impl IntoElement) -> AnyElement {
    let under_the_edge = div()
        .absolute()
        .top(relative(1.))
        .left_0()
        .size_full()
        .flex()
        .child(pane);
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .invisible()
        .child(under_the_edge)
        .into_any_element()
}

fn kept(pane: &'static str, frame: view::Embed) -> Stateful<Div> {
    div()
        .id(pane)
        .h_full()
        .flex()
        .flex_col()
        .child(frame.flex_1().min_h(px(0.)).w_full())
}

impl Chat {
    pub(crate) fn frames_stand(&mut self, cx: &App) {
        let Some(room) = &self.room else { return };
        if let Some(root) = self.thread_beside(cx) {
            self.frames.thread_stood = Some((room.id.clone(), root));
        }
        self.frames.room_stood = Some(room.id.clone());
    }

    pub(crate) fn room_out_of_sight(
        &self,
        pane: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.frames.room_stood.as_ref()?;
        let frame = self.frame_hidden("chat-room-frame", id, None, cx)?;
        Some(out_of_sight(kept(pane, frame).size_full()))
    }

    pub(crate) fn thread_kept(
        &self,
        pane: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (id, root) = self.frames.thread_stood.as_ref()?;
        let frame = self.frame_hidden("chat-thread-frame", id, Some(*root), cx)?;
        Some(kept(pane, frame))
    }

    pub(crate) fn frame_link(
        &self,
        id: &str,
        root: Option<u64>,
        seq: Option<u64>,
    ) -> Option<String> {
        let at = crate::place::in_thread(id, root);
        view::talk::link_to(&self.session.chain_id, self.talks.program()?, &at, seq)
    }

    pub(crate) fn given(&self, id: &str, root: Option<u64>, cx: &App) -> Given {
        let room = self.room.as_ref().filter(|room| room.id == id);
        let entry = match root {
            None => Some(self.reads.boundary).filter(|boundary| *boundary > 0),
            Some(_) => None,
        };
        let posts = chat_contract::is_direct(id) || self.sealed(id);
        let waits = u64::from(self.frames.holds(id));
        Given {
            entry,
            rows: None,
            fold: self.folds.on,
            tag: room.and_then(|room| room.filter.clone()),
            notes: 0,
            inline: self.inline,
            intro: root.is_none().then(|| self.intro()).flatten(),
            posts,
            whole: chat_contract::is_direct(id),
            rooms: self.rooms_named,
            seal: self.seal_revision(id),
            close_only: false,
            accessories: room.map_or(0, |room| room.accessories).max(waits),
            compose: false,
            latest: false,
            hidden: false,
            full_width: self.words_take_the_whole_width(id, root, cx),
            story: false,
            visit: self.visit.shown(),
            floats: None,
            floats_on: None,
            at_the_end: None,
            said_alone: false,
            write: room.and_then(|room| room.to_write.clone()),
            root_row: (room.filter(|room| root.is_some() && room.thread == root))
                .map_or_else(Vec::new, |room| room.thread_root.clone()),
            in_a_card: self.inline,
            writes_to: chat_contract::is_direct(id).then(|| self.room_name(id)),
            files: files_here(id),
            followed_beside: (room.filter(|room| root.is_none() && room.thread_followed))
                .and_then(|_| self.thread_beside(cx)),
            topics: None,
            start: self.starts,
        }
    }

    // What this room's member opens moves each time its seal is read again.
    pub(crate) fn seal_revision(&self, id: &str) -> u64 {
        self.seals.moved.get(id).copied().unwrap_or(0)
    }

    pub(crate) fn settle_rooms_named(&mut self, cx: &mut Context<Self>) {
        let rooms = self.named_rooms().rooms;
        if self.rooms_told != rooms {
            self.rooms_told = rooms;
            self.rooms_named += 1;
            cx.notify();
        }
    }

    pub(crate) fn named_rooms(&self) -> NamedRooms {
        let chain = &self.session.chain_id;
        let channels = self.channels.ready().into_iter().flatten();
        let spoken = self.channels_spoken.times();
        let mut rooms: Vec<(Option<String>, Option<u64>, NamedRoom)> = channels
            .filter(|info| !chat_contract::is_direct(&info.channel.id))
            .filter_map(|info| {
                let id = &info.channel.id;
                let link = crate::links::channel_link(chain, id, None)?;
                let folder = self.folder_of(id).map(|folder| folder.name.to_owned());
                let made_by_people = chat_contract::namespace::program(id).is_none();
                let room = NamedRoom {
                    name: info.channel.name.clone(),
                    link,
                    group: Some(folder.clone().unwrap_or_else(|| words::CHANNELS.to_owned())),
                    offered: made_by_people && !info.channel.archived,
                };
                let active = spoken.and_then(|spoken| spoken.get(id).copied());
                Some((folder, active, room))
            })
            .collect();
        rooms.sort_by_cached_key(|(folder, active, room)| {
            (folder.clone(), Reverse(*active), room.name.to_lowercase())
        });
        let rooms = rooms.into_iter().map(|(_, _, room)| room).collect();
        NamedRooms { rooms }
    }

    pub(crate) fn frame(
        &self,
        key: &'static str,
        id: &str,
        root: Option<u64>,
        cx: &mut Context<Self>,
    ) -> Option<view::Embed> {
        if self.choices_are_out() {
            return None;
        }
        let given = self.given(id, root, cx);
        self.framed(key, (id, root), given, cx)
    }

    fn frame_hidden(
        &self,
        key: &'static str,
        id: &str,
        root: Option<u64>,
        cx: &mut Context<Self>,
    ) -> Option<view::Embed> {
        let given = Given {
            hidden: true,
            ..self.given(id, root, cx)
        };
        self.framed(key, (id, root), given, cx)
    }

    fn framed(
        &self,
        key: &'static str,
        (id, root): (&str, Option<u64>),
        given: Given,
        cx: &mut Context<Self>,
    ) -> Option<view::Embed> {
        let landing = self.room.as_ref().and_then(|room| match root {
            None => room.landing_untaken,
            Some(root) => (room.thread_landing_untaken).filter(|_| room.thread == Some(root)),
        });
        let link = self.frame_link(id, root, landing)?;
        let given = frame::encode(&given);
        let asked = cx.listener(
            move |chat: &mut Chat, asked: &view::FrameAsked, window, cx| {
                chat.frame_asked(root, asked, window, cx)
            },
        );
        let embed = view::embed(key, link).body().given(given).on_ask(asked);
        Some(match (self.inline, landing) {
            (true, Some(_)) => embed.flows(),
            (true, None) => embed.fits(),
            (false, _) => embed.shares_layer(),
        })
    }

    pub(crate) fn frame_asked(
        &mut self,
        thread: Option<u64>,
        asked: &view::FrameAsked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let body = &asked.body;
        if asked.kind == LANDED {
            if let Some(landed) = frame::decode::<Landed>(body) {
                self.landing_taken(landed, cx);
            }
            return;
        }
        if asked.kind == ACCESSORY_ACT {
            if let Some(act) = frame::decode::<AccessoryAct>(body) {
                self.accessory_acted(thread, act, cx);
            }
            return;
        }
        if asked.kind == THREAD_FOLLOWED {
            if let Some(told) = frame::decode::<ThreadFollowed>(body) {
                self.thread_followed(told, cx);
            }
            return;
        }
        let Some(ask) = asked.ask else {
            return;
        };
        let host = cx.host();
        let kind = asked.kind.as_str();
        let read = match kind {
            THREAD_OPEN => {
                let open = frame::decode::<ThreadOpen>(body);
                open.map(|open| self.thread_asked(open, window, cx))
            }
            ACCESSORIES => frame::decode::<AccessoriesAsk>(body)
                .map(|offer| self.accessories_asked(thread, ask, offer, cx)),
            ROOMS_OFFERED => frame::decode::<RoomsAsk>(body).map(|_| {
                self.rooms_sought(ask, cx);
                None
            }),
            SEALED_OPEN => frame::decode::<SealedOpen>(body).map(|open| {
                self.open_asked(ask, place_of(&open.at), open.seqs, cx);
                None
            }),
            HEARD_KEY => frame::decode::<HeardKey>(body).map(|heard| {
                self.key_asked(ask, heard, cx);
                None
            }),
            NEXT_POST => frame::decode::<NextPostAsk>(body).map(|asked| {
                let id = place_of(&Address::of(asked.place));
                Some(frame::encode(&self.next_post(&id)))
            }),
            ROOMS => {
                frame::decode::<RoomsAsk>(body).map(|_| Some(frame::encode(&self.named_rooms())))
            }
            POST => frame::decode::<PostAsk>(body).map(|post| {
                self.post_asked(ask, post, cx);
                None
            }),
            _ => {
                self.embedder_asked(ask, asked, cx);
                Some(None)
            }
        };
        match read {
            Some(Some(answered)) => answer(host, ask, answered, cx),
            Some(None) => {}
            None => answer(host, ask, Vec::new(), cx),
        }
    }

    /// An ask that is none of chat's goes to whoever embeds chat, whose answer is the frame's, whenever it
    /// comes: that view may have something for a conversation it opened here. In a pane nobody hears it.
    fn embedder_asked(&self, ask: u64, asked: &view::FrameAsked, cx: &mut Context<Self>) {
        let asked = cx.host().ask::<FrameAsk>(FrameAsking {
            kind: asked.kind.clone(),
            body: asked.body.clone(),
        });
        cx.land(asked, move |_, answered, cx| {
            answer(cx.host(), ask, answered.unwrap_or_default(), cx);
        })
        .detach();
    }

    fn thread_followed(&mut self, told: ThreadFollowed, cx: &mut Context<Self>) {
        let id = place_of(&told.at);
        let room = self.room.as_mut().filter(|room| room.id == id);
        let Some(room) = room.filter(|room| room.thread == Some(told.root)) else {
            return;
        };
        room.thread_followed = told.followed;
        cx.notify();
    }

    fn thread_asked(
        &mut self,
        open: ThreadOpen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<u8>> {
        let opened = match self.threads_below(cx) || open.at.thread().is_some() {
            true => {
                if open.seq.is_some() {
                    self.pick_filter(None, cx);
                }
                ThreadOpened::Below
            }
            false => {
                let place = place_of(&open.at);
                let (root, seq, row) = (open.root, open.seq, open.root_row);
                match open.landing {
                    true => self.landing_led_to_a_thread(place, root, seq, row, cx),
                    false => {
                        self.reader_opened_a_page_of_the_room();
                        self.open_thread_beside(place, root, seq, row, cx);
                        self.thread_takes_the_keys(open.root, open.reply, window, cx);
                    }
                }
                ThreadOpened::Opened
            }
        };
        Some(frame::encode(&opened))
    }

    fn accessories_asked(
        &mut self,
        thread: Option<u64>,
        ask: u64,
        offer: AccessoriesAsk,
        cx: &mut Context<Self>,
    ) -> Option<Vec<u8>> {
        let id = place_of(&offer.at);
        if let Some(room) = self.room.as_mut().filter(|room| room.id == id) {
            room.sent_on.asked(thread, offer.batch);
        }
        let slots = offer.slots;
        let place = id.clone();
        let shown: BTreeSet<String> = offer.messages.iter().cloned().collect();
        let asked_by = (id, (thread, ACCESSORIES));
        self.deliveries_asked(
            ask,
            asked_by,
            offer.messages,
            cx,
            move |chat, deliveries| {
                let room = chat.room.as_ref().filter(|room| room.id == place);
                let held = chat.frames.posts.get(&place).into_iter();
                let waiting = (held.flat_map(Line::resting))
                    .filter(|waits| shown.contains(&waits.post.message_id))
                    .filter_map(Waits::line)
                    .filter(|line| slots.contains(&line.slot));
                let items = deliveries
                    .iter()
                    .flat_map(|(message, outcome)| {
                        let open = room.is_some_and(|room| room.sent_on.detail_open(message));
                        crate::delivered::accessories(message, outcome, open, &slots)
                    })
                    .chain(waiting)
                    .collect();
                frame::encode(&Accessories { items })
            },
        )
    }

    fn accessory_acted(&mut self, thread: Option<u64>, act: AccessoryAct, cx: &mut Context<Self>) {
        let id = place_of(&act.at);
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        let drawn = match thread {
            None => true,
            Some(root) => room.thread == Some(root),
        };
        let on_that_screen = drawn && room.sent_on.shows(thread, act.batch);
        if !on_that_screen {
            return;
        }
        match act.action.as_str() {
            crate::delivered::DETAIL => room.sent_on.toggle_detail(act.message),
            STOP => self.stop_waiting(&id, &act.message, cx),
            _ => return,
        }
        self.deliveries_moved(cx);
    }

    fn stop_waiting(&mut self, id: &str, message: &str, cx: &mut Context<Self>) {
        let is_it = |waits: &Waits| waits.post.message_id == message;
        self.refuse_resting(id, is_it, words::STOPPED.to_owned(), cx);
    }

    /// The place could not be read, so what was pressed and hung on that is not sent.
    pub(crate) fn refuse_unread(&mut self, id: &str, refusal: Error, cx: &mut Context<Self>) {
        let is_going = self.frames.posts.get(id).is_some_and(|line| line.is_going);
        if !is_going {
            let said = crate::sealing::said(refusal).unwrap_or_default();
            self.refuse_resting(id, |waits| waits.is_pressed, said, cx);
        }
    }

    pub(crate) fn refuse_waiting(&mut self, id: &str, why: String, cx: &mut Context<Self>) {
        self.refuse_resting(id, |_| true, why, cx);
        self.deliveries_moved(cx);
    }

    fn refuse_resting(
        &mut self,
        id: &str,
        which: impl Fn(&Waits) -> bool,
        said: String,
        cx: &mut Context<Self>,
    ) {
        let Some(line) = self.frames.posts.get_mut(id) else {
            return;
        };
        let resting = line.posts.split_off(usize::from(line.is_going));
        let (refused, left): (Vec<Waits>, Vec<Waits>) = resting.into_iter().partition(which);
        line.posts.extend(left);
        if line.posts.is_empty() {
            self.frames.posts.remove(id);
        }
        let posted = frame::encode(&Posted::Refused(said));
        for waits in refused {
            self.forget_waiting(&waits.post.message_id, cx);
            for ask in waits.asks {
                answer(cx.host(), ask, posted.clone(), cx);
            }
        }
    }

    fn deliveries_asked(
        &mut self,
        ask: u64,
        (id, screen): (String, Screen),
        messages: Vec<String>,
        cx: &mut Context<Self>,
        answered: impl FnOnce(&Chat, Vec<(String, Outcome)>) -> Vec<u8> + 'static,
    ) -> Option<Vec<u8>> {
        let room = self.room.as_mut().filter(|room| room.id == id);
        let Some(room) = room.filter(|room| room.linked) else {
            return Some(answered(self, Vec::new()));
        };
        if room.sent_on.shown(screen, &messages) {
            let told = room.sent_on.told(&messages);
            return Some(answered(self, told));
        }
        let answered = Box::new(answered);
        let waiting = Waiting {
            ask,
            messages,
            answered,
        };
        self.await_deliveries(waiting, cx);
        None
    }

    pub(crate) fn open_asked(
        &mut self,
        ask: u64,
        id: String,
        seqs: Vec<u64>,
        cx: &mut Context<Self>,
    ) {
        let Some(seal) = self.seals.rooms.get(&id).cloned() else {
            return match self.opens_by_its_key(&id) {
                true => self.open_talk(ask, id, seqs, cx),
                false => self.open_kept(ask, id, seqs, cx),
            };
        };
        let host = cx.host();
        let (asked, whose) = (seqs.clone(), self.whose.clone());
        let read = async move { chat_sealed::shown(&host, &seal, &seqs).await };
        cx.land(read, move |chat, read, cx| {
            if chat.whose != whose {
                return chat.open_asked(ask, id, asked, cx);
            }
            match read {
                Ok((rows, behind)) => {
                    if behind {
                        chat.read_seal(id, cx);
                    }
                    answer(cx.host(), ask, frame::encode(&opened(rows)), cx);
                }
                Err(refusal) => {
                    cx.log_refused("sealed messages", &refusal);
                    answer(cx.host(), ask, frame::encode(&unopened(&asked)), cx);
                }
            }
        })
        .detach();
    }

    // A page this device opened before needs its keys alone, so it does not wait for the seal's read.
    pub(crate) fn open_kept(
        &mut self,
        ask: u64,
        id: String,
        seqs: Vec<u64>,
        cx: &mut Context<Self>,
    ) {
        let Some(me) = self.my_account() else {
            return self.open_once_sealed(ask, id, seqs, cx);
        };
        let (host, slot) = (cx.host(), self.seals.slot.clone());
        let (channel, asked, whose) = (id.clone(), seqs.clone(), self.whose.clone());
        let read = async move { chat_sealed::kept(&host, &slot, &channel, me, &asked).await };
        cx.land(read, move |chat, kept, cx| {
            if chat.whose != whose {
                return chat.open_asked(ask, id, seqs, cx);
            }
            let kept = kept.unwrap_or_else(|refusal| {
                cx.log_refused("kept messages", &refusal);
                BTreeMap::new()
            });
            let holds_all = seqs.iter().all(|seq| kept.contains_key(seq));
            if !holds_all {
                return chat.open_once_sealed(ask, id, seqs, cx);
            }
            let shown = kept.into_iter().map(|(seq, said)| (seq, Some(said)));
            let opened = opened(shown.collect());
            answer(cx.host(), ask, frame::encode(&opened), cx);
        })
        .detach();
    }

    fn open_once_sealed(&mut self, ask: u64, id: String, seqs: Vec<u64>, cx: &mut Context<Self>) {
        if self.seals.rooms.contains_key(&id) {
            return self.open_asked(ask, id, seqs, cx);
        }
        self.frames
            .opens
            .entry(id.clone())
            .or_default()
            .push((ask, seqs));
        self.read_seal(id, cx);
    }

    pub(crate) fn seal_landed(&mut self, id: &str, sealed: bool, cx: &mut Context<Self>) {
        if !sealed {
            return self.seal_unread(id, cx);
        }
        *self.seals.moved.entry(id.to_owned()).or_default() += 1;
        let opens = self.frames.opens.remove(id).unwrap_or_default();
        for (ask, seqs) in opens {
            self.open_asked(ask, id.to_owned(), seqs, cx);
        }
        self.send_waiting(id, cx);
    }

    pub(crate) fn send_waiting(&mut self, id: &str, cx: &mut Context<Self>) {
        let is_going = self.frames.posts.get(id).is_some_and(|line| line.is_going);
        if !is_going {
            self.send_first(id.to_owned(), cx);
        }
    }

    pub(crate) fn seal_reads(&self, id: &str) -> u64 {
        self.seals.read.get(id).copied().unwrap_or(0)
    }

    pub(crate) fn seal_unread(&mut self, id: &str, cx: &mut Context<Self>) {
        let opens = self.frames.opens.remove(id).unwrap_or_default();
        for (ask, seqs) in opens {
            answer(cx.host(), ask, frame::encode(&unopened(&seqs)), cx);
        }
    }

    pub(crate) fn waits_replaced(&mut self, somebody_else: bool, cx: &mut Context<Self>) {
        let opens: Vec<String> = self.frames.opens.keys().cloned().collect();
        for id in opens {
            self.seal_unread(&id, cx);
        }
        if somebody_else {
            return self.frames.forget_posts();
        }
        for room in self.frames.holding() {
            match self.frames.is_pressed(&room) {
                true => self.send_waiting(&room, cx),
                false => self.await_what_holds(room, cx),
            }
        }
    }

    fn post_asked(&mut self, ask: u64, post: PostAsk, cx: &mut Context<Self>) {
        match self.frames.asks_for(&post) {
            Some(asks) => asks.push(ask),
            None => self.send_post(vec![ask], post, true, cx),
        }
    }

    pub(crate) fn send_post(
        &mut self,
        asks: Vec<u64>,
        post: PostAsk,
        is_pressed: bool,
        cx: &mut Context<Self>,
    ) {
        let id = place_of(&post.at);
        let line = self.frames.posts.entry(id.clone()).or_default();
        line.posts.push_back(Waits {
            asks,
            post,
            awaits: None,
            is_pressed,
        });
        self.send_waiting(&id, cx);
    }

    fn send_first(&mut self, id: String, cx: &mut Context<Self>) {
        // a press sends what was written before it too, but what already waited goes sealed or not at all
        let is_pressed = self.frames.is_pressed(&id);
        let route = self.route(&id, is_pressed);
        let Some(line) = self.frames.posts.get_mut(&id) else {
            return;
        };
        let Some(first) = line.posts.front() else {
            self.frames.posts.remove(&id);
            return;
        };
        line.is_going = route.is_some();
        let only_sealed = !first.is_pressed;
        let was_held = first.awaits.is_some();
        let post = first.post.clone();
        if was_held {
            self.deliveries_moved(cx);
        }
        let Some(route) = route else {
            return self.read_seal(id, cx);
        };
        let attempt = Attempt {
            message_id: post.message_id.clone(),
            is_pressed,
            may_wait: route.may_wait(),
            read_at: self.seal_reads(&id),
        };
        let sending = conversations_sealed::Post {
            at: post.at,
            message_id: post.message_id,
            blocks: post.blocks,
            in_timeline: post.in_timeline,
            files: post.files.0,
        };
        let host = cx.host();
        let whose = self.whose.clone();
        let sent = async move {
            Ok::<_, Error>(crate::posting::deliver(&host, &route, sending, only_sealed).await)
        };
        cx.land(sent, move |chat, delivered, cx| {
            let line = chat.frames.posts.get(&id).filter(|line| line.is_going);
            let first = line.and_then(|line| line.posts.front());
            let is_it = first.is_some_and(|first| first.post.message_id == attempt.message_id);
            if !is_it {
                return;
            }
            if chat.whose != whose {
                return chat.send_first(id, cx);
            }
            let sent = delivered.map(|delivered| {
                if let Some((me, kept)) = delivered.kept {
                    chat.device_kept(me, kept, cx);
                }
                delivered.sent
            });
            let posted = match sent {
                Ok(Sent::Landed) => Posted::Taken,
                Ok(Sent::Held(awaits)) => return chat.hold_posts(id, awaits, attempt, cx),
                Ok(Sent::Refused(said)) => Posted::Refused(said),
                Ok(Sent::InTheClear) => Posted::Yours,
                Err(refusal) => Posted::Refused(design::sentence(&refusal)),
            };
            chat.first_is_over(id, posted, attempt, cx);
        })
        .detach();
    }

    fn first_is_over(
        &mut self,
        id: String,
        posted: Posted,
        attempt: Attempt,
        cx: &mut Context<Self>,
    ) {
        let line = self.frames.posts.get_mut(&id);
        let Some(over) = line.and_then(|line| line.posts.pop_front()) else {
            return;
        };
        if attempt.may_wait {
            self.forget_waiting(&attempt.message_id, cx);
        }
        for ask in over.asks {
            answer(cx.host(), ask, frame::encode(&posted), cx);
        }
        self.send_first(id, cx);
    }

    /// The first of a place's posts could not be sealed yet, so all of them wait for that.
    pub(crate) fn hold_posts(
        &mut self,
        id: String,
        awaits: Awaits,
        attempt: Attempt,
        cx: &mut Context<Self>,
    ) {
        let Some(line) = self.frames.posts.get_mut(&id) else {
            return;
        };
        let pressed_since = !attempt.is_pressed && line.posts.iter().any(|waits| waits.is_pressed);
        if pressed_since {
            return self.send_first(id, cx);
        }
        line.is_going = false;
        let mut to_keep = Vec::new();
        for waits in &mut line.posts {
            waits.awaits = Some(awaits.clone());
            if std::mem::take(&mut waits.is_pressed) {
                to_keep.push(waits.post.clone());
            }
        }
        for post in to_keep {
            self.keep_waiting(post, cx);
        }
        let waits_for_a_seal = !matches!(awaits, Awaits::Key { .. });
        let read_since = self.seal_reads(&id) != attempt.read_at;
        if waits_for_a_seal & read_since & self.my_account().is_some() {
            return self.send_first(id, cx);
        }
        self.await_what_holds(id, cx);
        self.deliveries_moved(cx);
    }
}
