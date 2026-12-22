//! What chat draws beside a post it sent on to a linked network, in the slots conversations-view
//! places (`conversations_contract::frame::Accessory`): a mark while it is on its way, the mark and the
//! network's name once it was taken there, a line under a refused post, and what a press opens.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::frame::{Accessory, Piece, Slot, Tone};
use view::prelude::*;

use crate::{Chat, words};

pub(crate) const DETAIL: &str = "delivery.detail";

/// What chat read of one post it sent on: what became of it, and the network its link goes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) delivery: chat_contract::PeerDelivery,
    pub(crate) over: Option<String>,
}

/// Which ask of which screen named a batch of messages: the room's or a thread's, by its kind.
pub(crate) type Screen = (Option<u64>, &'static str);

type Told = Vec<(String, Outcome)>;

type Answered = Box<dyn FnOnce(&Chat, Told) -> Vec<u8>>;

/// An ask of the frame for messages whose deliveries are being read.
pub(crate) struct Waiting {
    pub(crate) ask: u64,
    pub(crate) messages: Vec<String>,
    pub(crate) answered: Answered,
}

impl Waiting {
    pub(crate) fn answer(self, chat: &Chat, told: Told, cx: &mut Context<Chat>) {
        let body = (self.answered)(chat, told);
        crate::frame::answer(cx.host(), self.ask, body, cx);
    }
}

/// What chat read of the open room's deliveries, each screen's batch, and the details left open.
#[derive(Default)]
pub(crate) struct SentOn {
    room: Option<u64>,
    thread: Option<(u64, u64)>,
    details_open: BTreeSet<String>,
    screens: BTreeMap<Screen, Vec<String>>,
    read: BTreeMap<String, Option<Outcome>>,
    waiting: Vec<Waiting>,
    following: Option<Task<()>>,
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

    pub(crate) fn waiting(self) -> Vec<Waiting> {
        self.waiting
    }

    pub(crate) fn shown(&mut self, screen: Screen, messages: &[String]) -> bool {
        self.screens.insert(screen, messages.to_vec());
        messages
            .iter()
            .all(|message| self.read.contains_key(message))
    }

    fn followed(&self) -> Vec<String> {
        let messages: BTreeSet<&String> = self.screens.values().flatten().collect();
        messages.into_iter().cloned().collect()
    }

    pub(crate) fn learn(&mut self, asked: &[String], mut read: BTreeMap<String, Outcome>) -> bool {
        let learned: BTreeMap<String, Option<Outcome>> = (asked.iter())
            .map(|message| (message.clone(), read.remove(message)))
            .collect();
        let moved = (learned.iter())
            .any(|(message, told)| self.read.get(message).is_some_and(|before| before != told));
        self.read = learned;
        moved
    }

    pub(crate) fn told(&self, messages: &[String]) -> Told {
        let told = messages.iter().filter_map(|message| {
            let outcome = self.read.get(message)?.as_ref()?;
            Some((message.clone(), outcome.clone()))
        });
        told.collect()
    }
}

impl Chat {
    pub(crate) fn await_deliveries(&mut self, waiting: Waiting, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        room.sent_on.waiting.push(waiting);
        let (id, messages) = (room.id.clone(), room.sent_on.followed());
        let (place, asked) = (id.clone(), messages.clone());
        let following = cx.keep(
            move |_, reading| {
                crate::queries::deliveries(reading.host(), id.clone(), messages.clone())
            },
            move |chat, read, cx| chat.deliveries_landed(&place, &asked, read, cx),
        );
        if let Some(room) = &mut self.room {
            room.sent_on.following = Some(following);
        }
    }

    fn deliveries_landed(
        &mut self,
        id: &str,
        asked: &[String],
        read: Result<BTreeMap<String, Outcome>, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        let read = read.unwrap_or_else(|refusal| {
            cx.log_refused("the deliveries", &refusal);
            BTreeMap::new()
        });
        let moved = room.sent_on.learn(asked, read);
        let waiting: Vec<(Waiting, Told)> = std::mem::take(&mut room.sent_on.waiting)
            .into_iter()
            .map(|waiting| {
                let told = room.sent_on.told(&waiting.messages);
                (waiting, told)
            })
            .collect();
        for (waiting, told) in waiting {
            waiting.answer(self, told, cx);
        }
        if moved {
            self.deliveries_moved(cx);
        }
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
