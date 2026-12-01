//! Add emoji: the picture the reader picked, shrunk to fit a small square, beside the name it
//! goes by; Add puts the picture and adds it to the network's set, chat's refusal under the
//! name. A dialog over the desktop's window, a sheet on a phone.
use view::Div;
use view::design::Ladder;
use view::prelude::*;

use crate::{Conversation, words};

const CARD_WIDTH: Pixels = px(400.);
const PREVIEW: Pixels = px(64.);

fn body(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let adding = chat.adding.as_ref()?;
    let busy = adding.busy;
    let can_add = !busy && chat.session.connected && chat.holds_account();
    let cancel = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.cancel_emoji();
        cx.notify();
    });
    let add = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.submit_emoji(cx)
    });
    let name = Input::new("chat-emoji-name", &adding.name, words::EMOJI_NAME)
        .placeholder(words::EMOJI_NAME)
        .disabled(busy);
    let name = match can_add {
        true => name.on_submit(cx.listener(|chat, _: &(), _window, cx| {
            cx.notify();
            chat.submit_emoji(cx)
        })),
        false => name,
    };
    let problem = adding.problem.clone().map(|said| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(said)
    });
    let preview = img(adding.preview.clone())
        .size(PREVIEW)
        .flex_none()
        .object_fit(ObjectFit::Contain);
    let named = div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .child(preview)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(design::field(name, ladder, theme).into_element()),
        );
    let buttons = div()
        .flex()
        .justify_end()
        .gap(design::space::SM)
        .child(
            design::button("chat-emoji-cancel", words::CANCEL, ladder, theme, cancel)
                .enabled(!busy),
        )
        .child(
            design::button("chat-emoji-save", words::ADD_EMOJI, ladder, theme, add)
                .kind(design::Kind::Primary)
                .enabled(can_add)
                .busy(busy),
        );
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::MD)
            .child(named)
            .children(problem)
            .child(buttons),
    )
}

pub(crate) fn dialog(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let body = body(chat, cx, theme, ladder)?;
    let card = div()
        .id("chat-emoji-card")
        .w(CARD_WIDTH)
        .flex()
        .flex_col()
        .gap_2()
        .p_5()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .child(div().text_size(design::text::TITLE).child(words::ADD_EMOJI))
        .child(body);
    Some(card.into_any_element())
}

pub(crate) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let body = body(chat, cx, theme, ladder)?;
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.cancel_emoji();
        cx.notify();
    });
    Some(
        design::sheet("chat-emoji-sheet", words::ADD_EMOJI, ladder, theme)
            .on_dismiss(close)
            .child(
                body.px(design::space::BLOCK)
                    .pt(design::space::SM)
                    .pb(design::space::XL),
            )
            .into_any_element(),
    )
}
