//! Debug-only diagnostics belong to the recorded message, not its author's current setup.
use crate::Conversation;
use crate::message::ChatMessage;
use view::design::Ladder;
use view::prelude::*;

#[derive(Default)]
pub(crate) struct PostDebug {
    pub enabled: bool,
}

impl Conversation {
    pub(crate) fn post_debug_line(&self, message: &ChatMessage) -> Option<String> {
        let visible =
            self.post_debug.enabled && message.agent && !message.pending && !message.deleted;
        if !visible {
            return None;
        }
        let facts = self
            .post_facts()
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
    chat: &Conversation,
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
