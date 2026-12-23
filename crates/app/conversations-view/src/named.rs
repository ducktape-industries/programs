//! The rooms its embedder names (chat's rooms): asked again when the embedder moves `Given::rooms`
//! and when a person starts a `#`, offered after that `#` and linked where a message's `#word` is
//! one room's name alone; an embedder that never moves it names none.
use conversations_contract::frame::{NamedRooms, ROOMS, RoomsAsk};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use crate::Conversation;
use crate::composer::MentionChoice;

/// The rooms the embedder named at its `given` move.
#[derive(Default)]
pub(crate) struct Named {
    pub(crate) given: u64,
    asked_at: u64,
    rooms: NamedRooms,
}

impl Named {
    pub(crate) fn ask_again(&mut self) {
        self.asked_at = 0;
    }

    /// Each room's name, by its link.
    pub(crate) fn links(&self) -> Vec<(String, String)> {
        (self.rooms.rooms.iter())
            .map(|room| (room.name.clone(), room.link.clone()))
            .collect()
    }
}

impl Conversation {
    pub(crate) fn settle_named(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        let moved = self.named.asked_at != self.named.given;
        let asks = self.reads.hears && moved;
        if !asks {
            return;
        }
        self.named.asked_at = self.named.given;
        let at = self.named.given;
        let ask = RoomsAsk {
            at: crate::place::address(&room.id),
        };
        let asking = FrameAsking {
            kind: ROOMS.to_owned(),
            body: conversations_contract::frame::encode(&ask),
        };
        let answer = cx.host().ask::<FrameAsk>(asking);
        cx.land(answer, move |chat, answered, cx| {
            if chat.named.asked_at != at {
                return;
            }
            let named = answered
                .ok()
                .and_then(|body| conversations_contract::frame::decode::<NamedRooms>(&body))
                .unwrap_or_default();
            if chat.named.rooms != named {
                chat.named.rooms = named;
                cx.notify();
            }
        })
        .detach();
    }

    /// The rooms the menu offers after `#`, in the order the embedder named them.
    pub(crate) fn room_choices(&self) -> Vec<MentionChoice> {
        (self.named.rooms.rooms.iter())
            .map(|room| {
                let label: String = (room.name.chars())
                    .filter(|c| !matches!(c, '[' | ']' | '\n' | '\r'))
                    .collect();
                MentionChoice {
                    token: format!("[#{label}]({})", room.link),
                    label: room.name.clone(),
                    hint: None,
                    picture: None,
                    offered: room.offered,
                    sigil: '#',
                    typed: true,
                    group: room.group.clone(),
                    network: None,
                    logo: None,
                }
            })
            .collect()
    }
}
