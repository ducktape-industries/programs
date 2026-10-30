//! Waiting on you on a phone: a thread's asks, opened from Follow up, as a page of cards turned one
//! at a time.
use view::design::Ladder;
use view::prelude::*;

use crate::Chat;
use crate::ui::desk::{answer_bar, card_body, face, open_thread, turn_bar};
use crate::words;

pub(super) fn card_screen(
    chat: &Chat,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let stack = chat.desk.selected_stack();
    let card = stack.and_then(|stack| stack.cards.get(chat.desk.card));
    let (Some(stack), Some(card)) = (stack, card) else {
        let nav = design::Nav::back(1, back);
        return crate::ui::unreads::page(chat, nav, cx, theme, ladder);
    };
    let key = format!("chat-desk-{}", stack.key());
    let page = design::page(
        "chat-desk-card-page",
        stack.title(),
        design::Nav::back(2, back),
        ladder,
        theme,
    )
    .caption(words::ask_of(chat.desk.card, stack.cards.len()));
    let picture = chat.faces.of(stack.from, cx);
    let asker = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(face(
            &stack.author,
            stack.agent,
            picture,
            ladder.avatar,
            theme,
        ))
        .child(
            div()
                .flex_none()
                .text_type(ladder.secondary)
                .font_weight(view::FontWeight::MEDIUM)
                .child(stack.author.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(stack.place()),
        )
        .child(open_thread(stack, card, &key, cx, theme, ladder));
    let body = div()
        .id("chat-desk-card-body")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .px(design::space::LG)
        .py(design::space::LG)
        .child(asker)
        .children(card_body(chat, stack, &key, cx, theme, ladder));
    let foot = div()
        .flex()
        .flex_col()
        .gap(design::space::MD)
        .px(design::space::LG)
        .py(design::space::MD)
        .border_t_1()
        .border_color(theme.border)
        .children(answer_bar(chat, stack, &key, cx, theme, ladder))
        .children(turn_bar(chat, stack, &key, cx, theme, ladder));
    page.child(body).child(foot).into_any_element()
}
