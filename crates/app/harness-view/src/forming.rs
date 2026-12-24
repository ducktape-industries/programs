//! The reply the open conversation's agent is forming, piece by piece: apart from the transcript, so
//! that what is written draws its own row and nothing beside it.
use harness_contract::{Partial, PieceAt};
use view::prelude::*;

use crate::log_refused;
use crate::read::{Drafted, partial_since};

#[derive(Default)]
pub(crate) struct Forming {
    pub(crate) partial: Option<Partial>,
    thread: u64,
    reply: u64,
    /// Whether it was read since the conversation opened: what it held then was not written now.
    is_followed: bool,
    following: Option<Task<()>>,
}

impl Forming {
    pub(crate) fn of(thread: u64) -> Self {
        Self {
            thread,
            ..Self::default()
        }
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let (thread, seen) = (self.thread, self.seen());
        let following = cx.keep(
            move |_: &mut Self, reading| partial_since(reading.host(), thread, seen.clone()),
            Self::drafted,
        );
        self.following = Some(following);
    }

    fn seen(&self) -> Option<PieceAt> {
        let seq = self.partial.as_ref()?.next_seq.checked_sub(1)?;
        let reply = self.reply;
        Some(PieceAt { reply, seq })
    }

    fn drafted(&mut self, drafted: Result<Option<Drafted>, Error>, cx: &mut Context<Self>) {
        let drafted = match drafted {
            Ok(drafted) => drafted,
            Err(refusal) => return log_refused(&cx.host(), "the reply forming", &refusal),
        };
        let was_followed = std::mem::replace(&mut self.is_followed, true);
        let Some(drafted) = drafted else {
            if self.partial.take().is_some() {
                cx.notify();
            }
            return;
        };
        let is_written_now = was_followed && drafted.is_written();
        if is_written_now {
            cx.haptic(Haptic::Murmur);
        }
        let grew = !drafted.pieces.is_empty();
        let held = self.partial.as_ref();
        let held = held.filter(|_| self.reply == drafted.reply);
        let grown = harness_contract::grown_partial(held, &drafted.head, &drafted.pieces);
        self.partial = Some(grown);
        self.reply = drafted.reply;
        if grew {
            self.read(cx);
        }
        cx.notify();
    }
}
