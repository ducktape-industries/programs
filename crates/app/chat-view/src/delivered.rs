//! What chat draws beside a post it sent on to a linked network, in the slots conversations-view
//! places (`conversations::frame::Accessory`): a mark while it is on its way and once it was taken
//! there, a line under a refused post, and under either the detail a press opens.
use std::collections::{BTreeMap, BTreeSet};

use conversations::frame::{Accessory, Piece, Slot, Tone};

use crate::words;

pub(crate) const DETAIL: &str = "delivery.detail";

/// What chat read of the open room's deliveries, each screen's batch, and the details left open.
#[derive(Default)]
pub(crate) struct SentOn {
    room: Option<u64>,
    thread: Option<(u64, u64)>,
    details_open: BTreeSet<String>,
    written: u64,
    read: BTreeMap<String, Option<chat::PeerDelivery>>,
}

impl SentOn {
    pub(crate) fn asked(&mut self, thread: Option<u64>, batch: u64) {
        match thread {
            None => self.room = Some(batch),
            Some(root) => self.thread = Some((root, batch)),
        }
    }

    pub(crate) fn shows(&self, thread: Option<u64>, batch: u64) -> bool {
        match thread {
            None => self.room == Some(batch),
            Some(root) => self.thread == Some((root, batch)),
        }
    }

    pub(crate) fn detail_open(&self, message: &str) -> bool {
        self.details_open.contains(message)
    }

    pub(crate) fn toggle_detail(&mut self, message: String) {
        let was_open = self.details_open.remove(&message);
        if !was_open {
            self.details_open.insert(message);
        }
    }

    pub(crate) fn written(&self) -> u64 {
        self.written
    }

    pub(crate) fn written_again(&mut self) {
        self.written += 1;
        self.read.clear();
    }

    pub(crate) fn unlinked(&mut self) {
        self.written_again();
        self.room = None;
        self.thread = None;
        self.details_open.clear();
    }

    pub(crate) fn unread(&self, messages: &[String]) -> Vec<String> {
        let unread = (messages.iter()).filter(|message| !self.read.contains_key(*message));
        unread.cloned().collect()
    }

    pub(crate) fn learn(
        &mut self,
        written: u64,
        asked: &[String],
        told: Vec<(String, chat::PeerDelivery)>,
    ) {
        if self.written != written {
            return;
        }
        for message in asked {
            self.read.insert(message.clone(), None);
        }
        for (message, delivery) in told {
            self.read.insert(message, Some(delivery));
        }
    }

    pub(crate) fn told(&self, messages: &[String]) -> Vec<(String, chat::PeerDelivery)> {
        let told = messages.iter().filter_map(|message| {
            let delivery = self.read.get(message)?.as_ref()?;
            Some((message.clone(), delivery.clone()))
        });
        told.collect()
    }
}

pub(crate) fn accessories(
    message: &str,
    delivery: &chat::PeerDelivery,
    detail_open: bool,
    slots: &[Slot],
) -> Vec<Accessory> {
    let (mark, meaning) = match delivery {
        chat::PeerDelivery::Owed => (words::OWED_MARK, words::OWED),
        chat::PeerDelivery::Delivered => (words::SENT_ON_MARK, words::SENT_ON),
        chat::PeerDelivery::Refused(refusal) => {
            let line = refused(message, refusal.sentence.to_string(), detail_open);
            return placed(vec![line], slots);
        }
    };
    placed(marked(message, mark, meaning, detail_open), slots)
}

fn placed(offered: Vec<Accessory>, slots: &[Slot]) -> Vec<Accessory> {
    let placed = offered.into_iter();
    placed
        .filter(|accessory| slots.contains(&accessory.slot))
        .collect()
}

fn marked(message: &str, mark: &str, meaning: &str, detail_open: bool) -> Vec<Accessory> {
    let beside = [Slot::Byline, Slot::Gutter].map(|slot| Accessory {
        message: message.to_owned(),
        slot,
        pieces: vec![Piece::Text(mark.to_owned())],
        hint: meaning.to_owned(),
        action: Some(DETAIL.to_owned()),
    });
    let under = detail_open.then(|| Accessory {
        message: message.to_owned(),
        slot: Slot::Under,
        pieces: vec![Piece::Text(meaning.to_owned())],
        hint: String::new(),
        action: Some(DETAIL.to_owned()),
    });
    beside.into_iter().chain(under).collect()
}

fn refused(message: &str, sentence: String, detail_open: bool) -> Accessory {
    let state = Piece::State {
        text: words::NOT_DELIVERED.to_owned(),
        tone: Tone::Warning,
    };
    let pieces = match detail_open {
        true => vec![
            state,
            Piece::Text(sentence),
            Piece::Text(words::HIDE_REASON.to_owned()),
        ],
        false => vec![state, Piece::Text(words::SHOW_REASON.to_owned())],
    };
    Accessory {
        message: message.to_owned(),
        slot: Slot::Under,
        pieces,
        hint: words::NOT_DELIVERED_HINT.to_owned(),
        action: Some(DETAIL.to_owned()),
    }
}
