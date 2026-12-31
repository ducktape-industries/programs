//! The room drawn in an embed by whoever keeps the conversations: what chat hands it (`conversation::frame::Given`)
//! and its answers to the frame's asks, each read from the room fact chat owns.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Later;
use chat_sealed::{Awaits, Shown};
use conversation::frame::{
    self, ACCESSORIES, ACCESSORY_ACT, Accessories, AccessoriesAsk, Accessory, AccessoryAct,
    FilesHere, Given, HEARD_KEY, HeardKey, LANDED, Landed, NamedRoom, NamedRooms, POST, Piece,
    PostAsk, Posted, ROOMS, ROOMS_OFFERED, RoomsAsk, SEALED_OPEN, SealedOpen, SealedOpened, Slot,
    THREAD_FOLLOWED, THREAD_OPEN, ThreadFollowed, ThreadOpen, ThreadOpened,
};
use messaging_trait::Address;
use view::methods::{FrameAnswer, FrameAnswering};
use view::prelude::*;
use view::{Div, Stateful, relative};

use crate::delivered::{Outcome, Screen, Waiting};
use crate::posting::Sent;
use crate::{Chat, words};

pub(crate) const STOP: &str = "post.stop";

#[derive(Default)]
pub(crate) struct Frames {
    pub(crate) opens: BTreeMap<String, Vec<(u64, Vec<u64>)>>,
    pub(crate) posts: BTreeMap<String, Vec<Waits>>,
    pub(crate) going: BTreeMap<String, Vec<u64>>,
    pub(crate) room_stood: Option<String>,
    pub(crate) thread_stood: Option<(String, u64)>,
}

/// A post kept here until its conversation can be sealed, the asks its going out answers, and the
/// line under it that says why.
pub(crate) struct Waits {
    pub(crate) asks: Vec<u64>,
    pub(crate) post: PostAsk,
    pub(crate) awaits: Awaits,
}

impl Waits {
    fn line(&self) -> Accessory {
        let why = words::awaits(&self.awaits);
        Accessory {
            message: self.post.message_id.clone(),
            slot: Slot::Under,
            pieces: vec![
                Piece::Text(why.clone()),
                Piece::Text(words::DONT_SEND.to_owned()),
            ],
            hint: words::press_not_to_send(&why),
            action: Some(STOP.to_owned()),
        }
    }
}

impl Frames {
    pub(crate) fn forget_stood(&mut self) {
        self.room_stood = None;
        self.thread_stood = None;
    }

    pub(crate) fn forget_posts(&mut self) {
        self.posts.clear();
        self.going.clear();
    }

