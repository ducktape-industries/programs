//! The Saved tab: a row per saved message, newest saved first, that opens it in its room; its
//! bookmark or its menu takes it out of Saved, and Undo stands in its place until the tab is left.
use conversations_contract::SavedMessage;
use view::accesskit::Action;
use view::design::{Ladder, badge, button};
use view::prelude::*;
use view::{Div, Point, Stateful};

use crate::inbox::Inbox;
use crate::inbox::saved::{RowMenu, SAVED_LIST, SAVED_MENU, Shown};
use crate::inbox::words;

pub(crate) fn told(desk: &Inbox, cx: &App) -> Stateful<Div> {
    let refused = desk.saved_refused.as_deref();
    let refused = refused.map(|said| design::Said::alert(words::not_saved(said)));
    desk.refusals.tells("desk-told-refused", refused, cx)
}

pub(crate) fn answered(
    desk: &Inbox,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let line = div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted);
    if let Some(said) = desk.saved_refused.as_deref() {
        let said = words::not_saved(said);
        let dismiss = cx.listener(|desk, _: &ClickEvent, _, cx| desk.dismiss_refused(cx));
        let id = "desk-saved-refused";
        return Some(design::stays_line(id, said, line, ladder, theme, dismiss));
    }
    let times = desk.answers.of(words::LINK_COPIED, cx)?;
    let line = line.child(words::LINK_COPIED);
    Some(design::done_line(words::LINK_COPIED, times, line, theme))
}

