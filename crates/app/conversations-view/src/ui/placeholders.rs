//! A pane's messages while they are read, as the SDK's static shapes, laid out as the rows that
//! replace them on the desktop and the phone: a room's at its foot, a thread's from its top. A frame
//! that is as tall as what it holds has none, since the composer under them would move twice.
use view::design::placeholder::{self, CAPTION, ROWS, TITLE};
use view::design::{Ladder, Type};
use view::prelude::*;
use view::{Div, Stateful};

use super::columns::Head;
use crate::threads_open::ListFit;
use crate::words;
use crate::{Conversation, Pane};

pub(crate) fn messages(
    chat: &Conversation,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let fill = theme.surface_raised;
    let face = Head::of(chat, pane, ladder).face.side;
    let body = Type::size(design::text::BODY);
    let (id, label) = loading(pane);
    let shapes = div().children((0..shapes(chat, pane)).map(move |_| {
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
            .child(placeholder::bar(fill).size(face).rounded(design::space::XS))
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
    }));
    held(pane, placeholder::region(id, label, shapes))
}

pub(crate) fn phone_messages(
    chat: &Conversation,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let fill = theme.surface_raised;
    let ladder = *ladder;
    let face = Head::of(chat, pane, &ladder).face;
    let (id, label) = loading(pane);
    let shapes = div().children((0..shapes(chat, pane)).map(move |_| {
        if chat.full_width {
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
                    .w(face.side)
                    .flex_none()
                    .child(placeholder::face(face, fill)),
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
    }));
    held(pane, placeholder::region(id, label, shapes))
}

// A card is as tall as what it shows, and how tall its message is stands once it is read: until
// then it takes no room, so what is around it moves once.
pub(crate) fn card() -> Stateful<Div> {
    let (id, label) = loading(Pane::Timeline);
    placeholder::region(id, label, div())
}

fn held(pane: Pane, shapes: Stateful<Div>) -> Stateful<Div> {
    shapes
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .when(pane == Pane::Timeline, |shapes| shapes.justify_end())
        .overflow_hidden()
}

fn shapes(chat: &Conversation, pane: Pane) -> usize {
    match chat.list_fit(pane) {
        ListFit::Shrinks => 0,
        ListFit::Fill | ListFit::Capped(_) | ListFit::Boxed | ListFit::Whole => ROWS,
    }
}

fn loading(pane: Pane) -> (&'static str, Words) {
    match pane {
        Pane::Timeline => ("chat-messages-loading", words::LOADING_MESSAGES),
        Pane::Thread(_) => ("chat-replies-loading", words::LOADING_THREAD),
    }
}
