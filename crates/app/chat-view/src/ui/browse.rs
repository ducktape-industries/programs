//! Browse channels: each channel open to every poster that is not archived, found by name,
//! with how many joined it and Join or Joined beside it; its name opens it to read. The
//! desktop's dialog is here, the phone's page in `phone::browse`, one list in both.
use view::prelude::*;

use crate::joining::Browsed;
use crate::{Chat, words};
use view::design::Ladder;

pub(crate) const FIELD: &str = "chat-browse-search";

pub(crate) fn input(chat: &Chat) -> Option<Input> {
    let browse = chat.browse.as_ref()?;
    let input = Input::new(FIELD, &browse.query, words::FIND_CHANNEL);
    Some(input.placeholder(words::SEARCH_CHANNELS))
}

pub(crate) fn dialog(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let field = input(chat)?
        .h(design::size::CONTROL)
        .px_2()
        .py_1()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.surface);
    let close = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.browse = None;
        cx.notify();
    });
    let tallest = chat.layout.viewport.1 - 2. * f32::from(super::dialogs::INSET);
    let card = div()
        .id("chat-browse-card")
        .w_full()
        .max_w(px(super::dialogs::CARD_MAX_WIDTH))
        .max_h(px(tallest))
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
                .child(words::BROWSE_CHANNELS),
        )
        .child(field)
        .child(list(chat, cx, theme, ladder))
        .child(div().flex().child(div().flex_1()).child(design::button(
            "chat-browse-done",
            words::DONE,
            ladder,
            theme,
            close,
        )));
    Some(card.into_any_element())
}

pub(crate) fn list(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let note = |id: &'static str, text: &'static str| {
        div()
            .id(id)
            .p_1()
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(text)
            .into_any_element()
    };
    if chat.channels.ready().is_none() {
        return design::waiting("chat-browse-loading", words::LOADING_CHANNELS, theme)
            .p_1()
            .into_any_element();
    }
    let rows = chat.browsed();
    if rows.is_empty() {
        return note("chat-browse-none", words::NO_CHANNEL_MATCHES);
    }
    let rows: Vec<AnyElement> = (rows.iter())
        .map(|row| browsed_row(chat, row, cx, theme, ladder))
        .collect();
    div()
        .id("chat-browse-list")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1()
        .children(rows)
        .into_any_element()
}

fn browsed_row(
    chat: &Chat,
    row: &Browsed<'_>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = row.info.channel.id.clone();
    let name = format!("#{}", row.info.channel.name);
    let opened = id.clone();
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.browse = None;
        cx.notify();
        chat.choose(opened.clone(), cx)
    });
    let joined = row.joined;
    let pressed = id.clone();
    let join = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.join(pressed.clone(), !joined, cx)
    });
    let label = match joined {
        true => words::JOINED,
        false => words::JOIN,
    };
    let ready = chat.holds_account() && chat.session.connected;
    let count = row.count.map(|count| {
        div()
            .text_size(design::text::CAPTION)
            .text_color(theme.muted)
            .child(words::members(count))
    });
    let named = div()
        .id(format!("chat-browse-{id}-open"))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .px_1()
        .cursor_pointer()
        .hover(|s| s.bg(theme.surface_raised))
        .role(Role::Button)
        .aria_label(name.clone())
        .focusable()
        .on_click(open)
        .child(div().truncate().child(name))
        .children(count);
    let button = design::button(format!("chat-browse-{id}-join"), label, ladder, theme, join)
        .selected(joined)
        .enabled(ready);
    div()
        .id(format!("chat-browse-{id}"))
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .py_1()
        .min_h(design::size::CONTROL)
        .child(named)
        .child(div().flex_none().child(button))
        .into_any_element()
}