pub(crate) fn list(
    desk: &Inbox,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let scroll = div()
        .id("desk-saved-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(design::space::LG);
    if let Some(refusal) = desk.saved.failed() {
        let retry = cx.listener(|desk, _: &ClickEvent, _, cx| {
            desk.read_saved(cx);
            cx.notify();
        });
        let sentence = design::sentence(refusal);
        return scroll.child(design::refused(
            "desk-saved",
            sentence,
            ladder,
            theme,
            retry,
        ));
    }
    if let Some(nobody) = desk.chat().read(crate::Chat::nobody) {
        let what = words::WHAT_YOU_SAVED;
        return scroll.child(nobody.screen("desk-nobody", "bookmark", what, ladder, theme));
    }
    let shown = desk.saved_shown();
    if shown.is_empty() {
        let loading = desk.saved.ready().is_none();
        let empty = match loading {
            true => design::waiting("desk-saved-loading", words::LOADING_SAVED, theme)
                .p(design::space::BLOCK)
                .into_any_element(),
            false => design::empty_state(
                "desk-saved-empty",
                "bookmark",
                words::NOTHING_SAVED,
                words::NOTHING_SAVED_DETAIL,
                ladder,
                theme,
            )
            .into_any_element(),
        };
        return scroll.child(empty);
    }
    let count = shown.len();
    let list = design::composite(SAVED_LIST, Role::ListBox, words::SAVED_MESSAGES)
        .active(desk.saved_cursor, count)
        .on_move(cx.processor(|desk, at: usize, _, cx| {
            desk.saved_cursor = at;
            cx.notify();
        }))
        .on_press(cx.listener(|desk, press: &design::Press, _, cx| {
            desk.open_saved_at(press.index, cx);
            cx.notify();
        }));
    let items = list.items();
    let rows: Vec<AnyElement> = (shown.iter().enumerate())
        .map(|(at, shown)| {
            let active = at == desk.saved_cursor;
            let (saved, row) = match shown {
                Shown::Kept(saved) => {
                    let row = saved_row(desk, saved, (at, active), &items, cx, theme, ladder);
                    (saved, row)
                }
                Shown::Removed(saved) => {
                    let row = removed_row(saved, (at, active), &items, cx, theme, ladder);
                    (saved, row)
                }
            };
            let room = crate::place::of(&saved.message);
            div()
                .id(format!("desk-saved-{room}-{}-place", saved.message.seq))
                .w_full()
                .motion(design::folds())
                .child(row)
                .into_any_element()
        })
        .collect();
    let keys = cx.listener(|desk, event: &KeyDownEvent, window, cx| {
        if design::asks_for_menu(&event.keystroke) {
            desk.asks_for_saved_menu(window, cx);
        }
    });
    let list = list
        .build()
        .on_key_down(keys)
        .mr(-design::bar_room(ladder.touch))
        .children(rows);
    scroll.child(list)
}

fn saved_row(
    desk: &Inbox,
    saved: &SavedMessage,
    (at, active): (usize, bool),
    items: &design::Items,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let message = &saved.message;
    let (room, seq) = (crate::place::of(message), message.seq);
    let key = format!("desk-saved-{room}-{seq}");
    let chat = desk.chat();
    let chat = chat.get();
    let author = chat.names().member(&message.author);
    let agent = crate::names::agent(chat.names(), &message.author);
    let face = design::face(chat.faces().by(&message.author), ladder.avatar, theme);
    let place = chat.room_name(&room);
    let pointed = room.clone();
    let menu = cx.listener(move |desk, event: &MouseDownEvent, window, cx| {
        desk.open_saved_menu(pointed.clone(), seq, Some(event.position), window, cx)
    });
    let asked = room.clone();
    let shows = cx.listener(move |desk, _: &(), window, cx| {
        desk.open_saved_menu(asked.clone(), seq, None, window, cx)
    });
    let placed = cx.listener(|desk, bounds: &Bounds<Pixels>, window, cx| {
        desk.place_saved_menu(*bounds, window, cx)
    });
    let menu_over_it =
        (desk.saved_menu.as_ref()).filter(|menu| menu.room == room && menu.seq == seq);
    let waits = menu_over_it.is_some_and(|menu| menu.at.is_none());
    let is_under_its_menu = menu_over_it.is_some();
    let since = saved.saved_at;
    let taken = room.clone();
    let unsave = cx.listener(move |desk, _: &ClickEvent, _, cx| {
        desk.unsave(&taken, seq, cx);
        cx.notify();
    });
    let theme_copy = *theme;
    let head = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .map(|head| design::wraps(head, ladder))
        .min_w(px(0.))
        .child(
            div()
                .when(!ladder.narrow, Styled::flex_none)
                .text_type(ladder.body)
                .font_weight(view::FontWeight::MEDIUM)
                .child(author.clone()),
        )
        .when(agent, |head| {
            head.child(badge(
                format!("{key}-agent"),
                words::AGENT,
                ladder,
                theme.foreground,
                theme.surface_raised,
            ))
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .map(|words| design::one_line(words, ladder))
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(place.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(design::aged("ago", since, words::saved_ago)),
        );
    let said = match message.deleted {
        true => words::DELETED.to_owned(),
        false => conversations_contract::document::one_line(
            &crate::inbox::saved::without_files(&message.blocks),
            chat.names(),
        ),
    };
    let file = crate::inbox::saved::attached(&message.blocks);
    let ago = cx.timed(move |now| design::ago_in_words(now, since));
    let ago = ago.unwrap_or_else(|| design::ago_in_words(since, since));
    let named = words::saved_label(&author, &place, &ago);
    let heard = words::saved_words(&said, file.as_deref());
    let text = div()
        .text_type(ladder.secondary)
        .line_clamp(2)
        .when(message.deleted, |text| text.text_color(theme.muted))
        .child(said);
    let foot = file.map(|name| {
        div()
            .flex()
            .items_center()
            .gap(design::space::XXS)
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(design::icon("file", ladder.icon_row))
            .child(name)
    });
    let unsave = design::icon_button(
        format!("{key}-unsave"),
        design::icon("bookmark-check", ladder.icon),
        words::REMOVE_FROM_SAVED,
        ladder,
        theme,
        unsave,
    );
    let row = design::row(key.clone(), ladder, theme)
        .when_some(desk.saved_link(&room, seq), |row, address| {
            row.resource(address)
        })
        .items_start()
        .gap(design::space::MD)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .cursor_pointer()
        .bg(match active {
            true => theme.surface_raised,
            false => theme.background,
        })
        .hover(move |style| style.bg(theme_copy.surface_raised))
        .map(|row| design::under_its_menu(row, is_under_its_menu, theme.surface_raised))
        .aria_label(named)
        .aria_description(heard)
        .aria_selected(active)
        .on_mouse_down(MouseButton::Right, menu)
        .on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
            shows(&(), window, app)
        })
        .when(waits, |row| {
            row.relative().child(
                sensor("desk-saved-menu-anchor", div().size_full())
                    .absolute()
                    .inset_0()
                    .on_bounds(placed),
            )
        })
        .child(design::lead(face))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(design::space::HAIR)
                .child(head)
                .child(text)
                .children(foot),
        )
        .child(unsave);
    items.item(at, row, Role::ListBoxOption).into_any_element()
}

