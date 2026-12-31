//! A room's rules where they show: what its details say of them, and the line over the composer
//! saying the room has some, whose press opens the details and puts them away. Reads the open
//! room's rules.
use view::design::Ladder;
use view::prelude::*;

use crate::rules::Said;
use crate::{Chat, words};

pub(crate) fn said(chat: &Chat, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let said = chat.rules_said()?;
    let id = "chat-rules-said";
    let (text, from) = match said {
        Said::Text(text) => (Some(text.to_owned()), None),
        Said::Reading(path) => (None, Some(path)),
        Said::File { path, text } => (Some(text.to_owned()), Some(path)),
        Said::Failed { path, why } => (Some(why.to_owned()), Some(path)),
    };
    let body = match text {
        Some(text) => div().id(id).text_type(ladder.body).child(text),
        None => {
            let rules = design::coming(id, words::RULES_READING, ladder, theme).inset();
            rules.said(design::placeholder::ROWS).build()
        }
    };
    let from = from.map(|path| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words::rules_from(path))
    });
    Some(
        div()
            .id("chat-rules")
            .flex()
            .flex_col()
            .gap(design::space::XXS)
            .child(body)
            .children(from)
            .into_any_element(),
    )
}

pub(crate) fn line(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    chat.room_rules()?;
    if !chat.may_post() {
        return None;
    }
    let open = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.toggle_details(cx);
        cx.notify();
    });
    let height = (ladder.secondary.line).unwrap_or(ladder.secondary.size);
    Some(
        div()
            .relative()
            .mb(design::space::XXS)
            .map(|line| design::tall(line, height, ladder))
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words::HAS_RULES)
            .child(
                design::hit("chat-room-rules", ladder.hit, height, px(0.), ladder)
                    .role(Role::Button)
                    .aria_label(words::HAS_RULES)
                    .aria_expanded(chat.details.is_some())
                    .focusable()
                    .on_click(open),
            )
            .into_any_element(),
    )
}
