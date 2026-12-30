//! What the network holds of one sealed message, read while its card is open: the bytes posted for
//! it, and the public keys of who is in its conversation.
use conversations_contract::MsgRow;
use conversations_sealed::AsHeld;
use view::prelude::*;

use crate::{Conversation, Mode, Pane};

#[derive(Default)]
pub(crate) struct Proof {
    of: Option<(String, u64)>,
    pub(crate) held: Loadable<AsHeld>,
}

impl Conversation {
    pub(crate) fn is_sealed(&self, pane: Pane, seq: u64) -> bool {
        (self.shown(pane).row(seq)).is_some_and(MsgRow::is_sealed)
    }

    pub(crate) fn settle_proof(&mut self, cx: &mut Context<Self>) {
        let of = (self.menu.as_ref())
            .filter(|menu| menu.mode == Mode::Proof)
            .map(|menu| (self.room_id(), menu.seq));
        if self.proof.of == of {
            return;
        }
        let held = match &of {
            Some((place, seq)) => {
                let read =
                    conversations_sealed::held(cx.host(), crate::place::resource(place), *seq);
                Loadable::Loading(cx.land(read, |chat, held, cx| {
                    chat.proof.held = held.into();
                    cx.notify();
                }))
            }
            None => Loadable::Idle,
        };
        self.proof = Proof { of, held };
    }
}
