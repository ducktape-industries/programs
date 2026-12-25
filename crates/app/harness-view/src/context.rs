//! What fills the open conversation's context: harness's Context read while the panel shows, again
//! after each turn the conversation takes or a summary, and one of its frames opened beside it.
use harness_contract::{ContextReport, Frame};
use identity_contract::PageRequest;
use view::prelude::*;

use crate::Agents;
use crate::talk::Talk;

pub(crate) const OPEN: &str = "context";
pub(crate) const LARGEST: u32 = 10;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) report: Reread<Option<ContextReport>>,
    asked: Option<(u64, u64)>,
}

impl State {
    pub(crate) fn forget_refused(&mut self) {
        if self.report.refused().or(self.report.failed()).is_some() {
            self.asked = None;
        }
    }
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

impl Talk {
    pub(crate) fn follow_context(&mut self, cx: &mut Context<Self>) {
        if !self.beside.context {
            self.context.forget_refused();
            return;
        }
        let turn = self
            .shown()
            .map(|shown| (shown.thread.seen, shown.thread.base));
        let is_due = turn.is_some() && self.context.asked != turn;
        if is_due {
            self.context.asked = turn;
            self.read_context(cx);
        }
    }

    fn read_context(&mut self, cx: &mut Context<Self>) {
        let (host, thread) = (cx.host(), self.id);
        cx.reread(
            self,
            |talk| &mut talk.context.report,
            move |_, _| report(host, thread),
            Self::read_context,
        );
    }
}

impl Agents {
    /// Opens a frame of the context beside it, unless the reader has gone on by the time it lands.
    pub(crate) fn open_context_frame(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some(thread) = self.screen.thread() else {
            return;
        };
        let read = frame(cx.host(), thread, seq);
        self.opening = Some(cx.land(read, move |view, frame, cx| {
            view.opening = None;
            match frame {
                Ok(Some(frame)) => {
                    view.sheet = None;
                    view.payload = Some(crate::ui::payload::Opened::frame(&frame));
                    view.turned = Some(crate::walked::Turned::To("payload-close"));
                }
                Ok(None) => view.notice = Some(format!("Harness holds no frame {seq} of it.")),
                Err(refusal) => {
                    let why = design::sentence(&refusal);
                    view.notice = Some(format!("Couldn’t open frame {seq}: {why}"));
                }
            }
            cx.notify();
        }));
    }
}
