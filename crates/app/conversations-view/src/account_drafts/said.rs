//! The words a draft's row says, whose write each is, and how those of two devices that wrote apart
//! become one.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use view::wire::TextToken;

use super::merged::{Passage, merged};
use crate::composer::Attaching;
use crate::quoting::Quoting;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Words {
    pub(super) text: String,
    pub(super) tokens: Vec<TextToken>,
    #[serde(flatten, with = "crate::quoting::kept")]
    pub(super) quote: Option<Quoting>,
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

#[derive(Default)]
pub(super) struct Stood(BTreeSet<u32>);

impl Said {
    pub(super) fn writes_of(&self, device: &str) -> u64 {
        self.writes.get(device).copied().unwrap_or_default()
    }

    pub(super) fn goes_on(&self, device: &str, words: Words) -> Self {
        let mut writes = self.writes.clone();
        let of_these_words = 1 + u64::from(words.mark());
        *writes.entry(device.to_owned()).or_default() += of_these_words;
        Self { words, writes }
    }
}

impl Stood {
    pub(super) fn takes(&mut self, words: &Words) {
        self.0.insert(words.mark());
    }

    pub(super) fn holds(&self, words: &Words) -> bool {
        self.0.contains(&words.mark())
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

    fn mark(&self) -> u32 {
        let said = serde_json::to_vec(self).unwrap_or_default();
        let digest: [u8; 32] = Sha256::digest(said).into();
        let [a, b, c, d, ..] = digest;
        u32::from_be_bytes([a, b, c, d])
    }

    fn passage(&self) -> Passage {
        Passage {
            text: self.text.clone(),
            tokens: self.tokens.clone(),
        }
    }

    pub(super) fn merged(base: &Self, account: Self, here: Self) -> Self {
        let is_one_message = account.message_id == here.message_id;
        let message_id = account.message_id.clone().filter(|_| is_one_message);
        let mut filed = Vec::new();
        if is_one_message {
            filed = [account.filed.clone(), here.filed.clone()].concat();
            filed.sort();
            filed.dedup();
        }
        let of_the_message = |words: Self| Self {
            message_id,
            filed,
            ..words
        };
        if account.is_empty() {
            return of_the_message(here).alone();
        }
        if here.is_empty() {
            return of_the_message(account).alone();
        }
        let whole = merged(&base.passage(), &account.passage(), &here.passage());
        let quote = match (account.quote == base.quote, here.quote == base.quote) {
            (_, true) => account.quote,
            (true, false) => here.quote,
            (false, false) => account.quote.or(here.quote),
        };
        let to_channel = match here.to_channel == base.to_channel {
            true => account.to_channel,
            false => here.to_channel,
        };
        let files = files_of(&base.files, account.files, here.files);
        let words = Self {
            text: whole.text,
            tokens: whole.tokens,
            quote,
            to_channel,
            files,
            ..Self::default()
        };
        of_the_message(words).alone()
    }
}

fn files_of(base: &[Attaching], account: Vec<Attaching>, here: Vec<Attaching>) -> Vec<Attaching> {
    let is_in = |files: &[Attaching], file: &Attaching| {
        let mut files = files.iter();
        files.any(|kept| kept.upload == file.upload)
    };
    let is_kept = |file: &Attaching, other: &[Attaching]| is_in(other, file) | !is_in(base, file);
    let added = here.iter().filter(|file| !is_in(&account, file));
    let added: Vec<Attaching> = added.filter(|file| !is_in(base, file)).cloned().collect();
    let stay = account.into_iter().filter(|file| is_kept(file, &here));
    stay.chain(added).collect()
}

#[cfg(test)]
mod tests;
