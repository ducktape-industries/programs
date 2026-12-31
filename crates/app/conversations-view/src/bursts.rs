//! Consecutive posts from one program can share a line. News the room asked to hear, messages
//! from people and agents, and rows the embedder supplies always stand on their own.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Range, RangeInclusive};
use std::rc::Rc;

use conversations_contract::Block;
use view::prelude::*;

use crate::hosted::stands_between;
use crate::message::{ChatMessage, unread_seq};
use crate::{Closing, Conversation, Pane};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Burst {
    pub(crate) id: String,
    pub(crate) program: String,
    pub(crate) failures: usize,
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
    pub(crate) original_indices: Vec<usize>,
    pub(crate) closing: Rc<[Closing]>,
}

fn runs(chat: &Conversation, pane: Pane, messages: &[ChatMessage]) -> Vec<Range<usize>> {
    let filtered = pane == Pane::Timeline && chat.filtered().is_some();
    if filtered {
        return Vec::new();
    }
    let names = chat.names();
    let tells_words_alone = chat.said_alone && pane == Pane::Timeline;
    let folds = |message: &ChatMessage| {
        let holds_a_thread = tells_words_alone && message.reply_count > 0;
        let available = !message.deleted && !message.pending && !holds_a_thread;
        available && !message.is_heard && names.program(&message.from).is_some()
    };
    let unread = unread_seq(messages, chat.read_to(pane).as_ref());
    let hosted = chat.hosted_among(pane, messages);
    let mut runs = Vec::new();
    let mut at = 0;
    while at < messages.len() {
        let first = &messages[at];
        if !folds(first) {
            at += 1;
            continue;
        }
        let joins = |end: &usize| {
            let (above, next) = (&messages[end - 1], &messages[*end]);
            folds(next)
                && next.from == first.from
                && next.thread == first.thread
                && !next.opens_day
                && unread != Some(next.seq)
                && next.begins.is_none()
                && !stands_between(hosted, above.time, next.time)
        };
        let joined = (at + 1..messages.len()).take_while(joins).count();
        let end = at + 1 + joined;
        if joined > 0 {
            runs.push(at..end);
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
        let say_their_author = self.first_under_a_hosted_row(pane, &messages);
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let room = self.room_id();
        let mut groups = BTreeMap::new();
        let mut original_indices = Vec::new();
        let mut at = 0;
        for range in runs {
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
            groups.insert(
                first.id.clone(),
                Burst {
                    id: first.id.clone(),
                    program: first.author.clone(),
                    failures,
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
