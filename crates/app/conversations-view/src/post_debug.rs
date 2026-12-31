//! What debug mode adds: how an agent wrote each of its posts, in a line over the post's words, or where
//! words take the whole width, with the post's origin in a sheet. Words that float over another's screen
//! have no such line.
use crate::message::ChatMessage;
use crate::{Conversation, words};
use view::design::Ladder;
use view::prelude::*;

impl Conversation {
    pub(crate) fn set_debug(&mut self, in_debug: bool, cx: &mut Context<Self>) {
        if self.in_debug != in_debug {
            self.in_debug = in_debug;
            cx.notify();
        }
    }

    pub(crate) fn post_debug_line(&self, message: &ChatMessage) -> Option<String> {
        let visible = self.in_debug && message.agent && !message.pending && !message.deleted;
        if !visible {
            return None;
        }
        let post = message.post.as_ref()?;
        let mut parts = vec![format!("C{}", post.work.conversation)];
        if let Some(made) = &post.made {
            parts.push(made.model.clone());
            let effort = made.effort.as_ref();
            parts.extend(effort.map(|level| say!(effort_level, level)));
            if made.is_counted() {
                parts.push(say!(
                    in_input_out_output,
                    input = made.read,
                    output = made.wrote
                ));
                parts.push(say!(cached_cache_read, cache_read = made.cached));
            }
            parts.extend(made.filled.map(|percent| say!(context_percent, percent)));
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
        .text_type(ladder.secondary)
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
    let line = (!chat.floats).then(|| chat.post_debug_line(message))??;
    Some(
        div()
            .id(format!("chat-message-{}-debug", message.id))
            .w_full()
            .min_w(px(0.))
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(line)
            .into_any_element(),
    )
}
