//! The muted line a chat room's join post draws as, recognised by chat's own `joined_by`.
use view::design::Ladder;
use view::prelude::*;

use crate::message::ChatMessage;

pub(crate) fn line(message: &ChatMessage, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    chat::joined_by(&message.id, &message.blocks)?;
    let line = div()
        .id(format!("chat-message-{}-joined", message.id))
        .cursor_text()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(message.body.clone());
    Some(line.into_any_element())
}
