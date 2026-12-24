//! Words at their whole width (`Given::full_width`), under a finger and a pointer alike: the reader's
//! own in a soft box at the right with what is beside them at its left, anyone else's from edge to
//! edge under a small face and a name, and under a pointer all of it in a column one can read along.
use chat_contract::Principal;
use fence_view::Stance;
use view::design::{Face, Ladder, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::message;
use crate::message::ChatMessage;
use crate::{Conversation, Pane};

pub(super) const ASIDE: Rems = design::rem(40.);
pub(super) const FACE: Face = Face::of(design::height::AVATAR_SM as f32);
pub(crate) const COLUMN: Rems = design::rem(768.);

pub(crate) fn is_own(chat: &Conversation, message: &ChatMessage) -> bool {
    let is_mine = chat.me().is_some_and(|me| me == message.from);
    let is_said = message.system.is_none() && !message.joined;
    chat.full_width && is_mine && is_said
}

pub(super) fn edge(chat: &Conversation, pane: Pane) -> Rems {
    match chat.on_thread_shade(pane) {
        true => space::LG,
        false => space::BLOCK,
    }
}

pub(super) fn aside(theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .min_w(ASIDE)
        .flex_none()
        .pb(space::XXS)
        .flex()
        .items_center()
        .justify_end()
        .gap(space::XS)
        .text_type(ladder.caption)
        .text_color(theme.muted)
}

pub(super) fn unsent(
    chat: &Conversation,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    match message::in_flight(chat, message, theme) {
        Some(_) => None,
        None => message::delivery(chat, message, cx, theme, ladder),
    }
}

pub(super) fn own(message: &str, said: Vec<AnyElement>, aside: Div, theme: &Theme) -> Div {
    let words = div()
        .id(format!("chat-message-{message}-own"))
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(space::XXS)
        .px(space::LG)
        .py(space::SM)
        .bg(theme.surface_raised)
        .children(said);
    div()
        .max_w_full()
        .flex()
        .items_end()
        .gap(space::SM)
        .child(aside)
        .child(words)
}

pub(super) fn still_face(chat: &Conversation, author: &Principal, theme: &Theme) -> AnyElement {
    let face = design::face(chat.faces().by(author), FACE, theme);
    let network = chat.names().network(author);
    design::network_badge(face, network, FACE.side, theme).into_any_element()
}

pub(super) fn margin(message: &str, mark: AnyElement, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id(format!("chat-message-{message}-margin"))
        .absolute()
        .top(space::XXS)
        .right(space::HAIR)
        .child(super::message::beside_the_first_line(mark, ladder))
}

pub(super) fn stance(chat: &Conversation) -> Stance {
    match chat.full_width {
        true => Stance::Filled,
        false => Stance::Boxed,
    }
}

pub(super) fn set_off(chat: &Conversation, drawn: AnyElement) -> AnyElement {
    match chat.full_width {
        true => div().my(space::XXS).child(drawn).into_any_element(),
        false => drawn,
    }
}

pub(super) fn in_column(chat: &Conversation, drawn: AnyElement) -> AnyElement {
    if !chat.full_width {
        return drawn;
    }
    let column = div().w_full().max_w(COLUMN).child(drawn);
    let row = div().w_full().flex().justify_center();
    row.child(column).into_any_element()
}
