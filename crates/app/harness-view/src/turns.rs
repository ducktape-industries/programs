//! The phone Usage screen's newest turns: the turns among the open conversation's last page of
//! frames, read while the screen shows and again after each turn it takes.
use harness_contract::{Body, Frame};
use view::prelude::*;

use crate::{Agents, Screen};

pub(crate) const FRAMES_READ: u64 = 200;

#[derive(Default)]
pub(crate) struct State {
    pub newest: Reread<Vec<Frame>>,
    asked: Option<(u64, u64)>,
}

async fn newest(host: Host, thread: u64, frames: u64) -> Result<Vec<Frame>, Error> {
    let count = frames.min(FRAMES_READ);
    let read = crate::read::frames(host, thread, frames + 1 - count, count).await?;
    let turns = read
        .into_iter()
        .filter(|frame| matches!(frame.body, Body::Turn { .. }));
    Ok(turns.collect())
}

impl Agents {
    pub(crate) fn follow_turns(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.screen, Screen::Usage(_)) {
            return;
        }
        let Some(Some(shown)) = self.transcript.ready() else {
            return;
        };
        let row = &shown.thread;
        let turn = (row.id, row.seen);
        if self.turns.asked == Some(turn) {
            return;
        }
        if self.turns.asked.map(|(thread, _)| thread) != Some(row.id) {
            self.turns.newest = Reread::default();
        }
        self.turns.asked = Some(turn);
        self.read_turns(cx);
    }

    fn read_turns(&mut self, cx: &mut Context<Self>) {
        let Some(Some(shown)) = self.transcript.ready() else {
            return;
        };
        let (thread, frames) = (shown.thread.id, shown.thread.frames);
        let host = cx.host();
        cx.reread(
            self,
            |view| &mut view.turns.newest,
            move |_, _| newest(host, thread, frames),
            Self::read_turns,
        );
    }
}
