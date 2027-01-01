//! The newest turns of the conversation whose usage is shown: those among its last page of frames,
//! read while that shows and again after each turn it takes.
use harness_contract::{Body, Frame};
use view::prelude::*;

use crate::talk::Talk;

pub(crate) const FRAMES_READ: u64 = 200;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) newest: Reread<Newest>,
    asked: Option<(u64, u64)>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Newest {
    pub turns: Vec<Frame>,
    pub since_message: u64,
}

impl State {
    pub(crate) fn forget_refused(&mut self) {
        if self.newest.refused().or(self.newest.failed()).is_some() {
            self.asked = None;
        }
    }
}

async fn newest(host: Host, thread: u64, frames: u64) -> Result<Newest, Error> {
    let count = frames.min(FRAMES_READ);
    let read = crate::read::frames(host, thread, frames + 1 - count, count).await?;
    let mut turns = Vec::new();
    let mut since = (count == frames).then_some(0);
    for frame in read {
        match frame.body {
            Body::Post { .. } | Body::Heard { .. } | Body::Harness { .. } => since = Some(0),
            _ if frame.body.is_a_turn_that_goes_on_in_a_later_frame() => {}
            Body::Turn { .. } => {
                since = since.map(|count| count + 1);
                turns.push(frame);
            }
            _ => {}
        }
    }
    Ok(Newest {
        turns,
        since_message: since.unwrap_or_default(),
    })
}

impl Talk {
    pub(crate) fn follow_turns(&mut self, cx: &mut Context<Self>) {
        if !self.beside.turns {
            self.turns.forget_refused();
            return;
        }
        let turn = self
            .shown()
            .map(|shown| (shown.thread.seen, shown.thread.last_input));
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
