//! The room drawn by conversations-view in an embed: what chat hands it (`conversations_contract::frame::Given`)
//! and its answers to the frame's asks, each read from the room fact chat owns.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use conversations_contract::Address;
use conversations_contract::frame::{
    self, ACCESSORIES, ACCESSORY_ACT, Accessories, AccessoriesAsk, AccessoryAct, Given, LANDED,
    Landed, NOTES, NamedRoom, NamedRooms, Notes, NotesAsk, POST, PostAsk, Posted, ROOMS, RoomsAsk,
    SEALED_OPEN, SealedOpen, SealedOpened, THREAD_OPEN, ThreadOpen, ThreadOpened,
};
use view::methods::{FrameAnswer, FrameAnswering};
use view::prelude::*;
use view::{Div, Stateful};

use crate::delivered::{Outcome, Screen, Waiting};
use crate::posting::Sent;
use crate::{Chat, words};

pub(crate) struct HeldPost {
    ask: u64,
    post: PostAsk,
}

#[derive(Default)]
pub(crate) struct Frames {
    pub(crate) opens: BTreeMap<String, Vec<(u64, Vec<u64>)>>,
    pub(crate) posts: BTreeMap<String, Vec<HeldPost>>,
    pub(crate) room_stood: Option<String>,
    pub(crate) thread_stood: Option<(String, u64)>,
}

impl Frames {
    pub(crate) fn forget_stood(&mut self) {
        self.room_stood = None;
        self.thread_stood = None;
    }
}

pub(crate) fn answer(host: Host, ask: u64, body: Vec<u8>, cx: &mut Context<Chat>) {
    let answered = host.ask::<FrameAnswer>(FrameAnswering { ask, body });
    cx.spawn(async move |_, _| {
        let _ = answered.await;
    })
    .detach();
}

pub(crate) fn place_of(at: &Address) -> String {
    let mut place = at.clone();
    if at.thread().is_some() {
        place.anchor.pop();
    }
    chat_contract::place(&place)
}

fn unopened(seqs: &[u64]) -> SealedOpened {
    SealedOpened {
        rows: seqs.iter().map(|seq| (*seq, None)).collect(),
    }
}

