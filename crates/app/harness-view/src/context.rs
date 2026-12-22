//! What fills the open conversation's context: harness's Context read while the panel shows, again
//! after each turn the conversation takes or a summary, and one of its frames opened beside it.
use harness_contract::{ContextReport, Frame};
use identity_contract::PageRequest;
use view::prelude::*;

use crate::{Agents, Screen};

pub(crate) const OPEN: &str = "context";
pub(crate) const LARGEST: u32 = 10;

#[derive(Default)]
pub(crate) struct State {
    pub report: Reread<Option<ContextReport>>,
    asked: Option<(u64, u64, u64)>,
    opening: Option<Task<()>>,
}

async fn report(host: Host, thread: u64) -> Result<Option<ContextReport>, Error> {
    host.query(harness_contract::ask::Context {
        thread,
        largest: LARGEST,
    })
    .await
}

async fn frame(host: Host, thread: u64, seq: u64) -> Result<Option<Frame>, Error> {
    let one = PageRequest {
        after: None,
        limit: Some(1),
    };
    let asked = harness_contract::ask::FramesFrom {
        thread,
        from: seq,
        page: one,
    };
    let read = host.query(asked).await?;
    Ok(read.items.into_iter().find(|frame| frame.seq == seq))
}

impl Agents {
    pub(crate) fn context_shown(&self) -> bool {
        matches!(self.screen, Screen::Usage(_)) || crate::ui::opened(self, OPEN, false)
    }

    pub(crate) fn follow_context(&mut self, cx: &mut Context<Self>) {
        if !self.context_shown() {
            return;
        }
        let Some(Some(shown)) = self.transcript.ready() else {
            return;
        };
        let row = &shown.thread;
        let turn = (row.id, row.seen, row.base);
        if self.context.asked == Some(turn) {
            return;
        }
        if self.context.asked.map(|(thread, _, _)| thread) != Some(row.id) {
            self.context.report = Reread::default();
        }
        self.context.asked = Some(turn);
        self.read_context(cx);
    }

    fn read_context(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.context.asked.map(|(thread, _, _)| thread) else {
            return;
        };
        let host = cx.host();
        cx.reread(
            self,
            |view| &mut view.context.report,
            move |_, _| report(host, thread),
            Self::read_context,
        );
    }

    pub(crate) fn toggle_context(&mut self, cx: &mut Context<Self>) {
        if !self.open.remove(OPEN) {
            self.open.insert(OPEN.to_owned());
        }
        self.context.asked = None;
        self.follow_context(cx);
        cx.notify();
    }

    pub(crate) fn open_context_frame(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some(thread) = self.screen.thread() else {
            return;
        };
        let read = frame(cx.host(), thread, seq);
        self.context.opening = Some(cx.land(read, |view, frame, cx| {
            view.context.opening = None;
            match frame {
                Ok(Some(frame)) => {
                    view.sheet = None;
                    view.payload = Some(crate::ui::payload::Opened::frame(&frame));
                    cx.notify();
                }
                Ok(None) => {}
                Err(refusal) => cx.log_refused("a frame of the context", &refusal),
            }
        }));
    }
}
