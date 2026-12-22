//! The line under the messages an embedder that offers no accessories (`accessories.rs`) has one
//! for: asked for the messages drawn, and asked again for all of them when the embedder moves
//! `Given::notes`; one that never moves it keeps none.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::frame::{NOTES, Notes, NotesAsk};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use crate::Conversation;

/// The lines one place's embedder gave at its `given` move, by message id, and the ids asked.
#[derive(Default)]
pub(crate) struct Noted {
    pub(crate) given: u64,
    place: String,
    asked_at: u64,
    lines: BTreeMap<String, String>,
    asked: BTreeSet<String>,
}

impl Conversation {
    pub(crate) fn note_of(&self, id: &str) -> Option<&str> {
        let lines = Some(&self.noted.lines).filter(|_| self.offered.given == 0)?;
        lines.get(id).map(String::as_str)
    }

    pub(crate) fn settle_notes(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        let keeps_notes = self.reads.hears && self.noted.given > 0 && self.offered.given == 0;
        if !keeps_notes {
            return;
        }
        let place = room.id.clone();
        let moved = self.noted.place != place || self.noted.asked_at != self.noted.given;
        if moved {
            self.noted.place = place.clone();
            self.noted.asked_at = self.noted.given;
            self.noted.asked.clear();
        }
        let messages: BTreeSet<String> = (self.panes().into_iter())
            .flat_map(|pane| self.shown(pane))
            .map(|row| row.message_id.clone())
            .filter(|id| !self.noted.asked.contains(id))
            .collect();
        if messages.is_empty() {
            return;
        }
        self.noted.asked.extend(messages.iter().cloned());
        let ask = NotesAsk {
            at: crate::place::address(&place),
            messages: messages.iter().cloned().collect(),
        };
        let asking = FrameAsking {
            kind: NOTES.to_owned(),
            body: conversations_contract::frame::encode(&ask),
        };
        let at = self.noted.given;
        let answer = cx.host().ask::<FrameAsk>(asking);
        cx.land(answer, move |chat, answered, cx| {
            let notes = answered
                .ok()
                .and_then(|body| conversations_contract::frame::decode::<Notes>(&body));
            chat.noted(place, at, messages, notes.unwrap_or_default(), cx)
        })
        .detach();
    }

    fn noted(
        &mut self,
        place: String,
        at: u64,
        asked: BTreeSet<String>,
        notes: Notes,
        cx: &mut Context<Self>,
    ) {
        let current = self.noted.place == place && self.noted.asked_at == at;
        if !current {
            return;
        }
        for id in &asked {
            self.noted.lines.remove(id);
        }
        let given = notes.notes.into_iter().filter(|(id, _)| asked.contains(id));
        self.noted.lines.extend(given);
        cx.notify();
    }
}
