//! A change in a link's card, whose own lines say which change it is and how it stands and whose press opens
//! it. The link of the change shows what its author wrote of it over what was said of it since, without the
//! screen's title, tabs, merge bar or field, and as tall as that is. The link of one message of its
//! conversation shows that message alone, as conversations draws it, and reads nothing of the change.
use conversations_contract::frame::{self, Given};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Linked, Rems, Stateful, fitted};

use crate::Forge;
use crate::queries::change_conversation;
use crate::select::Stage;
use crate::state::{ChangeTab, Talk};
use crate::ui::to_come::Reading;
use crate::ui::{code, conversation, phone, staged};
use crate::words;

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
        let at = change_conversation(self.program(), talk);
        let path = conversations_contract::link::path(&at, Some(*seq));
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let chain = &self.session.chain_id;
        let conversations = self.session.runs_as(conversations_contract::PROGRAM);
        let link = ducklink::mint(chain, conversations, &path);
        let message = link.map(|link| {
            view::embed("forge-card-message", link)
                .body()
                .given(frame::encode(&Given::a_cards_message()))
                .flows()
                .w_full()
        });
        Some(div().id("forge-card").w_full().children(message))
    }

    fn is_the_card_of_a_change(&self) -> bool {
        let nav = self.nav();
        let stands_open = nav.change.is_some() & (nav.change_tab == ChangeTab::Conversation);
        self.in_a_card & stands_open & !self.on_page.details
    }

    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        let query = self
            .change_query()
            .filter(|_| self.is_the_card_of_a_change());
        let Some(query) = query else {
            return;
        };
        let linked = match self.stage(&query) {
            _ if self.is_absent() => Linked::Missing,
            Stage::Failed(_) => Linked::Missing,
            Stage::Ready(_) => Linked::Read,
            Stage::Loading => Linked::ToBeRead,
        };
        (self.card).settle(linked, |forge: &mut Self| Some(&mut forge.card), cx);
    }

    /// What the change a card's link names shows there, until a press in it opens a file or a commit.
    pub(crate) fn change_card(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.is_the_card_of_a_change() {
            return None;
        }
        let (ladder, theme) = (&window.ladder(), *cx.global::<Theme>());
        let shown = match code::absent(self, cx, &theme, ladder) {
            Some(absent) => vec![absent],
            None => self.said_of_the_change(ladder, &theme, cx),
        };
        let card = div()
            .id("forge-card")
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(space::MD)
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .children(shown);
        let card = fitted(card, |size, style| style.max_h(size.height));
        Some(self.card.shows("forge-card", card))
    }

    fn said_of_the_change(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some((change, ..)) = self.change() else {
            let (reads, reading) = (self.change_query(), words::READING_A_CARDS_CHANGE);
            let stands = reads.and_then(|query| {
                staged(self, &query, "forge-change", reading, cx, theme, ladder).err()
            });
            return stands.into_iter().collect();
        };
        let (description, talk) = match ladder.touch {
            true => (
                phone::change::description(self, change, cx, ladder, theme),
                phone::change::talk(self, change, cx, ladder, theme),
            ),
            false => (
                conversation::description(self, change, cx, theme, ladder),
                conversation::talk(self, cx, theme, ladder),
            ),
        };
        let description = description.map(|description| {
            let is_followed = !talk.is_empty();
            let over_the_talk = div().when(is_followed, |over| {
                over.pb(space::MD).border_b_1().border_color(theme.border)
            });
            over_the_talk.child(description).into_any_element()
        });
        let shown: Vec<AnyElement> = description.into_iter().chain(talk).collect();
        if !shown.is_empty() {
            return shown;
        }
        let nothing = match self.talk_lines().is_none_or(|lines| lines.is_loading()) {
            true => (self.talk_to_come()).drawn("forge-card-reading", ladder, theme),
            false => design::quiet(say!(nothing_is_written_here_yet), theme).id("forge-card-blank"),
        };
        vec![nothing.into_any_element()]
    }

    pub(crate) fn talk_to_come(&self) -> Reading {
        match self.in_a_card {
            true => words::READING_A_CARDS_CONVERSATION,
            false => words::READING_CONVERSATION,
        }
    }

    /// How far a line of the change's conversation stands in from the sides, which a card sets in itself.
    pub(crate) fn inset(&self) -> Rems {
        match self.in_a_card {
            true => Rems(0.),
            false => space::BLOCK,
        }
    }
}
