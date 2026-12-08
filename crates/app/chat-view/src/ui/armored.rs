//! Armored data as a room draws it: the card an armored message shows, closed with who it is for
//! and the armor to copy, or opened in place on press for whoever it was sealed to.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight};

use crate::armored::Opened;
use crate::message::ChatMessage;
use crate::{Chat, words};

pub(crate) fn card(
    chat: &Chat,
    message: &ChatMessage,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let card = chat.armor_card(message)?;
    let id = format!("chat-message-{}-armor", message.id);
    let shown = message.clone();
    let row = || {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::SM)
    };
    let quiet = |said: &'static str| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(said)
    };
    let open = matches!(card.opened, Some(Opened::Text(_)));
    let title = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            div()
                .flex_none()
                .text_color(theme.muted)
                .child(design::icon(
                    if open { "lock-open" } else { "lock" },
                    ladder.icon,
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .font_weight(FontWeight::MEDIUM)
                .child(words::armored_for(&card.names.join(", "))),
        );
    let copy_armor = {
        let message = shown.clone();
        let click = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.copy_armor(&message, cx);
        });
        design::button(
            format!("{id}-copy"),
            words::ARMOR_COPY,
            ladder,
            theme,
            click,
        )
        .kind(design::Kind::Quiet)
        .small()
    };
    let below: Div = match &card.opened {
        Some(Opened::Text(text)) => {
            let shown_text = div()
                .id(format!("{id}-text"))
                .p(design::space::SM)
                .bg(theme.surface_raised)
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(ladder.secondary)
                .cursor_text()
                .child(text.clone());
            let key = message.id.clone();
            let copy = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                chat.copy_armored(&key, cx);
            });
            let copy = design::button(
                format!("{id}-copy-text"),
                words::ARMOR_COPY_TEXT,
                ladder,
                theme,
                copy,
            )
            .kind(design::Kind::Primary)
            .small();
            let key = message.id.clone();
            let hide = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                chat.hide_armored(&key);
                cx.notify();
            });
            let hide = design::button(format!("{id}-hide"), words::ARMOR_HIDE, ladder, theme, hide)
                .kind(design::Kind::Quiet)
                .small();
            div()
                .flex()
                .flex_col()
                .gap(design::space::SM)
                .child(shown_text)
                .child(row().child(copy).child(hide))
        }
        Some(Opened::Elsewhere) => row().child(quiet(words::ARMOR_ELSEWHERE)).child(copy_armor),
        Some(Opened::Unread) => row().child(quiet(words::ARMOR_UNREAD)).child(copy_armor),
        None if card.opens => {
            let message = shown.clone();
            let click = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.open_armored(&message, cx);
            });
            let open = design::button(
                format!("{id}-open"),
                words::ARMOR_OPEN,
                ladder,
                theme,
                click,
            )
            .kind(design::Kind::Primary)
            .small()
            .enabled(!card.busy)
            .busy(card.busy);
            row().child(open).child(copy_armor)
        }
        None => row().child(quiet(words::ARMOR_THEIRS)).child(copy_armor),
    };
    let problem = card.problem.map(|said| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(said)
    });
    Some(
        div()
            .id(id)
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .p(design::space::MD)
            .border_1()
            .border_color(theme.border)
            .child(title)
            .child(below)
            .children(problem)
            .into_any_element(),
    )
}
