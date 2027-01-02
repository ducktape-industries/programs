//! The messages the reader saved: a row each that opens the message where it stands. Its bookmark or its
//! menu takes it out of Saved, and Undo stands in its place until the page is left. An embedder that
//! titles the page draws its head.
use conversations_contract::SavedMessage;
use view::accesskit::Action;
use view::design::{Ladder, Nav, badge, button, space};
use view::prelude::*;
use view::{Div, FontWeight, Point, Stateful};

use super::Back;
use crate::saved_page::{LIST, MENU, RowMenu, Shown, attached, place, without_files};
use crate::{Conversation, words};

type Cx<'a, 'b> = &'a mut Context<'b, Conversation>;

pub(crate) fn render(chat: &Conversation, cx: Cx) -> (AnyElement, Option<Back>) {
    let theme = *cx.global::<Theme>();
    let ladder = &chat.layout.ladder;
    let told = answered(chat, cx, &theme, ladder);
    let list = list(chat, cx, &theme, ladder);
    let screen = match chat.titled {
        true => div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .children(told)
            .child(list)
            .into_any_element(),
        false => design::page("saved", words::SAVED_MESSAGES, Nav::Child, ladder, &theme)
            .children(told)
            .child(list)
            .into_any_element(),
    };
    let page = &chat.saved_page;
    let refused = page.refused.clone().map(design::Said::alert);
    let screen = div()
        .id("chat-root")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .role(Role::Group)
        .aria_label(words::SAVED_MESSAGES)
        .child(screen)
        .child(page.refusals.tells("saved-told-refused", refused, cx))
        .into_any_element();
    let screen = with_menu(chat, screen, cx, &theme, ladder);
    let screen = div().id("chat").size_full().child(screen);
    (screen.into_any_element(), None)
}

fn answered(chat: &Conversation, cx: Cx, theme: &Theme, ladder: &Ladder) -> Option<Div> {
    let line = div()
        .px(space::BLOCK)
        .py(space::SM)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted);
    if let Some(said) = chat.saved_page.refused.clone() {
        let dismiss = cx.listener(|chat, _: &(), _, cx| chat.dismiss_saved_refused(cx));
        let id = "saved-refused";
        let line = design::goes_line(id, said.clone(), said, line, ladder, theme, dismiss);
        return Some(line);
    }
    let answered = chat.saved_page.answers.of(&words::LINK_COPIED, cx)?;
    let line = line.child(words::LINK_COPIED);
    design::done_line(words::LINK_COPIED, answered, line, theme)
}

