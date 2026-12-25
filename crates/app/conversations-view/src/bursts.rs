//! Consecutive program messages as reversible, view-local groups.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use conversations_contract::Block;
use view::prelude::*;

use crate::message::{ChatMessage, new_day, unread_seq};
use crate::{Closing, Conversation, Pane};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Burst {
    pub(crate) id: String,
    pub(crate) program: String,
    pub(crate) count: usize,
    pub(crate) newest: u64,
    pub(crate) expanded: bool,
    pub(crate) failures: usize,
}

pub(crate) struct Projected {
    source: Rc<[ChatMessage]>,
    groups: BTreeMap<String, Burst>,
    messages: Rc<[ChatMessage]>,
}

pub(crate) struct Projection {
    pub(crate) messages: Rc<[ChatMessage]>,
    pub(crate) groups: BTreeMap<String, Burst>,
    pub(crate) original_indices: Vec<usize>,
    pub(crate) closing: Rc<[Closing]>,
}

fn ranges(chat: &Conversation, pane: Pane, messages: &[ChatMessage]) -> Vec<Range<usize>> {
    let names = chat.names();
    let program = |message: &ChatMessage| {
        let available = !message.deleted && !message.pending;
        available.then(|| names.program(&message.from)).flatten()
    };
    let boundary = (pane == Pane::Timeline).then_some(chat.reads.boundary);
    let unread = unread_seq(messages, boundary);
    let filtered = pane == Pane::Timeline && chat.filtered().is_some();
    if filtered {
        return Vec::new();
    }
    let mut groups = Vec::new();
    let mut at = 0;
    while at < messages.len() {
        let Some(author) = program(&messages[at]) else {
            at += 1;
            continue;
        };
        let mut end = at + 1;
        while let Some(next) = messages.get(end) {
            let joins = program(next) == Some(author)
                && next.from == messages[at].from
                && next.thread == messages[at].thread
                && unread != Some(next.seq)
                && !next.starts_again
                && new_day(messages, end, chat.today).is_none();
            if !joins {
                break;
            }
            end += 1;
        }
        if end > at + 1 {
            groups.push(at..end);
        }
        at = end;
    }
    groups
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
    pub(crate) fn burst_projection(&self, pane: Pane) -> Projection {
        let messages = self.messages(pane);
        let ranges = ranges(self, pane, &messages);
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let mut groups = BTreeMap::new();
        let mut original_indices = Vec::new();
        let mut at = 0;
        for range in ranges {
            original_indices.extend(at..range.start);
            let first = &messages[range.start];
            let targeted = messages[range.clone()].iter().any(|message| {
                self.message_focused(pane, message.seq) || self.find_current() == Some(message.seq)
            });
            let failures = failures(&messages[range.clone()]);
            let expanded = drawn
                .burst_disclosures
                .get(&first.id)
                .copied()
                .unwrap_or(targeted || failures > 0);
            groups.insert(
                first.id.clone(),
                Burst {
                    id: first.id.clone(),
                    program: first.author.clone(),
                    count: range.len(),
                    newest: messages[range.end - 1].seq,
                    expanded,
                    failures,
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
        let messages = match groups.is_empty() {
            true => messages,
            false => self.projected(pane, messages, &groups, &original_indices),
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
        original_indices: &[usize],
    ) -> Rc<[ChatMessage]> {
        let drawn = self.drawn(pane);
        let mut drawn = drawn.borrow_mut();
        let kept = drawn
            .projected
            .as_ref()
            .filter(|kept| Rc::ptr_eq(&kept.source, &source) && kept.groups == *groups)
            .map(|kept| kept.messages.clone());
        if let Some(messages) = kept {
            return messages;
        }
        let messages: Rc<[ChatMessage]> = original_indices
            .iter()
            .map(|&at| source[at].clone())
            .collect::<Vec<_>>()
            .into();
        drawn.projected = Some(Projected {
            source,
            groups: groups.clone(),
            messages: messages.clone(),
        });
        messages
    }

    pub(crate) fn toggle_burst(&mut self, pane: Pane, id: &str, cx: &mut Context<Self>) {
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
    }

    pub(crate) fn reveal_burst(&self, pane: Pane, seq: u64) {
        let messages = self.fold(pane);
        let group = ranges(self, pane, &messages).into_iter().find(|range| {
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
