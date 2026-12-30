//! The reply the open conversation's agent is forming, apart from the transcript, so that what is
//! written draws its own row and nothing beside it: the words heard as they are written
//! (`working_view::Heard`) while the chain is at that reply, and what landed of it where none are.
//! The chain may tell no more of a reply because it is over, or because it goes on where this reader
//! may not read it. Either way its words stand as they were until the record says what became of it
//! (`Forming::recorded_before`) or the chain tells more of it, so a reader never sees them go and come
//! back.
use std::collections::BTreeSet;

use harness_contract::{Flow, Forming as Growing, Partial, PieceAt, Said};
use view::prelude::*;
use working_view::{Heard, Hears};

use crate::log_refused;
use crate::read::{Drafted, partial_since};

struct Reply {
    number: u64,
    landed: Partial,
    /// What stood of it as the chain told no more of it.
    stood: Option<Partial>,
}

impl Reply {
    fn words(&self) -> &Partial {
        self.stood.as_ref().unwrap_or(&self.landed)
    }
}

#[derive(Default)]
pub(crate) struct Forming {
    /// The last that was read.
    reply: Option<Reply>,
    /// Over, since a later one was read, and not in the record yet: the one whose words stand, and the
    /// last after it.
    ended: Vec<Reply>,
    /// Nothing stands any more for a reply before this one, so a late answer about one is let go.
    past: u64,
    heard: Heard,
    /// The reply heard last, by its number, as the chain tells one.
    heard_as: Option<(u64, Partial)>,
    thread: u64,
    /// Whether it was read since the conversation opened: what it held then was not written now.
    is_followed: bool,
    following: Option<Task<()>>,
}

/// The chain tells no more of a reply: whether it is over, and what became of it, is asked with the
/// record.
pub(crate) struct Silent;

impl EventEmitter<Silent> for Forming {}

impl Forming {
    pub(crate) fn of(thread: u64) -> Self {
        Self {
            thread,
            ..Self::default()
        }
    }

    pub(crate) fn partial(&self) -> Option<&Partial> {
        let ended = self.ended.first().map(Reply::words);
        ended.or_else(|| self.being_written())
    }

    /// Whether words stand here that the record may have the end of.
    pub(crate) fn awaits_the_record(&self) -> bool {
        let is_silent = |reply: &Reply| reply.stood.is_some();
        !self.ended.is_empty() || self.reply.as_ref().is_some_and(is_silent)
    }

    /// The number of the last reply that was read.
    pub(crate) fn last(&self) -> Option<u64> {
        self.reply.as_ref().map(|reply| reply.number)
    }

    fn being_written(&self) -> Option<&Partial> {
        let reply = self.reply.as_ref()?;
        let heard = self.heard_as.as_ref();
        let heard = heard.filter(|(number, _)| *number == reply.number);
        let heard = heard.map(|(_, heard)| heard).filter(|heard| {
            let stands = reply.landed.flow == Flow::Open;
            stands && how_far(heard) >= how_far(&reply.landed)
        });
        Some(heard.unwrap_or(reply.words()))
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
        let Reply { number, landed, .. } = self.reply.as_ref()?;
        let seq = landed.next_seq.checked_sub(1)?;
        Some(PieceAt {
            reply: *number,
            seq,
        })
    }

    fn drafted(&mut self, drafted: Result<Option<Drafted>, Error>, cx: &mut Context<Self>) {
        let drafted = match drafted {
            Ok(drafted) => drafted,
            Err(refusal) => return log_refused(&cx.host(), "the reply forming", &refusal),
        };
        let was_followed = std::mem::replace(&mut self.is_followed, true);
        let Some(drafted) = drafted else {
            return self.falls_silent(cx);
        };
        if drafted.reply < self.past {
            return;
        }
        if self.last().is_some_and(|last| last != drafted.reply) {
            self.ends(cx);
        }
        let was_heard = self.is_heard(drafted.reply);
        let is_written_now = was_followed && !was_heard && drafted.is_written();
        if is_written_now {
            cx.haptic(Haptic::Murmur);
        }
        let grew = !drafted.pieces.is_empty();
        let held = self.reply.as_ref().map(|held| &held.landed);
        let landed = harness_contract::grown_partial(held, &drafted.head, &drafted.pieces);
        self.reply = Some(Reply {
            number: drafted.reply,
            landed,
            stood: None,
        });
        if grew {
            self.read(cx);
        }
        cx.notify();
    }

    fn falls_silent(&mut self, cx: &mut Context<Self>) {
        let stood = self.being_written().cloned();
        let told = self.reply.as_mut().filter(|reply| reply.stood.is_none());
        if let Some(reply) = told {
            reply.stood = stood;
            cx.emit(Silent);
        }
    }

    fn ends(&mut self, cx: &mut Context<Self>) {
        let stood = self.being_written().cloned();
        let over = self.reply.take().map(|reply| Reply { stood, ..reply });
        self.ended.truncate(1);
        self.ended.extend(over);
        cx.emit(Silent);
    }

    /// The record draws what became of every reply before `next`. Says whether words of one stood.
    pub(crate) fn recorded_before(&mut self, next: u64, cx: &mut Context<Self>) -> bool {
        let is_in_it = |reply: &Reply| reply.number < next;
        let has_words = self
            .partial()
            .is_some_and(|partial| !partial.said.is_empty());
        let stands = self.ended.first().or(self.reply.as_ref());
        let stood = has_words && stands.is_some_and(is_in_it);
        self.past = self.past.max(next);
        self.ended.retain(|reply| !is_in_it(reply));
        if self.reply.as_ref().is_some_and(is_in_it) {
            self.reply = None;
        }
        cx.notify();
        stood
    }

    /// Nobody watches where the record goes on, so no words stand for what it has yet to draw.
    pub(crate) fn lets_go(&mut self, cx: &mut Context<Self>) {
        if !self.awaits_the_record() {
            return;
        }
        self.ended.clear();
        if self
            .reply
            .as_ref()
            .is_some_and(|reply| reply.stood.is_some())
        {
            self.reply = None;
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
        let heard = self.heard.reply(self.thread);
        self.heard_as = heard.map(|heard| (heard.number, Partial::from(heard)));
        let is_shown = self.last().is_some_and(|last| self.is_heard(last));
        if !(self.is_followed && is_shown) {
            return;
        }
        let said = self.being_written().and_then(|partial| partial.said.last());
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
