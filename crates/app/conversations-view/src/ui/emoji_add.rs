//! Add emoji: the picture the reader picked, shrunk to fit a small square, beside the name it
//! goes by; Add puts the picture and adds it to the network's set, chat's refusal under the
//! name. The kit's sheet on a phone and at the desk.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Rems};

use crate::{Conversation, words};

const PREVIEW: Pixels = px(64.);
const NAME_LEAST: Rems = design::rem(96.);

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
        let said = div()
            .id("chat-emoji-problem")
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(said);
        design::alerted(said)
    });
    let preview = img(adding.preview.clone())
        .size(PREVIEW)
        .flex_none()
        .object_fit(ObjectFit::Contain);
    let named = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::MD)
        .child(preview)
        .child(
            div()
                .flex_1()
                .flex_basis(NAME_LEAST)
                .min_w(px(0.))
                .child(design::field(name, ladder, theme).into_element()),
        );
    let cancel = design::button("chat-emoji-cancel", words::CANCEL, ladder, theme, cancel)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    let add = design::button("chat-emoji-save", words::ADD_EMOJI, ladder, theme, add)
        .kind(design::Kind::Primary)
        .enabled(can_add)
        .busy(busy);
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .p(design::space::BLOCK)
            .child(named)
            .children(problem)
            .child(design::form_verbs(cancel, add)),
    )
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
    let head = design::sheet_title("chat-emoji-head", words::ADD_EMOJI, ladder, theme);
    Some(
        design::sheet("chat-emoji-sheet", words::ADD_EMOJI, ladder, theme)
            .on_dismiss(close)
            .child(div().flex().flex_col().child(head).child(body))
            .into_any_element(),
    )
}
