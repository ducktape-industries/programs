//! Runs of messages that fold to one line, reversible and view-local: a program's own, one after another, and what
//! agents say to one another where the words are told alone. News the room asked to hear is what somebody wants to
//! read there, so it never folds. A run ends where something else stands between two
//! messages, and the message after it says its author again.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::rc::Rc;

use chat_contract::Principal;
use conversations_contract::Block;
use view::prelude::*;

use crate::among_agents::{are_among_agents, who_talks};
use crate::hosted::stands_between;
use crate::message::{ChatMessage, unread_seq};
use crate::{Closing, Conversation, Pane};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Program { name: String, failures: usize },
    Agents(Vec<Principal>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Burst {
    pub(crate) id: String,
    pub(crate) of: Of,
    pub(crate) count: usize,
    pub(crate) newest: u64,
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
            Folds::ProgramsOwn => next.from == first.from && next.thread == first.thread,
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
    let folds = |at: usize| {
        let message = messages.get(at)?;
        let holds_a_thread = tells_words_alone && message.reply_count > 0;
        let available = !message.deleted && !message.pending && !holds_a_thread;
        let is_a_programs =
            available && !message.is_heard && names.program(&message.from).is_some();
        let is_among_agents = available && among_agents.get(at) == Some(&true);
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
                && !next.opens_day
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
        let mut groups = BTreeMap::new();
        let mut among_agents = BTreeSet::new();
        let mut original_indices = Vec::new();
        let mut at = 0;
        for (kind, range) in runs {
            original_indices.extend(at..range.start);
            let held = &messages[range.clone()];
            let first = &messages[range.start];
            let targeted = held.iter().any(|message| {
                self.message_focused(pane, message.seq) || self.find_current() == Some(message.seq)
            });
            let failures = failures(held);
            let expanded = drawn
                .burst_disclosures
                .get(&first.id)
                .copied()
                .unwrap_or(targeted || failures > 0);
            let of = match kind {
                Folds::ProgramsOwn => Of::Program {
                    name: first.author.clone(),
                    failures,
                },
                Folds::AmongAgents => Of::Agents(who_talks(held)),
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
                    newest: messages[range.end - 1].seq,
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
        let messages = original_indices.iter().map(|at| {
            let mut message = source[*at].clone();
            message.show_author |= say_their_author.contains(at);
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
        let expanded = self
            .burst_projection(pane)
            .groups
            .get(id)
            .is_some_and(|burst| burst.expanded);
        let drawn = self.drawn(pane);
        let mut drawn = drawn.borrow_mut();
        drawn.burst_disclosures.insert(id.to_owned(), !expanded);
        drawn.aim = Some(crate::Aim::Row(id.to_owned()));
        cx.notify();
        !expanded
    }

    pub(crate) fn reveal_burst(&self, pane: Pane, seq: u64) {
        let messages = self.fold(pane);
        let runs = runs(self, pane, &messages).into_iter();
        let group = runs.map(|(_, range)| range).find(|range| {
            messages[range.clone()]
                .iter()
                .any(|message| message.seq == seq)
        });
        if let Some(range) = group {
            self.drawn(pane)
                .borrow_mut()
                .burst_disclosures
                .insert(messages[range.start].id.clone(), true);
        }
    }
}