fn removed_row(
    saved: &SavedMessage,
    (at, active): (usize, bool),
    items: &design::Items,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (room, seq) = (crate::place::of(&saved.message), saved.message.seq);
    let key = format!("desk-saved-{room}-{seq}-removed");
    let undo = cx.listener(move |desk, _: &ClickEvent, _, cx| {
        desk.undo_unsave(&room, seq, cx);
        cx.notify();
    });
    let undo = button(format!("{key}-undo"), words::UNDO, ladder, theme, undo)
        .kind(design::Kind::Quiet)
        .small();
    let row = design::row(key, ladder, theme)
        .items_center()
        .gap(design::space::SM)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .motion(design::fades_in())
        .aria_label(words::REMOVED)
        .aria_selected(active)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_color(theme.muted)
                .child(words::REMOVED),
        )
        .child(undo);
    items.item(at, row, Role::ListBoxOption).into_any_element()
}

pub(crate) fn over(
    desk: &Inbox,
    screen: AnyElement,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let menu = (desk.saved_menu.as_ref())
        .and_then(|menu| Some(row_menu(desk, menu, menu.at?, cx, theme, ladder)));
    let close = cx.listener(|desk, _: &(), window, cx| desk.close_saved_menu(window, cx));
    modal_overlay(
        "desk-saved-menu-overlay",
        words::SAVED_ACTIONS,
        screen,
        menu,
    )
    .on_dismiss(close)
    .into_any_element()
}

fn row_menu(
    desk: &Inbox,
    menu: &RowMenu,
    at: Point<Pixels>,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> design::Menu {
    let seq = menu.seq;
    let room = menu.room.clone();
    let open = cx.listener(move |desk, _: &ClickEvent, window, cx| {
        desk.close_saved_menu(window, cx);
        desk.open_in_chat(&room, seq, cx);
    });
    let room = menu.room.clone();
    let copy = cx.listener(move |desk, _: &ClickEvent, window, cx| {
        desk.close_saved_menu(window, cx);
        desk.copy_saved_link(&room, seq, cx);
    });
    let room = menu.room.clone();
    let remove = cx.listener(move |desk, _: &ClickEvent, window, cx| {
        desk.close_saved_menu(window, cx);
        desk.unsave(&room, seq, cx);
    });
    let place = desk.chat().get().room_name(&menu.room);
    design::menu(SAVED_MENU, words::SAVED_ACTIONS, at, theme)
        .active(menu.active)
        .on_move(cx.processor(|desk, index: usize, _, cx| desk.move_in_saved_menu(index, cx)))
        .item(
            design::menu_item(
                "desk-saved-menu/open",
                words::open_in(&place),
                ladder,
                theme,
                open,
            )
            .icon("message-square"),
        )
        .item(
            design::menu_item(
                "desk-saved-menu/copy-link",
                words::COPY_LINK,
                ladder,
                theme,
                copy,
            )
            .icon("link"),
        )
        .item(
            design::menu_item(
                "desk-saved-menu/remove",
                words::REMOVE_FROM_SAVED,
                ladder,
                theme,
                remove,
            )
            .icon("bookmark-minus"),
        )
}
