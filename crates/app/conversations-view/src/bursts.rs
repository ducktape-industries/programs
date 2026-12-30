//! Runs of messages that fold to one line, reversible and view-local: a program's own, one after another, and what
//! agents say to one another where the words are told alone. News the room asked to hear is what somebody wants to
//! read there, so it never folds. A run ends where something else stands between two messages, and the message after
//! it says its author again. A new day ends a program's, whose events are looked up by their day, and never the agents',
//! who are one line between two people's words however long they talk: that line says the day it ends on.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Range, RangeInclusive};
use std::rc::Rc;

use conversations_contract::Block;
use conversations_contract::Principal;
use view::prelude::*;

use crate::among_agents::{are_among_agents, who_talks};
use crate::hosted::stands_between;
use crate::message::{ChatMessage, unread_seq};
use crate::{Closing, Conversation, Pane};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Program {
        name: String,
        failures: usize,
    },
    Agents {
        who: Vec<Principal>,
        /// When the last was said, where that is on a later day than the first.
        until: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Burst {
    pub(crate) id: String,
    pub(crate) of: Of,
    pub(crate) count: usize,
    pub(crate) held: RangeInclusive<u64>,
    pub(crate) expanded: bool,
}

pub(crate) struct Projected {
    source: Rc<[ChatMessage]>,
    groups: BTreeMap<String, Burst>,
    say_their_author: BTreeSet<usize>,
    messages: Rc<[ChatMessage]>,
}

pub(crate) struct Projection {
    pub(crate) messages: Rc<[ChatMessage]>,
    pub(crate) groups: BTreeMap<String, Burst>,
    pub(crate) among_agents: Rc<BTreeSet<String>>,
    pub(crate) original_indices: Vec<usize>,
    pub(crate) closing: Rc<[Closing]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Folds {
    ProgramsOwn,
    AmongAgents,
}

impl Folds {
    fn fewest(self) -> usize {
        match self {
            Folds::ProgramsOwn => 2,
            Folds::AmongAgents => 1,
        }
    }

    fn holds(self, first: &ChatMessage, next: &ChatMessage) -> bool {
        match self {
            Folds::ProgramsOwn => {
                next.from == first.from && next.thread == first.thread && !next.opens_day
            }
            Folds::AmongAgents => true,
        }
    }
}

fn runs(chat: &Conversation, pane: Pane, messages: &[ChatMessage]) -> Vec<(Folds, Range<usize>)> {
    let filtered = pane == Pane::Timeline && chat.filtered().is_some();
    if filtered {
        return Vec::new();
    }
    let names = chat.names();
    let tells_words_alone = chat.said_alone && pane == Pane::Timeline;
    let among_agents = match tells_words_alone {
        true => are_among_agents(
            messages,
            &chat.hosted,
            names,
            chat.may_hold_a_persons_words_above(),
        ),
        false => Vec::new(),
    };
    let room = chat.room_id();
    let folds = |at: usize| {
        let message = messages.get(at)?;
        let holds_a_thread = tells_words_alone && message.reply_count > 0;
        let available = !message.deleted && !message.pending && !holds_a_thread;
        let is_a_programs =
            available && !message.is_heard && names.program(&message.from).is_some();
        let is_among_agents = available
            && among_agents.get(at) == Some(&true)
            && !chat.folds.was_read_as_written(&room, &message.id);
        match (is_a_programs, is_among_agents) {
            (true, _) => Some(Folds::ProgramsOwn),
            (false, true) => Some(Folds::AmongAgents),
            (false, false) => None,
        }
    };
    let unread = unread_seq(messages, chat.read_to(pane).as_ref());
    let hosted = chat.hosted_among(pane, messages);
    let mut runs = Vec::new();
    let mut at = 0;
    while at < messages.len() {
        let Some(kind) = folds(at) else {
            at += 1;
            continue;
        };
        let joins = |end: &usize| {
            let (above, next) = (&messages[end - 1], &messages[*end]);
            folds(*end) == Some(kind)
                && kind.holds(&messages[at], next)
                && unread != Some(next.seq)
                && !next.starts_again
                && !stands_between(hosted, above.time, next.time)
        };
        let joined = (at + 1..messages.len()).take_while(joins).count();
        let end = at + 1 + joined;
        if end - at >= kind.fewest() {
            runs.push((kind, at..end));
        }
        at = end;
    }
    runs
}

fn failures(messages: &[ChatMessage]) -> usize {
    messages
        .iter()
        .filter(|message| {
            matches!(message.blocks.as_slice(),
                [Block::Notice(notice), ..] if notice.status == conversations_contract::message::Status::Failed)
        })
        .count()
}

fn ends_on_a_later_day(run: &[ChatMessage]) -> Option<u64> {
    let goes_on_into_another = run.iter().skip(1).any(|message| message.opens_day);
    let last = run.last().filter(|_| goes_on_into_another)?;
    last.time
}

impl Conversation {
    fn first_under_a_hosted_row(&self, pane: Pane, messages: &[ChatMessage]) -> BTreeSet<usize> {
        let hosted = self.hosted_among(pane, messages);
        let is_under_one = |at: &usize| {
            let (above, message) = (&messages[at - 1], &messages[*at]);
            stands_between(hosted, above.time, message.time)
        };
        match hosted.is_empty() {
            true => BTreeSet::new(),
            false => (1..messages.len()).filter(is_under_one).collect(),
        }
    }

    pub(crate) fn burst_projection(&self, pane: Pane) -> Projection {
        let messages = self.messages(pane);
        let runs = runs(self, pane, &messages);
        let mut say_their_author = self.first_under_a_hosted_row(pane, &messages);
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let room = self.room_id();
        let mut groups = BTreeMap::new();
        let mut among_agents = BTreeSet::new();
        let mut original_indices = Vec::new();
        let mut at = 0;
        for (kind, range) in runs {
            original_indices.extend(at..range.start);
            let held = &messages[range.clone()];
            let first = &messages[range.start];
            let seqs = first.seq..=messages[range.end - 1].seq;
            let targeted = held.iter().any(|message| {
                self.message_focused(pane, message.seq) || self.find_current() == Some(message.seq)
            });
            let failures = failures(held);
            let opens = self.folds.run_opens(&room, pane, &seqs);
            let expanded = opens.unwrap_or(targeted || failures > 0);
            let of = match kind {
                Folds::ProgramsOwn => Of::Program {
                    name: first.author.clone(),
                    failures,
                },
                Folds::AmongAgents => Of::Agents {
                    who: who_talks(held),
                    until: ends_on_a_later_day(held),
                },
            };
            if kind == Folds::AmongAgents {
                say_their_author.extend([range.start, range.end]);
                let shown = held.iter().filter(|_| expanded);
                among_agents.extend(shown.map(|message| message.id.clone()));
            }
            groups.insert(
                first.id.clone(),
                Burst {
                    id: first.id.clone(),
                    of,
                    count: range.len(),
                    held: seqs,
                    expanded,
                },
            );
            original_indices.push(range.start);
            if expanded {
                original_indices.extend(range.start + 1..range.end);
            }
            at = range.end;
        }
        original_indices.extend(at..messages.len());
        let places = drawn.folded.iter().flat_map(|folded| &folded.closing);
        let closing = places.map(|place| Closing {
            id: place.id.clone(),
            above: original_indices.partition_point(|at| *at < place.above),
            time: place.time,
        });
        let closing: Rc<[Closing]> = closing.collect();
        drop(drawn);
        let is_as_it_was = groups.is_empty() && say_their_author.is_empty();
        let messages = match is_as_it_was {
            true => messages,
            false => self.projected(pane, messages, &groups, say_their_author, &original_indices),
        };
        Projection {
            messages,
            groups,
            among_agents: Rc::new(among_agents),
            original_indices,
            closing,
        }
    }

    fn projected(
        &self,
        pane: Pane,
        source: Rc<[ChatMessage]>,
        groups: &BTreeMap<String, Burst>,
        say_their_author: BTreeSet<usize>,
        original_indices: &[usize],
    ) -> Rc<[ChatMessage]> {
        let drawn = self.drawn(pane);
        let mut drawn = drawn.borrow_mut();
        let is_same = |kept: &&Projected| {
            Rc::ptr_eq(&kept.source, &source)
                && kept.groups == *groups
                && kept.say_their_author == say_their_author
        };
        if let Some(kept) = drawn.projected.as_ref().filter(is_same) {
            return kept.messages.clone();
        }
        let mut below_the_last = 0;
        let messages = original_indices.iter().map(|at| {
            let folded_above = &source[below_the_last..*at];
            below_the_last = at + 1;
            let mut message = source[*at].clone();
            message.show_author |= say_their_author.contains(at);
            message.opens_day |= folded_above.iter().any(|folded| folded.opens_day);
            message
        });
        let messages: Rc<[ChatMessage]> = messages.collect();
        drawn.projected = Some(Projected {
            source,
            groups: groups.clone(),
            say_their_author,
            messages: messages.clone(),
        });
        messages
    }

    pub(crate) fn is_among_agents(&self, pane: Pane, id: &str) -> bool {
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let listing = drawn.listing.as_ref();
        listing.is_some_and(|listing| listing.among_agents.contains(id))
    }

    pub(crate) fn toggle_burst(&mut self, pane: Pane, id: &str, cx: &mut Context<Self>) -> bool {
        self.let_go();
        self.set_cursor(pane, crate::state::Cursor::on(id.to_owned()));
        let Some(run) = self.burst_projection(pane).groups.remove(id) else {
            return false;
        };
        let opens = !run.expanded;
        (self.folds).press_run(self.room_id(), pane, run.held, opens);
        self.drawn(pane).borrow_mut().aim = Some(crate::Aim::Row(id.to_owned()));
        cx.notify();
        opens
    }

    pub(crate) fn reveal(&mut self, pane: Pane, seq: u64) {
        self.folds.reveal(self.room_id(), pane, seq);
    }
}