    pub(crate) fn asks_for(&mut self, post: &PostAsk) -> Option<&mut Vec<u64>> {
        let mut waiting = (self.posts.get_mut(&place_of(&post.at)).into_iter()).flatten();
        let waiting = waiting.find(|waits| waits.post.message_id == post.message_id);
        let going = self.going.get_mut(&post.message_id);
        going.or(waiting.map(|waits| &mut waits.asks))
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
        let waits = u64::from(self.frames.posts.contains_key(id));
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
            seals: self.next_post(id),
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
            ROOMS => {
                frame::decode::<RoomsAsk>(body).map(|_| Some(frame::encode(&self.named_rooms())))
            }
            POST => frame::decode::<PostAsk>(body).map(|post| {
                self.post_asked(ask, post, cx);
                None
            }),
            _ => None,
        };
        match read {
            Some(Some(answered)) => answer(host, ask, answered, cx),
            Some(None) => {}
            None => answer(host, ask, Vec::new(), cx),
        }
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
                let waiting = (chat.frames.posts.get(&place).into_iter().flatten())
                    .filter(|waits| shown.contains(&waits.post.message_id))
                    .map(Waits::line)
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
        let posts = self.frames.posts.remove(id).unwrap_or_default();
        let (stopped, waiting): (Vec<Waits>, Vec<Waits>) =
            (posts.into_iter()).partition(|waits| waits.post.message_id == message);
        if !waiting.is_empty() {
            self.frames.posts.insert(id.to_owned(), waiting);
        }
        self.refuse(stopped, &words::STOPPED, cx);
    }

    fn refuse(&mut self, held: Vec<Waits>, why: &str, cx: &mut Context<Self>) {
        let refused = frame::encode(&Posted::Refused(why.to_owned()));
        for Waits { asks, post, .. } in held {
            self.forget_waiting(&post.message_id, cx);
            for ask in asks {
                answer(cx.host(), ask, refused.clone(), cx);
            }
        }
    }

    pub(crate) fn refuse_waiting(&mut self, id: &str, why: &str, cx: &mut Context<Self>) {
        let held = self.frames.posts.remove(id).unwrap_or_default();
        self.refuse(held, why, cx);
        self.deliveries_moved(cx);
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
        let Some(posts) = self.frames.posts.remove(id) else {
            return;
        };
        for Waits { asks, post, .. } in posts {
            self.send_post(asks, post, false, cx);
        }
        self.deliveries_moved(cx);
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
        let rooms: Vec<String> = self.frames.posts.keys().cloned().collect();
        for room in rooms {
            self.await_what_holds(room, cx);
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
        pressed: bool,
        cx: &mut Context<Self>,
    ) {
        let channel = place_of(&post.at);
        let route = self.route(&channel, pressed);
        let read_at = self.seal_reads(&channel);
        let may_wait = route.may_wait();
        self.frames.going.insert(post.message_id.clone(), asks);
        let sending = conversations_sealed::Post {
            at: post.at.clone(),
            message_id: post.message_id.clone(),
            blocks: post.blocks.clone(),
            in_timeline: post.in_timeline,
            files: post.files.0.clone(),
        };
        let host = cx.host();
        let whose = self.whose.clone();
        let sent =
            async move { Ok::<_, Error>(crate::posting::deliver(&host, &route, sending).await) };
        cx.land(sent, move |chat, delivered, cx| {
            if chat.whose != whose {
                return;
            }
            let asks = chat.frames.going.remove(&post.message_id);
            let asks = asks.unwrap_or_default();
            let sent = delivered.map(|delivered| {
                if let Some((me, kept)) = delivered.kept {
                    chat.device_kept(me, kept, cx);
                }
                delivered.sent
            });
            let posted = match sent {
                Ok(Sent::Landed) => Posted::Taken,
                Ok(Sent::Held(awaits)) => {
                    return chat.hold_post(Waits { asks, post, awaits }, (pressed, read_at), cx);
                }
                Ok(Sent::Refused(said)) => Posted::Refused(said),
                Ok(Sent::InTheClear) => Posted::Yours,
                Err(refusal) => Posted::Refused(design::sentence(&refusal)),
            };
            if may_wait {
                chat.forget_waiting(&post.message_id, cx);
            }
            for ask in asks {
                answer(cx.host(), ask, frame::encode(&posted), cx);
            }
        })
        .detach();
    }

    pub(crate) fn hold_post(
        &mut self,
        waits: Waits,
        (pressed, read_at): (bool, u64),
        cx: &mut Context<Self>,
    ) {
        if pressed {
            self.keep_waiting(waits.post.clone(), cx);
        }
        let channel = place_of(&waits.post.at);
        let waits_for_a_seal = !matches!(waits.awaits, Awaits::Key { .. });
        let read_since = self.seal_reads(&channel) != read_at;
        if waits_for_a_seal & read_since & self.my_account().is_some() {
            return self.send_post(waits.asks, waits.post, false, cx);
        }
        let posts = self.frames.posts.entry(channel.clone()).or_default();
        posts.push(waits);
        self.await_what_holds(channel, cx);
        self.deliveries_moved(cx);
    }
}