impl Chat {
    pub(crate) fn frames_stand(&mut self) {
        let Some(room) = &self.room else { return };
        if let Some(root) = self.thread_beside() {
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
        Some(
            div()
                .hidden()
                .child(div().id(pane).child(frame))
                .into_any_element(),
        )
    }

    pub(crate) fn thread_out_of_sight(
        &self,
        pane: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (id, root) = self.frames.thread_stood.as_ref()?;
        let frame = self.frame_hidden("chat-thread-frame", id, Some(*root), cx)?;
        Some(div().id(pane).child(frame))
    }

    pub(crate) fn frame_link(
        &self,
        id: &str,
        root: Option<u64>,
        seq: Option<u64>,
    ) -> Option<String> {
        let at = crate::place::in_thread(id, root);
        let path = conversations_contract::link::path(&at, seq);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(
            &self.session.chain_id,
            conversations_contract::PROGRAM,
            &path,
        )
    }

    pub(crate) fn given(&self, id: &str, root: Option<u64>, cx: &App) -> Given {
        let room = self.room.as_ref().filter(|room| room.id == id);
        let entry = match root {
            None => Some(self.reads.boundary).filter(|boundary| *boundary > 0),
            Some(_) => None,
        };
        let posts = chat_contract::is_direct(id) || self.sealed(id);
        Given {
            entry,
            rows: None,
            fold: self.folds.on,
            tag: room.and_then(|room| room.filter.clone()),
            notes: room.map_or(0, |room| room.notes),
            inline: self.inline,
            intro: root.is_none().then(|| self.intro()).flatten(),
            posts,
            whole: chat_contract::is_direct(id),
            rooms: self.rooms_named,
            seal: self.seal_revision(id),
            close_only: false,
            accessories: room.map_or(0, |room| room.notes),
            compose: false,
            latest: false,
            hidden: false,
            full_width: self.draws_full_width(cx),
            story: false,
            visit: self.visit.shown(),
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

    pub(crate) fn read_active(&mut self, cx: &mut Context<Self>) {
        let resources: Vec<_> = (self.channels.ready().into_iter().flatten())
            .filter(|info| !chat_contract::is_direct(&info.channel.id))
            .map(|info| crate::place::resource(&info.channel.id))
            .collect();
        if resources.is_empty() {
            return;
        }
        let read = cx
            .host()
            .query(conversations_contract::ask::SpokenAt { resources });
        self.reading_active = Some(cx.land(read, |chat, spoken, cx| {
            let spoken = match spoken {
                Ok(spoken) => crate::queries::spoken_by_room(spoken),
                Err(refusal) => {
                    return cx.log_refused("when each channel was last spoken in", &refusal);
                }
            };
            chat.active = spoken;
            chat.settle_rooms_named(cx);
        }));
    }

    fn named_rooms(&self) -> NamedRooms {
        let chain = &self.session.chain_id;
        let channels = self.channels.ready().into_iter().flatten();
        let mut rooms: Vec<(Option<String>, Option<u64>, NamedRoom)> = channels
            .filter(|info| !chat_contract::is_direct(&info.channel.id))
            .filter_map(|info| {
                let id = &info.channel.id;
                let link = crate::links::channel_link(chain, id, None)?;
                let folder = (self.folder_of(id))
                    .and_then(|folder| self.folder(folder))
                    .map(|folder| folder.name.clone());
                let made_by_people = chat_contract::namespace::program(id).is_none();
                let room = NamedRoom {
                    name: info.channel.name.clone(),
                    link,
                    group: Some(folder.clone().unwrap_or_else(|| words::CHANNELS.to_owned())),
                    offered: made_by_people && !info.channel.archived,
                };
                Some((folder, self.active.get(id).copied(), room))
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
        let asked = cx.listener(move |chat: &mut Chat, asked: &view::FrameAsked, _, cx| {
            chat.frame_asked(root, asked, cx)
        });
        let embed = view::embed(key, link).body().given(given).on_ask(asked);
        Some(match self.inline {
            true => embed.flows(),
            false => embed.shares_layer(),
        })
    }

    pub(crate) fn frame_asked(
        &mut self,
        thread: Option<u64>,
        asked: &view::FrameAsked,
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
        let Some(ask) = asked.ask else {
            return;
        };
        let host = cx.host();
        let kind = asked.kind.as_str();
        let read = match kind {
            THREAD_OPEN => {
                frame::decode::<ThreadOpen>(body).map(|open| self.thread_asked(open, cx))
            }
            NOTES => frame::decode::<NotesAsk>(body)
                .map(|notes| self.notes_asked(thread, ask, notes, cx)),
            ACCESSORIES => frame::decode::<AccessoriesAsk>(body)
                .map(|offer| self.accessories_asked(thread, ask, offer, cx)),
            SEALED_OPEN => frame::decode::<SealedOpen>(body).map(|open| {
                self.open_asked(ask, place_of(&open.at), open.seqs, cx);
                None
            }),
            ROOMS => {
                frame::decode::<RoomsAsk>(body).map(|_| Some(frame::encode(&self.named_rooms())))
            }
            POST => frame::decode::<PostAsk>(body).map(|post| {
                self.post_asked(ask, post, true, cx);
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

    fn thread_asked(&mut self, open: ThreadOpen, cx: &mut Context<Self>) -> Option<Vec<u8>> {
        let opened = match self.threads_below() || open.at.thread().is_some() {
            true => {
                if open.seq.is_some() {
                    self.pick_filter(None, cx);
                }
                ThreadOpened::Below
            }
            false => {
                let place = place_of(&open.at);
                match open.landing {
                    true => self.landing_led_to_a_thread(place, open.root, open.seq, cx),
                    false => {
                        self.reader_opened_a_page_of_the_room();
                        self.open_thread_beside(place, open.root, open.seq, cx);
                    }
                }
                ThreadOpened::Opened
            }
        };
        Some(frame::encode(&opened))
    }

    fn notes_asked(
        &mut self,
        thread: Option<u64>,
        ask: u64,
        notes: NotesAsk,
        cx: &mut Context<Self>,
    ) -> Option<Vec<u8>> {
        let asked_by = (place_of(&notes.at), (thread, NOTES));
        self.deliveries_asked(ask, asked_by, notes.messages, cx, |_, deliveries| {
            let notes = deliveries
                .into_iter()
                .map(|(message, outcome)| (message, words::delivery(&outcome.delivery)))
                .collect();
            frame::encode(&Notes { notes })
        })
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
        let asked_by = (id, (thread, ACCESSORIES));
        self.deliveries_asked(
            ask,
            asked_by,
            offer.messages,
            cx,
            move |chat, deliveries| {
                let room = chat.room.as_ref().filter(|room| room.id == place);
                let items = deliveries
                    .iter()
                    .flat_map(|(message, outcome)| {
                        let open = room.is_some_and(|room| room.sent_on.detail_open(message));
                        crate::delivered::accessories(message, outcome, open, &slots)
                    })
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
        let opens_its_detail = on_that_screen && act.action == crate::delivered::DETAIL;
        if !opens_its_detail {
            return;
        }
        room.sent_on.toggle_detail(act.message);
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

    fn open_asked(&mut self, ask: u64, id: String, seqs: Vec<u64>, cx: &mut Context<Self>) {
        let Some(seal) = self.seals.rooms.get(&id).cloned() else {
            return self.open_kept(ask, id, seqs, cx);
        };
        let host = cx.host();
        let (asked, whose) = (seqs.clone(), self.whose.clone());
        let read = async move { crate::sealing::shown(&host, &seal, &seqs).await };
        cx.land(read, move |chat, read, cx| {
            if chat.whose != whose {
                return chat.open_asked(ask, id, asked, cx);
            }
            match read {
                Ok((rows, behind)) => {
                    if behind {
                        chat.read_seal(id, cx);
                    }
                    answer(cx.host(), ask, frame::encode(&SealedOpened { rows }), cx);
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
    fn open_kept(&mut self, ask: u64, id: String, seqs: Vec<u64>, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return self.open_once_sealed(ask, id, seqs, cx);
        };
        let (host, slot) = (cx.host(), self.seals.slot.clone());
        let (channel, asked, whose) = (id.clone(), seqs.clone(), self.whose.clone());
        let read = async move { crate::sealing::kept(&host, &slot, &channel, me, &asked).await };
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
            let rows = kept.into_iter().map(|(seq, blocks)| (seq, Some(blocks)));
            let opened = SealedOpened {
                rows: rows.collect(),
            };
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
        let posts = self.frames.posts.remove(id).unwrap_or_default();
        for held in posts {
            self.post_asked(held.ask, held.post, false, cx);
        }
    }

    pub(crate) fn seal_unread(&mut self, id: &str, cx: &mut Context<Self>) {
        let opens = self.frames.opens.remove(id).unwrap_or_default();
        for (ask, seqs) in opens {
            answer(cx.host(), ask, frame::encode(&unopened(&seqs)), cx);
        }
    }

    // What waited on a seal as the reader changed: no row opens by the last one's, and a post waits on
    // only for its writer.
    pub(crate) fn waits_replaced(&mut self, somebody_else: bool, cx: &mut Context<Self>) {
        let opens: Vec<String> = self.frames.opens.keys().cloned().collect();
        for id in opens {
            self.seal_unread(&id, cx);
        }
        if !somebody_else {
            let rooms: Vec<String> = self.frames.posts.keys().cloned().collect();
            for room in rooms {
                self.await_seal(room, cx);
            }
            return;
        }
        let refused = frame::encode(&Posted::Refused(words::HELD_FOR_ANOTHER.to_owned()));
        for held in std::mem::take(&mut self.frames.posts)
            .into_values()
            .flatten()
        {
            answer(cx.host(), held.ask, refused.clone(), cx);
        }
    }

    fn post_asked(&mut self, ask: u64, post: PostAsk, pressed: bool, cx: &mut Context<Self>) {
        let route = self.route(&place_of(&post.at), pressed);
        let op = conversations_contract::Op::Post {
            at: post.at.clone(),
            message_id: post.message_id.clone(),
            blocks: post.blocks.clone(),
            in_timeline: post.in_timeline,
        };
        let host = cx.host();
        let whose = self.whose.clone();
        let sent = async move { Ok::<_, Error>(crate::posting::deliver(&host, &route, op).await) };
        cx.land(sent, move |chat, delivered, cx| {
            let sent = match delivered {
                Ok(delivered) => {
                    if let Some((me, kept)) = delivered.kept {
                        chat.device_kept(me, kept, cx);
                    }
                    delivered.sent
                }
                Err(refusal) => Sent::Refused(design::sentence(&refusal)),
            };
            chat.post_landed(&whose, (ask, post), sent, cx);
        })
        .detach();
    }

    // How a post ended, and whose it was as it was handed over. One held waits under its own room's
    // seal, whichever room is open by now, until somebody else is here.
    pub(crate) fn post_landed(
        &mut self,
        whose: &view::Whose,
        (ask, post): (u64, PostAsk),
        sent: Sent,
        cx: &mut Context<Self>,
    ) {
        let posted = match sent {
            Sent::Landed => Posted::Taken,
            Sent::Refused(said) => Posted::Refused(said),
            Sent::Held(_) if self.whose != *whose => {
                Posted::Refused(words::HELD_FOR_ANOTHER.to_owned())
            }
            Sent::Held(said) => {
                self.notice = said;
                let room = place_of(&post.at);
                let held = self.frames.posts.entry(room.clone()).or_default();
                held.push(HeldPost { ask, post });
                self.await_seal(room, cx);
                return cx.notify();
            }
        };
        answer(cx.host(), ask, frame::encode(&posted), cx);
    }
}
