//! Browse channels: each channel open to every poster that is not archived, found by name,
//! with how many joined it and Join beside it, or Leave where the reader is in; its name opens it
//! to read. The desktop's dialog is here, the phone's page in `phone::browse`, one list in both.
use view::prelude::*;

use crate::joining::Browsed;
use crate::{Chat, links, words};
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
    let field = design::field_box(input(chat)?, ladder, theme);
    let close = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.browse = None;
        cx.notify();
    });
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.browse = None;
        cx.notify();
    });
    let card = div()
        .id("chat-browse-card")
        .size_full()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "chat-browse-head",
            words::BROWSE_CHANNELS,
            ladder,
            theme,
        ))
        .children(crate::heard::told(chat, "browse", cx))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(design::space::BLOCK)
                .child(field)
                .child(list(chat, cx, theme, ladder))
                .child(div().flex().justify_end().child(design::button(
                    "chat-browse-done",
                    words::DONE,
                    ladder,
                    theme,
                    close,
                ))),
        );
    Some(
        design::sheet("chat-browse-sheet", words::BROWSE_CHANNELS, ladder, theme)
            .on_dismiss(dismiss)
            .child(card)
            .into_any_element(),
    )
}

pub(crate) fn list(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let note = |id: &'static str, text: String| {
        div()
            .id(id)
            .p(design::space::XXS)
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(text)
            .into_any_element()
    };
    if chat.channels.ready().is_none() {
        let loading = words::LOADING_CHANNELS;
        return design::coming("chat-browse-loading", loading, ladder, theme)
            .inset()
            .rows(design::Lead::Nothing, design::placeholder::PAGE)
            .build()
            .into_any_element();
    }
    let rows = chat.browsed();
    let is_asked = (chat.browse.as_ref()).is_some_and(|browse| !browse.query.is_blank());
    let said = is_asked.then(|| match rows.len() {
        0 => words::NO_CHANNEL_MATCHES.to_owned(),
        count => words::matches(count),
    });
    let matched = crate::heard::matched(chat, FIELD, said, cx);
    if rows.is_empty() {
        let none = note("chat-browse-none", words::NO_CHANNEL_MATCHES.to_owned());
        return div()
            .relative()
            .child(matched)
            .child(none)
            .into_any_element();
    }
    let nobody = chat.nobody().filter(|_| !chat.reads_only());
    let why = nobody.map(|nobody| note("chat-browse-nobody", nobody.before(&words::TO_JOIN)));
    let rows: Vec<AnyElement> = (rows.iter())
        .map(|row| browsed_row(chat, row, cx, theme, ladder))
        .collect();
    div()
        .id("chat-browse-list")
        .relative()
        .child(matched)
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children(why)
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
    let (pressed_as, label) = match joined {
        true => ("leave", words::LEAVE),
        false => ("join", words::JOIN),
    };
    let ready = chat.holds_account() && chat.session.connected;
    let members = row.count.map(words::members);
    let heard = [Some(name.clone()), members.clone()];
    let heard = heard.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let count = div()
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(members.unwrap_or_else(|| "\u{a0}".to_owned()));
    let join_named = words::done_to(label, &name);
    let address = links::channel_link(&chat.session.chain_id, &id, None);
    let named = div()
        .id(format!("chat-browse-{id}-open"))
        .when_some(address, |named, address| named.resource(address))
        .map(design::beside)
        .min_h(ladder.hit)
        .flex()
        .flex_col()
        .justify_center()
        .px(design::space::XXS)
        .hover(|s| s.bg(theme.surface_raised))
        .role(Role::Button)
        .aria_label(heard)
        .focusable()
        .on_click(open)
        .child(design::one_line(div(), ladder).child(name))
        .child(count);
    let button = format!("chat-browse-{id}-{pressed_as}");
    let button = design::button(button, label, ladder, theme, join)
        .named(join_named)
        .enabled(ready)
        .busy(chat.waits_for_its_seat(&id));
    let is_in = joined.then(|| {
        div()
            .flex_none()
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(words::JOINED)
    });
    div()
        .id(format!("chat-browse-{id}"))
        .when(ladder.touch, view::Stateful::detent)
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .map(|row| design::wraps(row, ladder))
        .py(design::space::XXS)
        .min_h(design::size::CONTROL)
        .child(named)
        .children(is_in)
        .children((!chat.reads_only()).then(|| div().flex_none().child(button)))
        .into_any_element()
}