fn list(chat: &Conversation, cx: Cx, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let scroll = div()
        .id("saved-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(space::LG);
    let page = &chat.saved_page;
    if let Some(refusal) = page.failed() {
        let retry = cx.listener(|chat, _: &ClickEvent, _, cx| {
            chat.read_saved_page(cx);
            cx.notify();
        });
        let sentence = design::sentence(refusal);
        return scroll.child(design::refused("saved", sentence, ladder, theme, retry));
    }
    if let Some(nobody) = chat.nobody() {
        let what = words::WHAT_YOU_SAVED;
        return scroll.child(nobody.screen("saved-nobody", "bookmark", &what, ladder, theme, cx));
    }
    let shown = page.shown();
    if shown.is_empty() {
        let empty = match page.is_read() {
            false => design::coming("saved-loading", words::LOADING_SAVED, ladder, theme)
                .rows(design::Lead::Face, design::placeholder::PAGE)
                .build()
                .into_any_element(),
            true => design::empty_state(
                "saved-empty",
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
    let list = design::composite(LIST, Role::ListBox, words::SAVED_MESSAGES)
        .active(page.cursor, shown.len())
        .on_move(cx.processor(|chat, at: usize, _, cx| chat.walk_saved_to(at, cx)))
        .on_press(cx.listener(|chat, press: &design::Press, _, cx| {
            chat.open_saved_at(press.index, cx);
        }));
    let items = list.items();
    let rows: Vec<AnyElement> = (shown.into_iter().enumerate())
        .map(|(at, shown)| {
            let at = (at, at == page.cursor);
            let row = match shown {
                Shown::Kept(saved) => saved_row(chat, saved, at, &items, cx, theme, ladder),
                Shown::Removed(saved) => removed_row(saved, at, &items, cx, theme, ladder),
            };
            div()
                .id(format!("saved-{}-place", shown.saved().message.message_id))
                .w_full()
                .motion(design::folds())
                .child(row)
                .into_any_element()
        })
        .collect();
    let keys = cx.listener(|chat, event: &KeyDownEvent, window, cx| {
        if design::asks_for_menu(&event.keystroke) {
            chat.asks_for_saved_menu(window, cx);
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
    chat: &Conversation,
    saved: &SavedMessage,
    (at, active): (usize, bool),
    items: &design::Items,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let message = &saved.message;
    let id = message.message_id.clone();
    let key = format!("saved-{id}");
    let author = chat.names().member(&message.author);
    let face = design::face(chat.faces().by(&message.author), ladder.avatar, theme);
    let place = chat.place_title(&place(saved));
    let pointed = id.clone();
    let menu = cx.listener(move |chat, event: &MouseDownEvent, window, cx| {
        chat.open_saved_menu(pointed.clone(), Some(event.position), window, cx)
    });
    let asked = id.clone();
    let shows = cx.listener(move |chat, _: &(), window, cx| {
        chat.open_saved_menu(asked.clone(), None, window, cx)
    });
    let placed = cx.listener(|chat, bounds: &Bounds<Pixels>, window, cx| {
        chat.place_saved_menu(*bounds, window, cx)
    });
    let menu_over_it = (chat.saved_page.menu.as_ref()).filter(|menu| menu.message_id == id);
    let waits = menu_over_it.is_some_and(|menu| menu.at.is_none());
    let is_under_its_menu = menu_over_it.is_some();
    let since = saved.saved_at;
    let unsave = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.unsave(&id, cx));
    let raised = theme.surface_raised;
    let head = div()
        .flex()
        .items_center()
        .gap(space::XS)
        .map(|head| design::wraps(head, ladder))
        .min_w(px(0.))
        .child(
            div()
                .when(!ladder.narrow, Styled::flex_none)
                .text_type(ladder.body)
                .font_weight(FontWeight::MEDIUM)
                .child(author.clone()),
        )
        .when(
            crate::message::agent(chat.names(), &message.author),
            |head| {
                head.child(badge(
                    format!("{key}-agent"),
                    words::IS_AN_AGENT,
                    ladder,
                    theme.foreground,
                    theme.surface_raised,
                ))
            },
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .map(|words| design::one_line(words, ladder))
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(place.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(design::aged("ago", since, words::saved_ago)),
        );
    let said = match message.deleted {
        true => words::DELETED_SINCE.to_owned(),
        false => {
            let said = without_files(&message.blocks);
            conversations_contract::document::one_line(&said, chat.names())
        }
    };
    let file = attached(&message.blocks);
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
            .gap(space::XXS)
            .text_type(ladder.secondary)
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
    let row = design::row(key, ladder, theme)
        .when_some(chat.saved_link(saved), |row, address| row.resource(address))
        .items_start()
        .gap(space::MD)
        .py(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .bg(match active {
            true => theme.surface_raised,
            false => theme.background,
        })
        .hover(move |style| style.bg(raised))
        .map(|row| design::under_its_menu(row, is_under_its_menu, raised))
        .aria_label(named)
        .aria_description(heard)
        .aria_selected(active)
        .on_mouse_down(MouseButton::Right, menu)
        .on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
            shows(&(), window, app)
        })
        .when(waits, |row| {
            row.relative().child(
                sensor("saved-menu-anchor", div().size_full())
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
                .gap(space::HAIR)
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
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = saved.message.message_id.clone();
    let key = format!("saved-{id}-removed");
    let undo = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.undo_unsave(&id, cx));
    let undo = button(format!("{key}-undo"), words::UNDO, ladder, theme, undo)
        .kind(design::Kind::Quiet)
        .small();
    let row = design::row(key, ladder, theme)
        .items_center()
        .gap(space::SM)
        .py(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .motion(design::fades_in())
        .aria_label(words::REMOVED_FROM_SAVED)
        .aria_selected(active)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_color(theme.muted)
                .child(words::REMOVED_FROM_SAVED),
        )
        .child(undo);
    items.item(at, row, Role::ListBoxOption).into_any_element()
}

fn with_menu(
    chat: &Conversation,
    screen: AnyElement,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let menu = (chat.saved_page.menu.as_ref())
        .and_then(|menu| Some(row_menu(chat, menu, menu.at?, cx, theme, ladder)));
    let close = cx.listener(|chat, _: &(), window, cx| chat.close_saved_menu(window, cx));
    modal_overlay("saved-menu-overlay", words::SAVED_ACTIONS, screen, menu)
        .on_dismiss(close)
        .into_any_element()
}

fn row_menu(
    chat: &Conversation,
    menu: &RowMenu,
    at: Point<Pixels>,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> design::Menu {
    let takes = |does: fn(&mut Conversation, &str, &mut Context<Conversation>)| {
        let id = menu.message_id.clone();
        cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.close_saved_menu(window, cx);
            does(chat, &id, cx);
        })
    };
    let open = takes(Conversation::open_saved);
    let copy = takes(Conversation::copy_saved_link);
    let remove = takes(Conversation::unsave);
    let shown = chat.saved_page.shown();
    let row = (shown.iter()).find(|row| row.saved().message.message_id == menu.message_id);
    let place = row.map(|row| chat.place_title(&place(row.saved())));
    let opens = words::open_in_place(&place.unwrap_or_default());
    design::menu(MENU, words::SAVED_ACTIONS, at, theme)
        .active(menu.active)
        .on_move(cx.processor(|chat, index: usize, _, cx| chat.move_in_saved_menu(index, cx)))
        .item(
            design::menu_item("saved-menu/open", opens, ladder, theme, open).icon("message-square"),
        )
        .item(
            design::menu_item(
                "saved-menu/copy-link",
                words::COPY_MESSAGE_LINK,
                ladder,
                theme,
                copy,
            )
            .icon("message-square-share"),
        )
        .item(
            design::menu_item(
                "saved-menu/remove",
                words::REMOVE_FROM_SAVED,
                ladder,
                theme,
                remove,
            )
            .icon("bookmark-minus"),
        )
}
