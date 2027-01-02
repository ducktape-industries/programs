//! An event in the card of its link, whose own line says what it is called: when it is, how far it
//! is, who comes and what its agents do. A link that proposes another time says that one instead.
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Given, Linked, fitted};

use crate::days::At;
use crate::held::{Thing, there};
use crate::ui::{comes, everyone_in, is_gone_to};
use crate::{Calendar, words};

/// What a link's card shows, where one frames this.
#[derive(Default)]
pub(crate) struct InItsCard {
    is_framed: bool,
    is_heard: bool,
    opens: view::CardOpens,
}

impl InItsCard {
    /// Whether the host has said that nothing frames this.
    pub(crate) fn is_a_page(&self) -> bool {
        self.is_heard & !self.is_framed
    }
}

impl Calendar {
    pub(crate) fn hears_what_frames_it(&mut self, cx: &mut Context<Self>) {
        cx.follow_framing(|view, framing, cx| {
            match framing {
                Ok(framing) => view.card.is_framed = Given::of(&framing.given).inline,
                Err(refused) => cx.log_refused("what frames this", &refused),
            }
            view.card.is_heard = true;
            if view.card.is_a_page() {
                view.reads_as_a_page(cx);
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        if !self.card.is_framed {
            return;
        }
        let read = (self.open.whole.ready(), self.open.whole.failed());
        let linked = match (self.route.event(), read) {
            // a day says all of itself in the line of its link
            (None, _) | (Some(_), (Some(Some(_)), _)) => Linked::Read,
            (Some(_), (Some(None), _) | (None, Some(_))) => Linked::Missing,
            (Some(_), (None, None)) => Linked::ToBeRead,
        };
        (self.card.opens).settle(linked, |view: &mut Self| Some(&mut view.card.opens), cx);
    }

    /// What is drawn in a card, and nothing at all until the host has said whether one frames this.
    pub(crate) fn in_its_card(&self, ladder: &Ladder, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.card.is_heard {
            let unframed = div().id("calendar-unframed").w_full();
            return Some(unframed.into_any_element());
        }
        if !self.card.is_framed {
            return None;
        }
        let theme = *cx.global::<Theme>();
        let card = div()
            .id("calendar-card")
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(space::XS)
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .children(self.event_card(ladder, &theme, cx));
        let card = fitted(card, |size, style| style.max_h(size.height));
        Some(self.card.opens.shows("calendar-card", card))
    }

    fn event_card(&self, ladder: &Ladder, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        if let Some(lines) = self.proposal_card(ladder, theme, cx) {
            return lines;
        }
        let Some(whole) = self.open.whole() else {
            return Vec::new();
        };
        let shown = &whole.shown;
        let Some((starts, ends)) = At::read(&shown.starts).zip(At::read(&shown.ends)) else {
            return Vec::new();
        };
        let when = words::when(starts, ends, self.today);
        let when = match shown.due.is_some() {
            true => say!(by_that_day, day = when),
            false => when,
        };
        let mut lines = vec![div().child(when).into_any_element()];
        let told = self
            .drawn(&Thing::Event(shown.clone()))
            .and_then(|drawn| drawn.line);
        lines.extend(told.map(|told| design::quiet(told, theme).into_any_element()));
        let people = there(&shown.people);
        let (work, people): (Vec<_>, Vec<_>) =
            people.into_iter().partition(|one| one.does.is_some());
        let of = shown.in_it as usize - work.len();
        if let Some(faces) = everyone_in(self, &people, (of, is_gone_to(shown)), ladder, theme) {
            lines.push(faces);
        }
        let work = work.into_iter().map(|there| {
            let (name, does) = (self.named(there.account), there.does.unwrap_or_default());
            design::quiet(say!(name_does, name, does), theme).into_any_element()
        });
        lines.extend(work);
        lines
    }

    /// Who comes, in a sentence, where all of them are here to be told of.
    pub(crate) fn who_comes(&self, people: &[calendar_contract::There], of: usize) -> String {
        match people.len() == of {
            true => comes(self, people),
            false => String::new(),
        }
    }
}
