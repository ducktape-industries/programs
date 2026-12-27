//! The conversation's debug setting controls block metadata and recorded agent diagnostics: a line
//! over a post's words, or where words take the whole width, with the post's origin in a sheet.
use crate::message::ChatMessage;
use crate::{Conversation, words};
use view::design::Ladder;
use view::prelude::*;

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct PostDebug {
    enabled: bool,
}

impl PostDebug {
    /// Whether a delivered post says its block beside its time, on a line as tall as that link is.
    pub(crate) fn says_blocks(self) -> bool {
        self.enabled
    }

    pub(crate) fn block(self, height: u64) -> Option<u64> {
        (self.enabled && height > 0).then_some(height)
    }
}

impl Conversation {
    pub(crate) fn set_debug(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.post_debug.enabled == enabled {
            return;
        }
        self.post_debug.enabled = enabled;
        for pane in self.panes() {
            let cursor = self.cursor(pane);
            self.set_cursor(pane, crate::state::Cursor { cell: 0, ..cursor });
        }
        cx.notify();
    }

    pub(crate) fn post_debug_line(&self, message: &ChatMessage) -> Option<String> {
        let visible =
            self.post_debug.enabled && message.agent && !message.pending && !message.deleted;
        if !visible {
            return None;
        }
        let post = message.post.as_ref()?;
        let facts = &post.facts;
        let mut parts = vec![format!("C{}", facts.conversation)];
        if let Some(turn) = &facts.turn {
            parts.push(turn.model.clone());
            if let Some(level) = post.thinking {
                parts.push(says!(
                    format!("Effort {}", level.word()),
                    format!("추론 수준: {}", level.word())
                ));
            }
            let input = turn
                .usage
                .input
                .saturating_add(turn.usage.cache_read)
                .saturating_add(turn.usage.cache_write);
            parts.push(says!(
                format!(
                    "In {} / Out {}",
                    design::grouped(input),
                    design::grouped(turn.usage.output)
                ),
                format!(
                    "입력 {} / 출력 {}",
                    design::grouped(input),
                    design::grouped(turn.usage.output)
                )
            ));
            parts.push(says!(
                format!("Cached {}", design::grouped(turn.usage.cache_read)),
                format!("캐시 {}", design::grouped(turn.usage.cache_read))
            ));
            let percent = match (turn.context, turn.window) {
                (harness_contract::Context::Measured(tokens), Some(window)) => {
                    tokens.saturating_mul(100).checked_div(window)
                }
                _ => None,
            };
            parts.extend(
                percent.map(|percent| {
                    says!(format!("Context {percent}%"), format!("문맥 {percent}%"))
                }),
            );
        }
        Some(parts.join(" · "))
    }
}

pub(crate) fn about(
    chat: &Conversation,
    message: &ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let origin = message.origin.as_ref().map(|origin| {
        let said: Vec<&str> = (origin.label.iter().chain(&origin.about))
            .map(String::as_str)
            .collect();
        said.join(" · ")
    });
    let said: Vec<String> = (origin.into_iter())
        .chain(chat.post_debug_line(message))
        .collect();
    if said.is_empty() {
        return None;
    }
    let title = div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(words::THIS_MESSAGE);
    let about = div()
        .id(format!("chat-message-{}-about", message.id))
        .w_full()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .child(title)
        .children(said.into_iter().map(|said| div().child(said)));
    Some(about.into_any_element())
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
