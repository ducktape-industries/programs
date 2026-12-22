//! What the embedder draws beside a message, in the slots this view places (in a linked chat room,
//! where each of the reader's posts got to). Asked in batches for the rows held: a batch starts when
//! the place opens or `Given::accessories` moves, and a press is told back with its batch.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::frame::{
    ACCESSORIES, ACCESSORY_ACT, Accessories, AccessoriesAsk, Accessory, AccessoryAct, Slot,
};
use view::methods::{FrameAsk, FrameAsking, FrameTell};
use view::prelude::*;

use crate::{Conversation, Pane};

const SLOTS: [Slot; 3] = [Slot::Byline, Slot::Gutter, Slot::Under];

/// An accessory as its batch answered it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) batch: u64,
    pub(crate) accessory: Accessory,
}

/// The accessories the open place's embedder gave, by message id, and the batch asking them now.
#[derive(Default)]
pub(crate) struct Offered {
    pub(crate) given: u64,
    place: String,
    asked_at: u64,
    batch: u64,
    held: BTreeMap<String, Vec<Held>>,
    asked: BTreeSet<String>,
}

impl Offered {
    fn forget(&mut self) {
        if self.place.is_empty() {
            return;
        }
        self.place.clear();
        self.held.clear();
        self.asked.clear();
        self.batch += 1;
    }
}

impl Conversation {
    pub(crate) fn accessories_of(&self, id: &str) -> &[Held] {
        self.offered.held.get(id).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn accessory_in(&self, id: &str, slot: Slot) -> Option<&Held> {
        let mut held = self.accessories_of(id).iter();
        held.find(|held| held.accessory.slot == slot)
    }

    pub(crate) fn settle_accessories(&mut self, cx: &mut Context<Self>) {
        let offers = self.reads.hears && self.offered.given > 0;
        let open = self.room.as_ref().map(|room| room.id.clone());
        let Some(place) = open.filter(|_| offers) else {
            self.offered.forget();
            return;
        };
        let reopened = self.offered.place != place;
        let moved = reopened || self.offered.asked_at != self.offered.given;
        if reopened {
            self.offered.place = place.clone();
            self.offered.held.clear();
        }
        if moved {
            self.offered.batch += 1;
            self.offered.asked_at = self.offered.given;
            self.offered.asked.clear();
        }
        let messages: BTreeSet<String> = (self.panes().into_iter())
            .flat_map(|pane| self.shown(pane))
            .map(|row| row.message_id.clone())
            .filter(|id| !self.offered.asked.contains(id))
            .collect();
        let nothing_to_ask = messages.is_empty() && !moved;
        if nothing_to_ask {
            return;
        }
        self.offered.asked.extend(messages.iter().cloned());
        let batch = self.offered.batch;
        let ask = AccessoriesAsk {
            at: crate::place::address(&place),
            batch,
            slots: SLOTS.to_vec(),
            messages: messages.iter().cloned().collect(),
        };
        let asking = FrameAsking {
            kind: ACCESSORIES.to_owned(),
            body: conversations_contract::frame::encode(&ask),
        };
        let answer = cx.host().ask::<FrameAsk>(asking);
        cx.land(answer, move |chat, answered, cx| {
            let given = answered
                .ok()
                .and_then(|body| conversations_contract::frame::decode::<Accessories>(&body));
            chat.accessories_given(batch, messages, given.unwrap_or_default(), cx)
        })
        .detach();
    }

    fn accessories_given(
        &mut self,
        batch: u64,
        asked: BTreeSet<String>,
        given: Accessories,
        cx: &mut Context<Self>,
    ) {
        if self.offered.batch != batch {
            return;
        }
        for id in &asked {
            self.offered.held.remove(id);
        }
        for accessory in given.items {
            let was_asked = asked.contains(&accessory.message);
            let slot_taken = self
                .accessory_in(&accessory.message, accessory.slot)
                .is_some();
            let takes = was_asked && !slot_taken;
            if takes {
                let held = self
                    .offered
                    .held
                    .entry(accessory.message.clone())
                    .or_default();
                held.push(Held { batch, accessory });
            }
        }
        cx.notify();
    }

    pub(crate) fn act_accessory(&self, pane: Pane, seq: u64, slot: Slot, cx: &mut Context<Self>) {
        let Some(place) = self.room.as_ref().map(|room| room.id.clone()) else {
            return;
        };
        let shown = self.shown(pane).find(|row| row.seq == seq);
        let Some(message) = shown.map(|row| row.message_id.clone()) else {
            return;
        };
        let Some(held) = self.accessory_in(&message, slot) else {
            return;
        };
        let Some(action) = held.accessory.action.clone() else {
            return;
        };
        let act = AccessoryAct {
            at: crate::place::address(&place),
            batch: held.batch,
            message,
            action,
        };
        let asking = FrameAsking {
            kind: ACCESSORY_ACT.to_owned(),
            body: conversations_contract::frame::encode(&act),
        };
        cx.host().notify::<FrameTell>(asking);
    }
}
