//! The Saved tab: a row per saved message, newest saved first, that opens it in its room; its
//! bookmark or its menu takes it out of Saved, and Undo stands in its place until the tab is left.
use conversations_contract::SavedMessage;
use view::design::{Ladder, badge, button};
use view::prelude::*;
use view::{Div, Stateful};

use crate::inbox::Inbox;
use crate::inbox::saved::{RowMenu, SAVED_LIST, SAVED_MENU, Shown};
use crate::inbox::words;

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
    let refused = (desk.saved_refused.clone()).map(|said| {
        design::quiet(words::not_saved(&said), theme)
            .px(design::space::BLOCK)
            .py(design::space::SM)
    });
    let copied = desk.saved_copied.then(|| {
        design::quiet(words::LINK_COPIED, theme)
            .id("desk-saved-copied")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .motion(design::appears())
            .px(design::space::BLOCK)
            .py(design::space::SM)
    });
    let refused = refused.map(IntoElement::into_any_element);
    let refused = refused.or(copied.map(IntoElement::into_any_element));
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
        return scroll.children(refused).child(empty);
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
    let list = list.build().mr(-design::size::SCROLLBAR).children(rows);
    scroll.children(refused).child(list)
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
        desk.open_saved_menu(pointed.clone(), seq, event.position, window, cx)
    });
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
        .min_w(px(0.))
        .child(
            div()
                .flex_none()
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
                .truncate()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(place.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(words::saved_ago(&design::ago(
                    chat.block_time.unwrap_or_default(),
                    saved.saved_at,
                ))),
        );
    let said = match message.deleted {
        true => words::DELETED.to_owned(),
        false => conversations_contract::document::one_line(
            &crate::inbox::saved::without_files(&message.blocks),
            chat.names(),
        ),
    };
    let text = div()
        .text_type(ladder.secondary)
        .line_clamp(2)
        .when(message.deleted, |text| text.text_color(theme.muted))
        .child(said);
    let file = crate::inbox::saved::attached(&message.blocks);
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
        .aria_label(words::saved_label(&author, &place))
        .aria_selected(active)
        .on_mouse_down(MouseButton::Right, menu)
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
    let menu = (desk.saved_menu.as_ref()).map(|menu| row_menu(desk, menu, cx, theme, ladder));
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
    design::menu(SAVED_MENU, words::SAVED_ACTIONS, menu.at, theme)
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
