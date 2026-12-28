//! The reply the open conversation's agent is forming, apart from the transcript, so that what is
//! written draws its own row and nothing beside it: the words heard as they are written
//! (`working_view::Heard`) while the chain is at that reply, and what landed of it where none are.
use std::collections::BTreeSet;

use harness_contract::{Flow, Forming as Growing, Partial, PieceAt, Said};
use view::prelude::*;
use working_view::{Heard, Hears};

use crate::log_refused;
use crate::read::{Drafted, partial_since};

#[derive(Default)]
pub(crate) struct Forming {
    landed: Option<Partial>,
    heard: Heard,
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

    pub(crate) fn partial(&self) -> Option<&Partial> {
        let landed = self.landed.as_ref()?;
        let heard = self.heard.reply(self.thread);
        let heard = heard.filter(|heard| heard.number == self.reply);
        let heard = heard.map(|heard| &heard.partial);
        let heard = heard.filter(|heard| {
            let stands = landed.flow == Flow::Open;
            stands && how_far(heard) >= how_far(landed)
        });
        Some(heard.unwrap_or(landed))
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        working_view::hear(self, BTreeSet::from([self.thread]), cx);
        let (thread, seen) = (self.thread, self.seen());
        let following = cx.keep(
            move |_: &mut Self, reading| partial_since(reading.host(), thread, seen.clone()),
            Self::drafted,
        );
        self.following = Some(following);
    }

    fn seen(&self) -> Option<PieceAt> {
        let seq = self.landed.as_ref()?.next_seq.checked_sub(1)?;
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
            if self.landed.take().is_some() {
                cx.notify();
            }
            return;
        };
        let was_heard = self.is_heard(drafted.reply);
        let is_written_now = was_followed && !was_heard && drafted.is_written();
        if is_written_now {
            cx.haptic(Haptic::Murmur);
        }
        let grew = !drafted.pieces.is_empty();
        let held = self.landed.as_ref();
        let held = held.filter(|_| self.reply == drafted.reply);
        let grown = harness_contract::grown_partial(held, &drafted.head, &drafted.pieces);
        self.landed = Some(grown);
        self.reply = drafted.reply;
        if grew {
            self.read(cx);
        }
        cx.notify();
    }

    fn is_heard(&self, reply: u64) -> bool {
        let heard = self.heard.reply(self.thread);
        heard.is_some_and(|heard| heard.number == reply)
    }
}

impl Hears for Forming {
    fn replies_heard(&mut self) -> &mut Heard {
        &mut self.heard
    }

    fn went_on(&mut self, _: u64, cx: &mut Context<Self>) {
        let is_shown = self.is_followed && self.landed.is_some() && self.is_heard(self.reply);
        if !is_shown {
            return;
        }
        let said = self.partial().and_then(|partial| partial.said.last());
        if matches!(said, Some(Said::Text(_) | Said::Cited { .. })) {
            cx.haptic(Haptic::Murmur);
        }
        cx.notify();
    }
}

/// How many blocks of a reply are there, and whether the last is whole.
fn how_far(partial: &Partial) -> (usize, bool) {
    let is_growing = matches!(partial.forming, Growing::Kept { .. });
    (partial.said.len(), !is_growing)
}
