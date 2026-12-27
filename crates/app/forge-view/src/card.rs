//! A message of a change's conversation in a link's card, whose link names it: that message alone, as
//! conversations draws it and as tall as it is. The card's own lines say which change it was said on and a
//! press on them opens the change, so nothing of the change is read or drawn under them.
use conversations_contract::frame::{self, Given};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Forge;
use crate::queries::change_conversation;
use crate::state::Talk;

impl Forge {
    pub(crate) fn hear_what_frames_it(&mut self, cx: &mut Context<Self>) {
        cx.follow_framing(|forge, framing, cx| {
            match framing {
                Ok(framing) => forge.in_a_card = view::Given::of(&framing.given).inline,
                Err(refused) => cx.log_refused("what frames this", &refused),
            }
            forge.framing_heard = true;
            cx.notify();
            forge.sync(cx);
        })
        .detach();
    }

    pub(crate) fn message_alone(&self) -> Option<&(Talk, u64)> {
        self.named.as_ref().filter(|_| self.in_a_card)
    }

    pub(crate) fn message_card(&self) -> Option<Stateful<Div>> {
        let (talk, seq) = self.message_alone()?;
        let path = conversations_contract::link::path(&change_conversation(talk), Some(*seq));
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let chain = &self.session.chain_id;
        let link = ducklink::mint(chain, conversations_contract::PROGRAM, &path);
        let message = link.map(|link| {
            view::embed("forge-card-message", link)
                .body()
                .given(frame::encode(&Given::a_cards_message()))
                .flows()
                .w_full()
        });
        Some(div().id("forge-card").w_full().children(message))
    }
}
