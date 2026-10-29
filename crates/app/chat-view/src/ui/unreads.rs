//! Follow up and the rows that open it: the asks waiting on the reader on top, then every unread
//! timeline and thread, newest first, each with its newest unread messages, Open and Mark read.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::unreads::last_seq;
use crate::{Chat, words};
use chat::{MsgRow, UnreadPlace};

fn place_id(place: &UnreadPlace) -> String {
    match place.thread {
        Some(root) => format!("chat-unreads-{}-{root}", place.channel_id),
        None => format!("chat-unreads-{}", place.channel_id),
    }
}

pub(crate) fn sidebar_row(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let waiting = chat.desk.asks_not_waiting_on_asker();
    let shown = chat.unread_totals().1 > 0 || waiting > 0;
    if !shown {
        return None;
    }
    let selected = chat.unreads.shown && chat.room.is_none();
    let open = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.open_unreads();
        cx.notify();
    });
    let row = div()
        .id("chat-sidebar-unreads")
        .flex()
        .items_center()
        .gap_1()
        .min_h(design::size::CONTROL)
        .px_1()
        .bg(match selected {
            true => theme.sidebar_raised,
            false => theme.sidebar,
        })
        .cursor_pointer()
        .hover(|row| row.bg(theme.sidebar_raised))
        .role(Role::Button)
        .focusable()
        .aria_label(words::follow_up_label(waiting))
        .on_click(open)
        .child(design::lead(
            design::icon("inbox", ladder.icon_row).text_color(theme.sidebar_foreground),
        ))
        .child(
            div()
                .flex_1()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.sidebar_foreground)
                .child(words::FOLLOW_UP),
        )
        .when(waiting > 0, |row| {
            row.child(design::count(
                "chat-sidebar-unreads-count",
                waiting as u64,
                ladder,
                theme,
            ))
        });
    Some(div().px_2().child(row).into_any_element())
}

pub(crate) fn phone_row(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let waiting = chat.desk.asks_not_waiting_on_asker();
    let (_, meant) = chat.unread_totals();
    let shown = meant > 0 || waiting > 0;
    if !shown {
        return None;
    }
    let open = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.open_unreads();
        cx.notify();
    });
    let row = design::row("chat-rooms-unreads", ladder, theme)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(words::follow_up_label(waiting))
        .focusable()
        .on_click(open)
        .child(design::lead(
            design::icon("inbox", ladder.icon_row).text_color(theme.accent),
        ))
        .child(
            design::row_words(
                design::row_title(words::FOLLOW_UP, ladder, theme).font_weight(FontWeight::MEDIUM),
            )
            .when(meant > 0, |words_| {
                words_.child(design::row_caption(
                    words::unread_caption(meant),
                    ladder,
                    theme,
                ))
            }),
        )
        .when(waiting > 0, |row| {
            row.child(design::count(
                "chat-rooms-unreads-count",
                waiting as u64,
                ladder,
                theme,
            ))
        })
        .child(design::chevron(ladder, theme));
    Some(row.into_any_element())
}

pub(crate) fn page(
    chat: &Chat,
    nav: Nav,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (_, meant) = chat.unread_totals();
    let mark_all = cx.listener(|chat, _: &ClickEvent, _, cx| chat.mark_all_unreads(cx));
    let mark_all = match ladder.touch {
        true => design::icon_button(
            "chat-unreads-mark-all",
            design::icon("check-check", ladder.icon),
            words::MARK_ALL_READ,
            ladder,
            theme,
            mark_all,
        )
        .into_any_element(),
        false => design::button(
            "chat-unreads-mark-all",
            words::MARK_ALL_READ,
            ladder,
            theme,
            mark_all,
        )
        .kind(design::Kind::Outline)
        .small()
        .into_any_element(),
    };
    let page = design::page("chat-unreads", words::FOLLOW_UP, nav, ladder, theme);
    let page = match meant {
        0 => page,
        meant => page.caption(words::unread_caption(meant)),
    };
    page.trailing(mark_all)
        .child(body(chat, cx, theme, ladder))
        .into_any_element()
}

fn body(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let list = div()
        .id("chat-unreads-list")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(design::space::LG)
        .children(waiting_section(chat, cx, theme, ladder));
    if let Some(refusal) = chat.unreads.places.failed() {
        let retry = cx.listener(|chat, _: &ClickEvent, _, cx| {
            chat.retry_unreads();
            cx.notify();
        });
        let refused = design::refused(
            "chat-unreads",
            design::sentence(refusal),
            ladder,
            theme,
            retry,
        );
        return list.child(refused).into_any_element();
    }
    let Some(places) = chat.unreads.places.ready() else {
        let loading = design::quiet(words::LOADING_UNREADS, theme).p(design::space::BLOCK);
        return list.child(loading).into_any_element();
    };
    if places.is_empty() {
        let empty = design::empty_state(
            "chat-unreads-empty",
            "check-check",
            words::ALL_CAUGHT_UP,
            words::NOTHING_FOR_ME,
            ladder,
            theme,
        );
        return list.child(empty).into_any_element();
    }
    let more = chat.unreads.next.is_some().then(|| {
        let more = cx.listener(|chat, _: &ClickEvent, _, cx| chat.more_unreads(cx));
        div().p(design::space::BLOCK).child(
            design::button("chat-unreads-more", words::SHOW_MORE, ladder, theme, more)
                .kind(design::Kind::Quiet),
        )
    });
    let cards: Vec<_> = (places.iter())
        .map(|place| card(chat, place, cx, theme, ladder))
        .collect();
    let titled = (!chat.desk.stacks.is_empty())
        .then(|| section_title(words::UNREAD_SECTION, None, theme, ladder));
    list.children(titled)
        .children(cards)
        .children(more)
        .into_any_element()
}

