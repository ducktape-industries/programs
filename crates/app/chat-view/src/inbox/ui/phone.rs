//! The Inbox on a phone: the threads waiting on the reader as a page over Chat's rooms, and a
//! picked thread's asks as a page of cards turned one at a time over it.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use super::{answer_bar, card_body, face, open_thread, turn_bar};
use crate::inbox::words;
use crate::inbox::{Inbox, Moved};

pub(super) fn card_screen(
    desk: &Inbox,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let stack = desk.selected_stack();
    let card = stack.and_then(|stack| stack.cards.get(desk.card));
    let (Some(stack), Some(card)) = (stack, card) else {
        let nav = design::Nav::back(1, back);
        return super::list_page(desk, nav, cx, theme, ladder);
    };
    let key = format!("desk-{}", stack.key());
    let page = design::page(
        "desk-card-page",
        stack.title(),
        design::Nav::back(1, back),
        ladder,
        theme,
    )
    .caption(words::ask_of(desk.card, stack.cards.len()));
    let picture = desk.faces.of(stack.from, cx);
    let asker = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(face(
            &stack.author,
            stack.agent,
            picture,
            ladder.avatar,
            theme,
        ))
        .child(
            div()
                .flex_none()
                .text_type(ladder.secondary)
                .font_weight(view::FontWeight::MEDIUM)
                .child(stack.author.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(stack.place()),
        )
        .child(open_thread(stack, card, &key, cx, theme, ladder));
    let body = div()
        .id("desk-card-body")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .px(design::space::LG)
        .py(design::space::LG)
        .child(asker)
        .children(card_body(desk, stack, &key, cx, theme, ladder));
    let foot = div()
        .flex()
        .flex_col()
        .gap(design::space::MD)
        .px(design::space::LG)
        .py(design::space::MD)
        .border_t_1()
        .border_color(theme.border)
        .children(answer_bar(desk, stack, &key, cx, theme, ladder))
        .children(turn_bar(desk, stack, &key, cx, theme, ladder));
    page.child(body).child(foot).into_any_element()
}

pub(crate) fn render(desk: &Inbox, cx: &mut Context<Inbox>) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &design::TOUCH;
    let open = desk.card_open;
    let shown = match open {
        true => {
            let back = cx.listener(|desk, _: &ClickEvent, _, cx| {
                desk.close_desk_card();
                cx.notify();
            });
            card_screen(desk, back, cx, &theme, ladder)
        }
        false => {
            let back = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Moved::Closed));
            super::list_page(desk, design::Nav::back(1, back), cx, &theme, ladder)
        }
    };
    div()
        .id("desk-view")
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .on_back(
            cx.listener(|desk, _: &BackEvent, _, cx| match desk.card_open {
                true => {
                    desk.close_desk_card();
                    cx.notify();
                }
                false => cx.emit(Moved::Closed),
            }),
        )
        .child(shown)
}
