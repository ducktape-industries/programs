//! A conversation in a link's card, whose own lines say what it is called and whose press opens it: what it
//! is about, how its agent stands and what was last said there, and nothing of its screen: no tabs, hours,
//! steps or way back. The link of a place where its agent has no conversation says that.
use view::design::Ladder;
use view::prelude::*;
use view::{Linked, fitted};

use crate::ui::conversation;
use crate::{Agents, Led, Screen};

/// Where a card's link leads.
enum Leads {
    /// It is looked up yet, as the conversation of a place is.
    ToBeKnown,
    ToAConversation,
    Nowhere(String),
}

impl Agents {
    pub(crate) fn hear_what_frames_it(&mut self, cx: &mut Context<Self>) {
        cx.follow_framing(|agents, framing, cx| {
            match framing {
                Ok(framing) => agents.in_a_card = view::Given::of(&framing.given).inline,
                Err(refused) => cx.log_refused("what frames this", &refused),
            }
            agents.framing_heard = true;
            cx.notify();
        })
        .detach();
    }

    /// None where it leads to another screen, which a card shows as it is, and where the reader went on
    /// from one, whose Back is drawn there.
    fn card_leads(&self) -> Option<Leads> {
        if !self.in_a_card {
            return None;
        }
        if self.routing.is_some() {
            return Some(Leads::ToBeKnown);
        }
        match self.led.as_ref()? {
            Led::Now(_) => None,
            Led::Nowhere(why) => Some(Leads::Nowhere(why.clone())),
            Led::To(screen) => {
                let is_a_conversation = matches!(screen, Screen::Thread(_) | Screen::Subject);
                let stands_there = *screen == self.screen;
                (is_a_conversation & stands_there).then_some(Leads::ToAConversation)
            }
        }
    }

    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        let linked = match self.card_leads() {
            None => return,
            Some(Leads::ToBeKnown) => Linked::ToBeRead,
            Some(Leads::Nowhere(_)) => Linked::Missing,
            Some(Leads::ToAConversation) => conversation::linked(self),
        };
        (self.card).settle(linked, |agents: &mut Self| Some(&mut agents.card), cx);
    }

    /// What is drawn in a card, and nothing at all until the host has said whether one frames this.
    pub(crate) fn in_its_card(
        &self,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.framing_heard {
            return Some(div().id("agents-unframed").w_full().into_any_element());
        }
        let theme = *cx.global::<Theme>();
        let shown = match self.card_leads()? {
            Leads::ToBeKnown => Vec::new(),
            Leads::Nowhere(why) => {
                let why = design::quiet(why, &theme).id("agents-card-nowhere");
                vec![why.into_any_element()]
            }
            Leads::ToAConversation => conversation::card(self, cx, &theme, ladder),
        };
        let card = div()
            .id("agents-card")
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .children(shown);
        let card = fitted(card, |size, style| style.max_h(size.height));
        Some(self.card.shows("agents-card", card))
    }
}
