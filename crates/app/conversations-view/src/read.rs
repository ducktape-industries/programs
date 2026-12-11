//! What the open conversation shows: its address, the newest root read at its foot and each thread
//! on screen below its message with its newest reply, once each time it moves. The host keeps where
//! the reader has read to (`host.shown`); a view that frames it and hears is told too.
use conversations::frame::{Given, SHOWN, Shown};
use view::methods::{FrameAsking, FrameGiven, FrameTell, Framed, ReadPlace, TellShown};
use view::prelude::*;

use crate::Conversation;

#[derive(Default)]
pub(crate) struct Reads {
    pub(crate) boundary: u64,
    pub(crate) visible: bool,
    pub(crate) hears: bool,
    told: Option<Shown>,
}

impl Conversation {
    pub(crate) fn follow_frame(&mut self, cx: &mut Context<Self>) {
        cx.follow::<FrameGiven>((), |chat, framed, cx| match framed {
            Ok(framed) => chat.framed_by(framed, cx),
            Err(refusal) => cx.log_refused("what the embedder hands", &refusal),
        })
        .detach();
    }

    fn framed_by(&mut self, framed: Framed, cx: &mut Context<Self>) {
        let given = conversations::frame::decode::<Given>(&framed.given).unwrap_or_default();
        self.framed = !framed.given.is_empty() || framed.hears;
        self.flows = framed.flows;
        self.reads.hears = framed.hears;
        self.reads.boundary = given.entry.unwrap_or(0);
        self.hosted.given(given.rows);
        self.reads.told = None;
        cx.notify();
    }

    fn on_screen(&self) -> Option<Shown> {
        let room = self.room.as_ref().filter(|_| self.reads.visible)?;
        let roots = room.messages.ready().into_iter().flatten();
        let newest_root = roots
            .filter(|row| row.thread.is_none())
            .map(|row| row.seq)
            .max();
        let at_its_foot = room.at_tail && !room.landed;
        let read_to = newest_root.filter(|_| at_its_foot);
        let drawn = self.timeline_drawn.borrow();
        let threads = (room.threads.values())
            .filter(|thread| !self.threads_open.shut(&room.id, thread.root))
            .filter(|thread| on_screen_below(&drawn, room, thread))
            .filter_map(|thread| {
                let replies = thread.replies.ready().into_iter().flatten();
                let newest = replies.map(|row| row.seq).max()?;
                Some((thread.root, newest))
            })
            .collect();
        Some(Shown {
            at: crate::place::address(&room.id),
            read_to,
            threads,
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
