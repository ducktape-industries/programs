//! A pane's messages while they are read, as the SDK's static shapes, laid out as the rows that
//! replace them on the desktop and the phone: a room's at its foot, a thread's from its top.
use view::design::placeholder::{self, CAPTION, ROWS, TITLE};
use view::design::{Ladder, Type};
use view::prelude::*;
use view::{Div, Stateful};

use crate::words;
use crate::{Conversation, Pane};

pub(crate) fn messages(chat: &Conversation, pane: Pane, theme: &Theme) -> Stateful<Div> {
    let fill = theme.surface_raised;
    let body = Type::size(design::text::BODY);
    let (id, label) = loading(pane);
    placeholder::region(id, label)
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .when(pane == Pane::Timeline, |rows| rows.justify_end())
        .overflow_hidden()
        .children((0..ROWS).map(move |_| {
            if chat.full_width {
                let lines = div()
                    .w_full()
                    .px(design::space::BLOCK)
                    .pt(design::space::XL)
                    .child(placeholder::line(body, TITLE, fill))
                    .child(placeholder::line(body, CAPTION, fill));
                return super::full::in_column(chat, lines.into_any_element());
            }
            div()
                .flex()
                .gap(design::space::MD)
                .px(design::space::LG)
                .pt(design::space::SM + design::space::XXS)
                .pb(design::space::HAIR)
                .child(
                    placeholder::bar(fill)
                        .size(super::message::FACE)
                        .rounded(design::space::XS),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(design::space::XS)
                        .child(placeholder::line(body, TITLE, fill))
                        .child(placeholder::line(body, CAPTION, fill)),
                )
                .into_any_element()
        }))
}

pub(crate) fn phone_messages(
    pane: Pane,
    full_width: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let fill = theme.surface_raised;
    let ladder = *ladder;
    let (id, label) = loading(pane);
    placeholder::region(id, label)
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .when(pane == Pane::Timeline, |rows| rows.justify_end())
        .overflow_hidden()
        .children((0..ROWS).map(move |_| {
            if full_width {
                return div()
                    .w_full()
                    .px(design::space::BLOCK)
                    .pt(design::space::BLOCK)
                    .child(placeholder::line(ladder.caption, TITLE, fill))
                    .child(placeholder::line(ladder.body, CAPTION, fill));
            }
            div()
                .w_full()
                .flex()
                .gap(design::space::MD)
                .px(design::space::BLOCK)
                .pt(design::space::MD)
                .pb(design::space::HAIR)
                .child(
                    div()
                        .w(ladder.avatar.side)
                        .flex_none()
                        .child(placeholder::face(ladder.avatar, fill)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(placeholder::line(ladder.caption, TITLE, fill))
                        .child(placeholder::line(ladder.body, CAPTION, fill)),
                )
        }))
}

fn loading(pane: Pane) -> (&'static str, &'static str) {
    match pane {
        Pane::Timeline => ("chat-messages-loading", words::LOADING_MESSAGES),
        Pane::Thread(_) => ("chat-replies-loading", words::LOADING_THREAD),
    }
}
