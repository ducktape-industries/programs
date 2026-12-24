//! The phone Usage screen's newest turns: the turns among the open conversation's last page of
//! frames, read while the screen shows and again after each turn it takes.
use harness_contract::{Body, Frame};
use view::prelude::*;

use crate::talk::Talk;

pub(crate) const FRAMES_READ: u64 = 200;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) newest: Reread<Vec<Frame>>,
    asked: Option<u64>,
}

impl State {
    pub(crate) fn forget_refused(&mut self) {
        if self.newest.refused().or(self.newest.failed()).is_some() {
            self.asked = None;
        }
    }
}

async fn newest(host: Host, thread: u64, frames: u64) -> Result<Vec<Frame>, Error> {
    let count = frames.min(FRAMES_READ);
    let read = crate::read::frames(host, thread, frames + 1 - count, count).await?;
    let turns = read
        .into_iter()
        .filter(|frame| matches!(frame.body, Body::Turn { .. }));
    Ok(turns.collect())
}

impl Talk {
    pub(crate) fn follow_turns(&mut self, cx: &mut Context<Self>) {
        if !self.beside.turns {
            self.turns.forget_refused();
            return;
        }
        let turn = self.shown().map(|shown| shown.thread.seen);
        let is_due = turn.is_some() && self.turns.asked != turn;
        if is_due {
            self.turns.asked = turn;
            self.read_turns(cx);
        }
    }

    fn read_turns(&mut self, cx: &mut Context<Self>) {
        let Some(frames) = self.shown().map(|shown| shown.thread.frames) else {
            return;
        };
        let (host, thread) = (cx.host(), self.id);
        cx.reread(
            self,
            |talk| &mut talk.turns.newest,
            move |_, _| newest(host, thread, frames),
            Self::read_turns,
        );
    }
}
