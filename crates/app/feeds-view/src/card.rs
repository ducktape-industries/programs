//! A thing outside in a link's card, whose own lines say what it is called and where it is, and whose press
//! opens its page: what it is about, and the places here that link it. A feed or an entry shows there as it does
//! on its page.
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Linked, fitted};

use crate::{Feeds, ui};

impl Feeds {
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

    fn linked_in_the_card(&self) -> Option<Linked> {
        let is_a_things_card = self.in_a_card && self.route.is_a_thing();
        if !is_a_things_card {
            return None;
        }
        let thing = &self.open.thing;
        Some(match (thing.ready(), thing.failed()) {
            (Some(Some(_)), _) if ui::is_linked_read(self.open.linked.as_ref()) => Linked::Read,
            (Some(None), _) | (None, Some(_)) => Linked::Missing,
            _ => Linked::ToBeRead,
        })
    }

    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        if let Some(linked) = self.linked_in_the_card() {
            (self.card).settle(linked, |view: &mut Self| Some(&mut view.card), cx);
        }
    }

    /// What a card draws of a thing, and nothing at all until the host has said whether one frames this: the page
    /// would show in the card for a moment and take all the height a card may have.
    pub(crate) fn in_its_card(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let waits_for_a_frame = self.route.is_a_thing() && !self.framing_heard;
        if waits_for_a_frame {
            let unframed = div().id("feeds-unframed").w_full();
            return Some(unframed.into_any_element());
        }
        let linked = self.linked_in_the_card()?;
        let shown = match (self.open.thing.ready(), linked) {
            (_, Linked::Missing) => {
                let said = design::quiet(say!(nothing_here_links_it), theme);
                said.id("thing-gone").into_any_element()
            }
            (Some(Some(thing)), _) => ui::thing_in_a_card(self, thing, ladder, theme, cx),
            _ => div().into_any_element(),
        };
        let card = div()
            .id("thing-card")
            .w_full()
            .overflow_y_scroll()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .child(shown);
        let card = fitted(card, |size, style| style.max_h(size.height));
        Some(self.card.shows("thing-card", card))
    }
}
