//! The words a draft's row says, and how those of two devices that wrote apart become one.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::wire::{TextRange, TextToken};

use crate::composer::Attaching;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Words {
    pub(super) text: String,
    pub(super) tokens: Vec<TextToken>,
    pub(super) quote: Option<String>,
    pub(super) to_channel: bool,
    pub(super) message_id: Option<String>,
    pub(super) filed: Vec<String>,
    pub(super) files: Vec<Attaching>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Said {
    pub(super) words: Words,
    writes: BTreeMap<String, u64>,
}

impl Said {
    pub(super) fn writes_of(&self, device: &str) -> u64 {
        self.writes.get(device).copied().unwrap_or_default()
    }

    pub(super) fn goes_on(&self, device: &str, words: Words) -> Self {
        let mut writes = self.writes.clone();
        *writes.entry(device.to_owned()).or_default() += 1;
        Self { words, writes }
    }
}

impl Words {
    pub(super) fn is_empty(&self) -> bool {
        self.text.is_empty() & self.quote.is_none() & self.files.is_empty()
    }

    pub(super) fn alone(self) -> Self {
        if self.is_empty() {
            return Self::default();
        }
        if self.files.is_empty() {
            return Self {
                message_id: None,
                filed: Vec::new(),
                ..self
            };
        }
        self
    }

    pub(super) fn joined_with(self, here: Self) -> Self {
        if here.is_empty() {
            return self;
        }
        let is_one_message = self.message_id == here.message_id;
        let message_id = self.message_id.filter(|_| is_one_message);
        let mut filed = Vec::new();
        if is_one_message {
            filed = self.filed;
            filed.extend(here.filed);
            filed.sort();
            filed.dedup();
        }
        let (text, tokens) = if self.text.contains(&here.text) {
            (self.text, self.tokens)
        } else if here.text.contains(&self.text) {
            (here.text, here.tokens)
        } else {
            let before = format!("{}\n\n", self.text);
            let by = before.len() as u32;
            let mut tokens = self.tokens;
            tokens.extend(here.tokens.into_iter().map(|token| TextToken {
                range: TextRange {
                    start: token.range.start + by,
                    end: token.range.end + by,
                },
                ..token
            }));
            (before + &here.text, tokens)
        };
        let mut files = self.files;
        for file in here.files {
            if !files.iter().any(|kept| kept.upload == file.upload) {
                files.push(file);
            }
        }
        Self {
            text,
            tokens,
            quote: self.quote.or(here.quote),
            to_channel: self.to_channel | here.to_channel,
            message_id,
            filed,
            files,
        }
        .alone()
    }
}

#[cfg(test)]
mod tests;
