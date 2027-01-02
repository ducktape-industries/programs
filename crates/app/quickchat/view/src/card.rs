//! The open quickchat in a link's card, whose own line says its title and whose press opens it: its
//! conversation alone, at its newest and as tall as it is, with no list, title, Rename or field. It has
//! nothing to say while the quickchat is read, so the card opens once, as its conversation does.
use view::design::Ladder;
use view::fitted;
use view::prelude::*;

use crate::Quickchats;

impl Quickchats {
    pub(crate) fn hear_what_frames_it(&mut self, cx: &mut Context<Self>) {
        cx.follow_framing(|view, framing, cx| {
            match framing {
                Ok(framing) => view.in_a_card = view::Given::of(&framing.given).inline,
                Err(refused) => cx.log_refused("what the embed hands", &refused),
            }
            view.framing_heard = true;
            cx.notify();
        })
        .detach();
    }

    /// What is drawn in a card, and nothing at all until the host has said whether one frames this: the
    /// whole screen would take all the height a card may have and give it back.
    pub(crate) fn in_its_card(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.framing_heard {
            let unframed = div().id("quickchat-unframed").w_full();
            return Some(unframed.into_any_element());
        }
        if !self.in_a_card || self.opened.is_none() {
            return None;
        }
        let shown = match self.shown() {
            Some(_) => self.talk(ladder, cx).map(|talk| {
                let talk = fitted(talk.fits(), |size, style| style.max_h(size.height));
                talk.into_any_element()
            }),
            None if self.is_being_read() => None,
            None => Some(self.unshown(ladder, theme, cx)),
        };
        let card = div()
            .id("quickchat-card")
            .w_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .children(shown);
        Some(card.into_any_element())
    }
}
