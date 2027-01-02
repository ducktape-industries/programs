//! An answer while it forms, beside the ask that wants it: which of its events the asker needs before
//! its end, and who may hear its words as they come. Then those words as a stream carries them, a
//! line of JSON for each event, as a speaker writes them and a listener reads them back.
use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::{Block, Event};

/// The header of an ask that holds a [`Forming`] as JSON. It is for who answers the ask, and never
/// goes on to a provider.
pub const HEADER: &str = "x-harness-forming";

/// An ask without the header, or with one that does not read, wants every event as it comes and lets
/// nobody hear them meanwhile.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Forming {
    pub lands: Lands,
    pub hears: Hears,
}

/// Which events are answered before the answer ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lands {
    /// The ones the asker acts on: what came up to the end of each call of a tool, neighbouring
    /// deltas joined. The last reply comes with the answer's end, and stands for all before it.
    /// Still an asker reads pieces too: they come where the answerer can't say the words to those
    /// `hears` names, or doesn't know this word.
    Whole,
    #[default]
    #[serde(other)]
    Pieces,
}

/// Who may hear an answer's words before it lands: accounts, by their numbers, or any account.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hears {
    #[default]
    Nobody,
    Everyone,
    Accounts(Vec<u64>),
}

impl Hears {
    pub fn admits(&self, account: u64) -> bool {
        match self {
            Hears::Nobody => false,
            Hears::Everyone => true,
            Hears::Accounts(accounts) => accounts.contains(&account),
        }
    }
}

impl Forming {
    pub fn of(headers: &[(String, String)]) -> Forming {
        let named = |(name, _): &&(String, String)| name.eq_ignore_ascii_case(HEADER);
        let value = headers.iter().find(named).map(|(_, value)| value);
        value
            .and_then(|value| serde_json::from_str(value).ok())
            .unwrap_or_default()
    }

    pub fn header(&self) -> (String, String) {
        let value = serde_json::to_string(self).expect("what an ask says of its answer is JSON");
        (HEADER.to_owned(), value)
    }
}

/// What of an event is heard before it lands: its words and inputs, each block opened empty and then
/// grown. What a provider seals or cites for itself is left out, and an end is the answer's own to tell.
pub fn spoken(event: &Event) -> Vec<Event> {
    match event {
        Event::Block { index, block } => {
            let (block, text) = emptied(block.clone());
            let index = *index;
            let grown = (!text.is_empty()).then_some(Event::Delta { index, text });
            [Event::Block { index, block }]
                .into_iter()
                .chain(grown)
                .collect()
        }
        Event::Delta { .. } | Event::End { .. } => vec![event.clone()],
        Event::Reply(_)
        | Event::Failed(_)
        | Event::Over(_)
        | Event::Had { .. }
        | Event::UnderWay { .. }
        | Event::Unknown => Vec::new(),
    }
}

fn emptied(block: Block) -> (Block, String) {
    let text = String::new();
    match block {
        Block::Text { text: said, .. } => {
            let citations = Vec::new();
            (Block::Text { text, citations }, said)
        }
        Block::Reasoning { text: said, .. } => (Block::Reasoning { text, sealed: None }, said),
        Block::Summary { text: said, .. } => (Block::Summary { text, sealed: None }, said),
        Block::ToolUse { id, name, input } => {
            let block = Block::ToolUse {
                id,
                name,
                input: text,
            };
            (block, input)
        }
        Block::ServerToolUse { id, name, input } => {
            let block = Block::ServerToolUse {
                id,
                name,
                input: text,
            };
            (block, input)
        }
        Block::Redacted { .. } => (Block::Redacted { sealed: text }, String::new()),
        Block::ServerToolResult { .. } => (Block::ServerToolResult { sealed: text }, String::new()),
        Block::Image { .. } => (Block::Unknown, String::new()),
        block @ (Block::Kept { .. } | Block::Undrawn { .. } | Block::Unknown) => {
            (block, String::new())
        }
    }
}

/// Adds an event to the ones before it, joined to the last where both grow the same block.
pub fn joined(events: &mut VecDeque<Event>, event: Event) {
    match (events.back_mut(), event) {
        (
            Some(Event::Delta {
                index: grown,
                text: so_far,
            }),
            Event::Delta { index, text },
        ) if *grown == index => so_far.push_str(&text),
        (_, event) => events.push_back(event),
    }
}

pub fn line(event: &Event) -> Vec<u8> {
    let mut line = serde_json::to_vec(event).expect("an event is JSON");
    line.push(b'\n');
    line
}

/// Reads events back off a stream's bytes, cut anywhere. A line this build does not read is an event
/// it does not know.
#[derive(Clone, Debug, Default)]
pub struct Lines {
    begun: Vec<u8>,
}

impl Lines {
    pub fn read(&mut self, bytes: &[u8]) -> Vec<Event> {
        self.begun.extend_from_slice(bytes);
        let ended = self.begun.iter().rposition(|byte| *byte == b'\n');
        let rest = self.begun.split_off(ended.map_or(0, |at| at + 1));
        let whole = std::mem::replace(&mut self.begun, rest);
        let lines = whole.split(|byte| *byte == b'\n');
        lines
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).unwrap_or(Event::Unknown))
            .collect()
    }
}
