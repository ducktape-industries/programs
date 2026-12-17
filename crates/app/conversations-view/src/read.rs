//! What the open conversation shows, told once each time it moves: the newest root read at its foot
//! and each thread on screen with its newest reply (a place read whole adds each loaded root's last
//! reply there). The host keeps it (`host.shown`); a view that frames it and hears is told too.
use std::collections::BTreeMap;

use conversations::frame::{Given, SHOWN, Shown};
use view::methods::{FrameAsking, FrameTell, Framing, ReadPlace, TellShown};
use view::prelude::*;

use crate::Conversation;

#[derive(Default)]
pub(crate) struct Reads {
    pub(crate) boundary: u64,
    pub(crate) visible: bool,
    pub(crate) hears: bool,
    pub(crate) whole: bool,
    told: Option<Shown>,
}

impl Conversation {
    pub(crate) fn follow_frame(&mut self, cx: &mut Context<Self>) {
        cx.follow_framing(|chat, framing, cx| match framing {
            Ok(framing) => chat.framed_by(framing, cx),
            Err(refusal) => cx.log_refused("what the embedder hands", &refusal),
        })
        .detach();
    }

    fn framed_by(&mut self, framing: Framing, cx: &mut Context<Self>) {
        let given = conversations::frame::decode::<Given>(&framing.given).unwrap_or_default();
        self.framed = !framing.given.is_empty() || framing.hears;
        self.frame_layout = framing.layout;
        self.closable = framing.hears && given.close_only;
        self.composer_keyboard = self.composer_keyboard.framed(given.compose);
        self.reads.hears = framing.hears && !given.close_only;
        self.reads.whole = given.whole;
        self.reads.boundary = given.entry.unwrap_or(0);
        self.folds.on = given.fold;
        self.tag = given.tag;
        self.noted.given = given.notes;
        self.offered.given = given.accessories;
        self.named.given = given.rooms;
        self.opened.given = given.seal;
        self.inline = given.inline;
        self.intro = given.intro.clone();
        self.posts = given.posts;
        self.opens_latest = given.latest;
        self.hosted.given(given.rows);
        self.reads.told = None;
        self.tell_landing(cx);
        cx.notify();
    }

    fn on_screen(&self) -> Option<Shown> {
        let room = self.room.as_ref().filter(|_| self.reads.visible)?;
        let at = crate::place::address(&room.id);
        if let Some(root) = self.alone() {
            let thread = room.threads.get(&root);
            let replies = thread.and_then(|thread| thread.replies.ready());
            let newest = replies.into_iter().flatten().map(|row| row.seq).max();
            let threads = newest.map(|newest| (root, newest)).into_iter().collect();
            return Some(Shown {
                at,
                read_to: None,
                threads,
            });
        }
        let roots = room.messages.ready().into_iter().flatten();
        let newest_root = roots
            .filter(|row| row.thread.is_none())
            .map(|row| row.seq)
            .max();
        let at_its_foot = room.at_tail && !room.landed;
        let read_to = newest_root.filter(|_| at_its_foot);
        let drawn = self.timeline_drawn.borrow();
        let mut threads: BTreeMap<u64, u64> = (room.threads.values())
            .filter(|thread| !self.threads_open.shut(&room.id, thread.root))
            .filter(|thread| on_screen_below(&drawn, room, thread))
            .filter_map(|thread| {
                let replies = thread.replies.ready().into_iter().flatten();
                let newest = replies.map(|row| row.seq).max()?;
                Some((thread.root, newest))
            })
            .collect();
        if self.reads.whole && read_to.is_some() {
            let replied = (room.messages.ready().into_iter().flatten())
                .filter(|row| row.thread.is_none())
                .filter_map(|row| Some((row.seq, row.last_reply_seq?)));
            for (root, last) in replied {
                let to = threads.entry(root).or_default();
                *to = (*to).max(last);
            }
        }
        Some(Shown {
            at,
            read_to,
            threads: threads.into_iter().collect(),
        })
    }

    pub(crate) fn settle_reads(&mut self, cx: &mut Context<Self>) {
        let shown = self.on_screen();
        if shown == self.reads.told {
            return;
        }
        self.reads.told = shown.clone();
        let Some(shown) = shown else {
            return;
        };
        cx.host().notify::<TellShown>(ReadPlace {
            conversation: conversations::link::path(&shown.at, None).join("/"),
            read_to: shown.read_to.unwrap_or_default(),
            threads: shown.threads.clone(),
            since: 0,
        });
        if !self.reads.hears {
            return;
        }
        let Ok(body) = borsh::to_vec(&shown) else {
            return;
        };
        let kind = SHOWN.to_owned();
        cx.host().notify::<FrameTell>(FrameAsking { kind, body });
    }
}

fn on_screen_below(
    timeline: &crate::state::Drawn,
    room: &crate::Room,
    thread: &crate::Thread,
) -> bool {
    let keys = timeline.keys.as_slice();
    let shown = timeline.shown.start.min(keys.len())..timeline.shown.end.min(keys.len());
    let mut rows = room.messages.ready().into_iter().flatten();
    let root = rows.find(|row| row.seq == thread.root);
    let root_shown = root.is_some_and(|row| keys[shown].contains(&row.message_id));
    root_shown && thread.scroll == crate::state::ThreadScroll::AtEnd
}
