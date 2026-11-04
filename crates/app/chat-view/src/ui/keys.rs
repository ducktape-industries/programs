//! A secret asked for in a room, as its card draws it: what is asked, then the asker's Withdraw,
//! or Open and Copy once it arrived, or anyone else's secure field and Send; the lines an answer
//! and a withdrawal post; and the dialog (a sheet on a phone) that asks for one.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::keys::{ANSWER, Card, REQUEST, Shown, WITHDRAWN};
use crate::message::ChatMessage;
use crate::{Chat, words};

const CARD_WIDTH: Pixels = px(400.);

fn line(id: String, said: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .text_type(ladder.secondary)
        .child(
            div()
                .flex_none()
                .text_color(theme.muted)
                .child(design::icon("lock", ladder.icon)),
        )
        .child(div().flex_1().min_w(px(0.)).child(said))
}

pub(crate) fn card(
    chat: &Chat,
    message: &ChatMessage,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let notice = crate::keys::notice(&message.blocks)?;
    let id = format!("chat-message-{}-key", message.id);
    let label = notice.subject.as_str();
    let said = match notice.kind.as_str() {
        REQUEST => match chat.key_card(message) {
            Some(card) => return Some(request(chat, card, id, cx, theme, ladder)),
            None => words::key_asked(label),
        },
        ANSWER => words::key_sent(label),
        WITHDRAWN => words::key_withdrawn(label),
        _ => return None,
    };
    Some(
        line(id, said, theme, ladder)
            .text_color(theme.muted)
            .into_any_element(),
    )
}

fn request(
    chat: &Chat,
    card: Card,
    id: String,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let seq = card.seq;
    let busy = card.busy;
    let quiet = |said: &'static str| {
        div()
            .flex_1()
            .min_w(px(0.))
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(said)
    };
    let row = || div().flex().items_center().gap(design::space::SM);
    let below = match card.shown {
        Shown::Reading => quiet(words::KEY_READING),
        Shown::Failed => {
            let click = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                chat.read_key_again(seq);
                cx.notify();
            });
            let again = design::button(
                format!("{id}-retry"),
                words::KEY_RETRY,
                ladder,
                theme,
                click,
            )
            .kind(design::Kind::Quiet)
            .small();
            let unread = quiet(words::KEY_UNREAD).text_color(theme.danger);
            row().child(unread).child(again)
        }
        Shown::Waiting { mine: false } => quiet(words::KEY_WAITING),
        Shown::Answered => quiet(words::KEY_ANSWERED),
        Shown::Withdrawn => quiet(words::KEY_WITHDRAWN),
        Shown::Waiting { mine: true } => {
            let click = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.withdraw_key(seq, cx)
            });
            let withdraw = format!("{id}-withdraw");
            let withdraw = design::button(withdraw, words::KEY_WITHDRAW, ladder, theme, click)
                .kind(design::Kind::Quiet)
                .small()
                .enabled(!busy)
                .busy(busy);
            row().child(quiet(words::KEY_WAITING)).child(withdraw)
        }
        Shown::Arrived { opened: None } => {
            let click = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.open_key(seq, cx)
            });
            let open = design::button(format!("{id}-open"), words::KEY_OPEN, ladder, theme, click)
                .kind(design::Kind::Primary)
                .small()
                .enabled(!busy)
                .busy(busy);
            row().child(quiet(words::KEY_ARRIVED)).child(open)
        }
        Shown::Arrived { opened: Some(_) } => {
            let value = chat.keys.opened(seq).map(|field| {
                let input = Input::new(format!("{id}-value"), field, words::KEY_VALUE)
                    .secure(true)
                    .read_only(true);
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(design::field(input, ladder, theme).into_element())
            });
            let click = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                chat.copy_key(seq, cx);
            });
            let copy = design::button(format!("{id}-copy"), words::KEY_COPY, ladder, theme, click)
                .kind(design::Kind::Primary)
                .small();
            row().children(value).child(copy)
        }
        Shown::Answer { field } => {
            let ready = !field.is_blank() && !busy;
            let field = chat.keys.field(seq).map(|field| {
                let input = Input::new(format!("{id}-field"), field, words::KEY_VALUE)
                    .placeholder(words::KEY_PASTE)
                    .secure(true)
                    .autocorrect(false)
                    .disabled(busy);
                let input = match ready {
                    true => input.on_submit(cx.listener(move |chat, _: &(), _window, cx| {
                        cx.notify();
                        chat.send_key(seq, cx)
                    })),
                    false => input,
                };
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(design::field(input, ladder, theme).into_element())
            });
            let click = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.send_key(seq, cx)
            });
            let send = design::button(format!("{id}-send"), words::KEY_SEND, ladder, theme, click)
                .kind(design::Kind::Primary)
                .small()
                .enabled(ready)
                .busy(busy);
            row().children(field).child(send)
        }
    };
    let problem = card.problem.map(|said| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(said)
    });
    let said = line(
        format!("{id}-said"),
        words::key_asked(&card.label),
        theme,
        ladder,
    );
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::MD)
        .border_1()
        .border_color(theme.border)
        .child(said)
        .child(below)
        .children(problem)
        .into_any_element()
}

fn ask_body(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Option<Div> {
    let asking = chat.keys.ask.as_ref()?;
    let busy = asking.busy;
    let named = !asking.label.text().trim().is_empty();
    let can_ask = !busy && named && chat.session.connected && chat.holds_account();
    let cancel = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.cancel_key_ask();
        cx.notify();
    });
    let ask = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.submit_key_ask(cx)
    });
    let label = Input::new("chat-key-label", &asking.label, words::KEY_LABEL)
        .placeholder(words::KEY_LABEL_HINT)
        .autocorrect(false)
        .disabled(busy);
    let label = match can_ask {
        true => label.on_submit(cx.listener(|chat, _: &(), _window, cx| {
            cx.notify();
            chat.submit_key_ask(cx)
        })),
        false => label,
    };
    let how = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words::KEY_ASK_HOW);
    let problem = asking.problem.clone().map(|said| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(said)
    });
    let buttons = div()
        .flex()
        .justify_end()
        .gap(design::space::SM)
        .child(
            design::button("chat-key-cancel", words::CANCEL, ladder, theme, cancel).enabled(!busy),
        )
        .child(
            design::button("chat-key-ask", words::KEY_ASK, ladder, theme, ask)
                .kind(design::Kind::Primary)
                .enabled(can_ask)
                .busy(busy),
        );
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::MD)
            .child(design::field(label, ladder, theme).into_element())
            .child(how)
            .children(problem)
            .child(buttons),
    )
}

pub(crate) fn dialog(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let body = ask_body(chat, cx, theme, ladder)?;
    let card = div()
        .id("chat-key-card")
        .w(CARD_WIDTH)
        .flex()
        .flex_col()
        .gap_2()
        .p_5()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .child(
            div()
                .text_size(design::text::TITLE)
                .child(words::ASK_SECRET),
        )
        .child(body);
    Some(card.into_any_element())
}

pub(crate) fn sheet(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let body = ask_body(chat, cx, theme, ladder)?;
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.cancel_key_ask();
        cx.notify();
    });
    Some(
        design::sheet("chat-key-sheet", words::ASK_SECRET, ladder, theme)
            .on_dismiss(close)
            .child(
                body.px(design::space::BLOCK)
                    .pt(design::space::SM)
                    .pb(design::space::XL),
            )
            .into_any_element(),
    )
}
