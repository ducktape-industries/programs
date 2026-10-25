//! Consecutive program messages as reversible, view-local groups.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use chat::Block;
use view::prelude::*;

use crate::message::{ChatMessage, new_day, unread_seq};
use crate::{Chat, Pane};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Burst {
    pub(crate) id: String,
    pub(crate) program: String,
    pub(crate) count: usize,
    pub(crate) expanded: bool,
    pub(crate) results: Vec<ChatMessage>,
}

pub(crate) struct Projection {
    pub(crate) messages: Rc<[ChatMessage]>,
    pub(crate) groups: BTreeMap<String, Burst>,
    pub(crate) original_indices: Vec<usize>,
}

fn ranges(chat: &Chat, pane: Pane, messages: &[ChatMessage]) -> Vec<Range<usize>> {
    let names = chat.names.ready();
    let program = |message: &ChatMessage| {
        let available = !message.deleted && !message.pending;
        available.then(|| names?.program(&message.from)).flatten()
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

fn results(messages: &[ChatMessage]) -> Vec<ChatMessage> {
    let mut latest = BTreeMap::new();
    let mut retained = Vec::new();
    let mut latest_untyped = None;
    for message in messages {
        let notice = match message.blocks.as_slice() {
            [Block::Notice(notice), ..] => Some(notice),
            _ => None,
        };
        match notice {
            Some(notice) if notice.status != chat::message::Status::Failed => {
                latest.insert((notice.kind.clone(), notice.group.clone()), message.clone());
            }
            Some(_) => retained.push(message.clone()),
            None => latest_untyped = Some(message.clone()),
        }
    }
    retained.extend(latest_untyped);
    retained.extend(latest.into_values());
    retained.sort_by_key(|message| message.seq);
    retained
}

impl Chat {
    pub(crate) fn burst_projection(&self, pane: Pane) -> Projection {
        let messages = self.messages(pane);
        let ranges = ranges(self, pane, &messages);
        let drawn = self.drawn(pane).borrow();
        let mut groups = BTreeMap::new();
        let mut original_indices = Vec::new();
        let mut at = 0;
        for range in ranges {
            original_indices.extend(at..range.start);
            let first = &messages[range.start];
            let targeted = messages[range.clone()].iter().any(|message| {
                self.message_focused(pane, message.seq) || self.find_current() == Some(message.seq)
            });
            let expanded = drawn
                .burst_disclosures
                .get(&first.id)
                .copied()
                .unwrap_or(targeted);
            groups.insert(
                first.id.clone(),
                Burst {
                    id: first.id.clone(),
                    program: first.author.clone(),
                    count: range.len(),
                    expanded,
                    results: results(&messages[range.clone()]),
                },
            );
            original_indices.push(range.start);
            if expanded {
                original_indices.extend(range.start + 1..range.end);
            }
            at = range.end;
        }
        original_indices.extend(at..messages.len());
        let messages = match groups.is_empty() {
            true => messages,
            false => original_indices
                .iter()
                .map(|&at| messages[at].clone())
                .collect::<Vec<_>>()
                .into(),
        };
        Projection {
            messages,
            groups,
            original_indices,
        }
    }

    pub(crate) fn toggle_burst(&mut self, pane: Pane, id: &str, cx: &mut Context<Self>) {
        self.let_go();
        let cursor = self.cursor_mut(pane);
        cursor.id = Some(id.to_owned());
        cursor.cell = 0;
        let expanded = self
            .burst_projection(pane)
            .groups
            .get(id)
            .is_some_and(|burst| burst.expanded);
        let mut drawn = self.drawn(pane).borrow_mut();
        drawn.burst_disclosures.insert(id.to_owned(), !expanded);
        drawn.reveal = Some(self.key_of(id));
        cx.notify();
    }

    pub(crate) fn reveal_burst(&self, pane: Pane, seq: u64) {
        let messages = self.messages(pane);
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
