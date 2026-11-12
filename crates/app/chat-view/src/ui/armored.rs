//! Armored data as a room draws it: the card an armored message shows, closed with who it is for
//! and the armor to copy, or opened in place on press for whoever it was sealed to; and the
//! dialog (a sheet on a phone) that picks people and armors what to send to them.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::armored::Opened;
use crate::message::ChatMessage;
use crate::{Chat, words};

const DIALOG_WIDTH: Pixels = px(420.);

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

fn person(
    chat: &Chat,
    account: u64,
    name: &str,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let asking = chat.armor.ask.as_ref();
    let devices = asking.and_then(|asking| asking.devices.as_ref());
    let held = devices.map(|devices| devices.get(&account).copied().unwrap_or(0));
    let on = asking.is_some_and(|asking| asking.picked.contains(&account));
    let busy = asking.is_some_and(|asking| asking.busy);
    let said = match held {
        None => words::ARMOR_READING.to_owned(),
        Some(0) => words::ARMOR_NO_KEY.to_owned(),
        Some(n) => words::armor_devices(n),
    };
    let toggle = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.pick_armored(account);
        cx.notify();
    });
    let switch = design::switch(
        format!("chat-armor-person-{account}"),
        name.to_owned(),
        on,
        !busy && held.is_some_and(|n| n > 0),
        ladder,
        theme,
        toggle,
    );
    div()
        .id(format!("chat-armor-row-{account}"))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(design::avatar(name, ladder.avatar_inline, theme))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(div().truncate().child(name.to_owned()))
                .child(
                    div()
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .child(said),
                ),
        )
        .child(switch)
}

fn ask_body(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Option<Div> {
    let asking = chat.armor.ask.as_ref()?;
    let busy = asking.busy;
    let can_send = asking.ready() && chat.session.connected && chat.holds_account();
    let how = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words::ARMOR_HOW);
    let people: Vec<(u64, String)> = asking
        .people
        .iter()
        .map(|person| (person.account, person.name.clone()))
        .collect();
    let rows: Vec<Stateful<Div>> = people
        .iter()
        .map(|(account, name)| person(chat, *account, name, cx, theme, ladder))
        .collect();
    let list = match rows.is_empty() {
        true => div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words::ARMOR_NO_ONE),
        false => div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .children(rows),
    };
    let text = Textarea::new("chat-armor-text", &asking.text, words::ARMOR_WHAT)
        .placeholder(words::ARMOR_WHAT_HINT)
        .autocorrect(false)
        .suggestions(false)
        .disabled(busy);
    let problem = asking.problem.clone().map(|said| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(said)
    });
    let cancel = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.cancel_armor();
        cx.notify();
    });
    let send = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.submit_armor(cx)
    });
    let buttons = div()
        .flex()
        .justify_end()
        .gap(design::space::SM)
        .child(
            design::button("chat-armor-cancel", words::CANCEL, ladder, theme, cancel)
                .enabled(!busy),
        )
        .child(
            design::button("chat-armor-send", words::ARMOR_SEND, ladder, theme, send)
                .kind(design::Kind::Primary)
                .enabled(can_send)
                .busy(busy),
        );
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::MD)
            .child(how)
            .child(list)
            .child(design::field(text, ladder, theme).into_element())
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
        .id("chat-armor-card")
        .w(DIALOG_WIDTH)
        .flex()
        .flex_col()
        .gap_2()
        .p_5()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .child(div().text_size(design::text::TITLE).child(words::ARMOR_FOR))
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
        chat.cancel_armor();
        cx.notify();
    });
    Some(
        design::sheet("chat-armor-sheet", words::ARMOR_FOR, ladder, theme)
            .on_dismiss(close)
            .child(
                body.px(design::space::BLOCK)
                    .pt(design::space::SM)
                    .pb(design::space::XL),
            )
            .into_any_element(),
    )
}
