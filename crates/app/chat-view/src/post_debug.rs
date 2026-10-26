//! Debug-only diagnostics belong to the recorded message, not its author's current setup.
use crate::message::ChatMessage;
use crate::{Chat, Pane};
use view::design::Ladder;
use view::prelude::*;

#[derive(Default)]
pub(crate) struct PostDebug {
    pub enabled: bool,
    pub facts: view::Live<harness::PageResponse<harness::PostFacts>>,
}

impl Chat {
    fn post_facts_ask(&self) -> Option<harness::ask::PostFacts> {
        let active = self.post_debug.enabled && self.session.connected;
        if !active {
            return None;
        }
        let names = self.names.ready()?;
        let mut messages: Vec<_> = [Pane::Timeline, Pane::Thread]
            .into_iter()
            .flat_map(|pane| self.shown(pane))
            .filter(|row| crate::message::agent(names, &row.author) && !row.deleted)
            .map(|row| row.message_id.clone())
            .collect();
        messages.sort();
        messages.dedup();
        if messages.is_empty() {
            return None;
        }
        let page = harness::PageRequest::first(messages.len() as u64);
        Some(harness::ask::PostFacts { messages, page })
    }

    pub(crate) fn stand_post_facts(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.post_facts_ask() else {
            self.post_debug.facts = Default::default();
            return;
        };
        cx.live(
            self,
            |chat| &mut chat.post_debug.facts,
            ask,
            Some,
            Self::read_post_facts,
        );
    }

    pub(crate) fn read_post_facts(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.post_facts_ask() else {
            return;
        };
        cx.reread(
            self,
            |chat| &mut *chat.post_debug.facts,
            move |_, cx| cx.host().query(ask),
            Self::read_post_facts,
        );
    }

    pub(crate) fn post_debug_line(&self, message: &ChatMessage) -> Option<String> {
        let visible =
            self.post_debug.enabled && message.agent && !message.pending && !message.deleted;
        if !visible {
            return None;
        }
        let facts = self
            .post_debug
            .facts
            .ready()?
            .items
            .iter()
            .find(|facts| facts.message == message.id)?;
        let mut parts = vec![format!("C{}", facts.conversation)];
        if let Some(turn) = &facts.turn {
            parts.push(turn.model.clone());
            let input = turn
                .usage
                .input
                .saturating_add(turn.usage.cache_read)
                .saturating_add(turn.usage.cache_write);
            parts.push(format!(
                "In {} / Out {}",
                design::grouped(input),
                design::grouped(turn.usage.output)
            ));
            parts.push(format!("Cached {}", design::grouped(turn.usage.cache_read)));
            let percent = match (turn.context, turn.window) {
                (harness::Context::Measured(tokens), Some(window)) => {
                    tokens.saturating_mul(100).checked_div(window)
                }
                _ => None,
            };
            parts.extend(percent.map(|percent| format!("Context {percent}%")));
        }
        Some(parts.join(" · "))
    }
}

pub(crate) fn draw(
    chat: &Chat,
    message: &ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let line = chat.post_debug_line(message)?;
    Some(
        div()
            .id(format!("chat-message-{}-debug", message.id))
            .w_full()
            .min_w(px(0.))
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(line)
            .into_any_element(),
    )
}