fn waiting_section(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    if chat.desk.stacks.is_empty() {
        return None;
    }
    let count = words::waiting_count(
        chat.desk.stacks.len(),
        chat.desk.asks_not_waiting_on_asker(),
    );
    Some(
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(section_title(
                words::WAITING_ON_YOU,
                Some(count),
                theme,
                ladder,
            ))
            .child(crate::ui::desk::list(chat, false, cx, theme, ladder)),
    )
}

fn section_title(title: &str, caption: Option<String>, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .pt(design::space::MD)
        .child(design::eyebrow(title.to_owned(), ladder, theme))
        .children(caption.map(|caption| {
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(caption)
        }))
}

fn first_line(text: &str) -> &str {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
}

fn card(
    chat: &Chat,
    place: &UnreadPlace,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let id = place_id(place);
    let room = chat.room_name(&place.channel_id);
    let direct = chat::is_direct(&place.channel_id);
    let (icon, kind, title) = match (place.thread, &place.root) {
        (Some(_), Some(root)) => (
            "message-square",
            words::PLACE_THREAD,
            format!("{room} › {}", first_line(&root.text)),
        ),
        (Some(_), None) => ("message-square", words::PLACE_THREAD, room),
        (None, _) if direct => ("user", words::PLACE_DIRECT, room),
        (None, _) => ("hash", words::PLACE_TIMELINE, room),
    };
    let earlier = place.unread.saturating_sub(place.rows.len() as u64);
    let head = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .pt(design::space::SM)
        .pb(design::space::XS)
        .child(design::icon(icon, ladder.icon_row).text_color(theme.muted))
        .child(
            design::row_words(
                design::row_title(title, ladder, theme).font_weight(FontWeight::MEDIUM),
            )
            .child(design::row_caption(
                words::place_caption(kind, place.unread),
                ladder,
                theme,
            )),
        )
        .when(place.meant > 0, |head| {
            head.child(design::icon("at-sign", ladder.icon_row).text_color(theme.accent))
        })
        .child(design::count(
            format!("{id}-count"),
            place.unread,
            ladder,
            theme,
        ));
    let (room_id, thread, first, last) = (
        place.channel_id.clone(),
        place.thread,
        place.first,
        last_seq(place),
    );
    let to_open = room_id.clone();
    let open = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.open_unread_place(to_open.clone(), first, cx);
        cx.notify();
    });
    let mark = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.mark_unread_places(vec![(room_id.clone(), thread, last)], cx);
    });
    let foot = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(
            design::button(format!("{id}-open"), words::OPEN, ladder, theme, open)
                .kind(design::Kind::Outline)
                .small(),
        )
        .child(
            design::button(format!("{id}-read"), words::MARK_READ, ladder, theme, mark)
                .kind(design::Kind::Quiet)
                .small(),
        );
    let rows: Vec<_> = (place.rows.iter())
        .map(|row| preview(chat, row, cx, theme, ladder))
        .collect();
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_none()
        .mx(design::space::BLOCK)
        .mt(design::space::MD)
        .border_1()
        .border_color(theme.border)
        .rounded(px(10.))
        .bg(theme.background)
        .child(head)
        .when(earlier > 0, |card| {
            card.child(
                div()
                    .px(design::space::BLOCK)
                    .pb(design::space::XXS)
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(words::earlier_unread(earlier)),
            )
        })
        .children(rows)
        .child(foot)
}

fn preview(
    chat: &Chat,
    row: &MsgRow,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let names = chat.names.ready();
    let name = names.map_or_else(
        || crate::names::unnamed(&row.author),
        |names| names.member(&row.author),
    );
    let picture = (row.author.account()).and_then(|account| chat.faces.of(account, cx));
    let head = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(
            div()
                .text_type(ladder.secondary)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(name.clone()),
        )
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(design::clock(row.time)),
        );
    div()
        .flex()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::XXS)
        .child(design::avatar_with(
            &name,
            picture,
            design::size::AVATAR_SM,
            theme,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(head)
                .child(
                    div()
                        .text_type(ladder.body)
                        .text_color(theme.foreground)
                        .line_clamp(3)
                        .child(row.text.clone()),
                ),
        )
}
