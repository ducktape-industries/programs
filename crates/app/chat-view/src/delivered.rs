//! What chat draws beside a post it sent on to a linked network, in the slots conversations-view
//! places (`conversations_contract::frame::Accessory`): a mark while it is on its way, the mark and the
//! network's name once it was taken there, a line under a refused post, and what a press opens.
use std::collections::{BTreeMap, BTreeSet};

use chat_contract::LinkId;
use conversations_contract::frame::{Accessory, Piece, Slot, Tone};

use crate::queries::Deliveries;
use crate::words;

pub(crate) const DETAIL: &str = "delivery.detail";

/// What chat read of one post it sent on: what became of it, and the network its link goes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) delivery: chat_contract::PeerDelivery,
    pub(crate) over: Option<String>,
}

/// What chat read of the open room's deliveries, each screen's batch, and the details left open.
#[derive(Default)]
pub(crate) struct SentOn {
    room: Option<u64>,
    thread: Option<(u64, u64)>,
    details_open: BTreeSet<String>,
    written: u64,
    read: BTreeMap<String, Option<Outcome>>,
    named: BTreeMap<LinkId, String>,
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

    pub(crate) fn named(&self) -> BTreeSet<LinkId> {
        self.named.keys().copied().collect()
    }

    pub(crate) fn learn(&mut self, written: u64, asked: &[String], read: Deliveries) {
        if self.written != written {
            return;
        }
        self.named.extend(read.named);
        let links: BTreeMap<String, LinkId> = read.over.into_iter().collect();
        for message in asked {
            self.read.insert(message.clone(), None);
        }
        for (message, delivery) in read.told {
            let link = links.get(&message);
            let over = link.and_then(|link| self.named.get(link)).cloned();
            self.read.insert(message, Some(Outcome { delivery, over }));
        }
    }

    pub(crate) fn told(&self, messages: &[String]) -> Vec<(String, Outcome)> {
        let told = messages.iter().filter_map(|message| {
            let outcome = self.read.get(message)?.as_ref()?;
            Some((message.clone(), outcome.clone()))
        });
        told.collect()
    }
}

pub(crate) fn accessories(
    message: &str,
    outcome: &Outcome,
    detail_open: bool,
    slots: &[Slot],
) -> Vec<Accessory> {
    let offered = match (&outcome.delivery, &outcome.over) {
        (chat_contract::PeerDelivery::Owed, _) => {
            let mark = words::OWED_MARK.to_owned();
            marked(
                message,
                [mark.clone(), mark],
                words::OWED.to_owned(),
                detail_open,
            )
        }
        (chat_contract::PeerDelivery::Delivered, Some(network)) => {
            let beside = [words::sent_on_to(network), words::SENT_ON_MARK.to_owned()];
            marked(message, beside, words::taken_by(network), detail_open)
        }
        (chat_contract::PeerDelivery::Delivered, None) => {
            let mark = words::SENT_ON_MARK.to_owned();
            marked(
                message,
                [mark.clone(), mark],
                words::SENT_ON.to_owned(),
                detail_open,
            )
        }
        (chat_contract::PeerDelivery::Refused(refusal), _) => {
            vec![refused(message, refusal.sentence.to_string(), detail_open)]
        }
    };
    let placed = offered.into_iter();
    placed
        .filter(|accessory| slots.contains(&accessory.slot))
        .collect()
}

fn marked(
    message: &str,
    beside: [String; 2],
    meaning: String,
    detail_open: bool,
) -> Vec<Accessory> {
    let slots = [Slot::Byline, Slot::Gutter].into_iter();
    let beside = slots.zip(beside).map(|(slot, mark)| Accessory {
        message: message.to_owned(),
        slot,
        pieces: vec![Piece::Text(mark)],
        hint: meaning.clone(),
        action: Some(DETAIL.to_owned()),
    });
    let under = detail_open.then(|| Accessory {
        message: message.to_owned(),
        slot: Slot::Under,
        pieces: vec![Piece::Text(meaning.clone())],
        hint: String::new(),
        action: Some(DETAIL.to_owned()),
    });
    beside.chain(under).collect()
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
