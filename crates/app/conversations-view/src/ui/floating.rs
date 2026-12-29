//! Words over a screen that is not their own (`Given::floats`): each message whole in one slab with
//! all that stands under it, the reader's own at the right and in the other ink. No name, time or
//! day is drawn beside them: who hears the row is told each.
use conversations_contract::frame::CLEAR_OF_THE_EDGES;
use view::design::{Afloat, Ladder, space};
use view::prelude::*;
use view::{Div, Rems, Stateful, relative};

use super::{full, message};
use crate::markup::Part;
use crate::message::ChatMessage;
use crate::{Conversation, Pane};

pub(super) const CLEAR: Rems = design::rem(CLEAR_OF_THE_EDGES as f64);
pub(super) const BETWEEN: Rems = space::SM;
/// The room over and under what stands in a slab; `space::LG` is at its sides.
pub(super) const OVER_AND_UNDER: Rems = design::rem(9.);
const OWN_AT_MOST: f32 = 0.84;

/// What is left to keep clear at the right of rows whose bar takes its own room there.
pub(super) fn clear_beside_the_bar(ladder: &Ladder) -> Rems {
    match ladder.touch {
        true => CLEAR,
        false => Rems(0.),
    }
}

/// What the reader writes in, clear of what the embedder draws beside and over it. An embedder that
/// draws over it is told how tall it stands.
pub(super) fn beside_the_embedders(
    chat: &Conversation,
    field: AnyElement,
    cx: &mut Context<Conversation>,
) -> Div {
    let left = chat.room_left;
    let clear = |pixels: u16| design::rem(f64::from(pixels));
    let tells = (left.over > 0).then(|| {
        let stands = cx.listener(
            |chat: &mut Conversation, field: &Bounds<Pixels>, window, cx| {
                let height = field.size.height / window.rem_size() * design::ROOT as f32;
                chat.tell_the_field(height.round() as u16, cx);
            },
        );
        let measured = view::sensor("chat-room-field", div().size_full()).on_bounds(stands);
        div().absolute().inset_0().child(measured)
    });
    let field = div().relative().child(field).children(tells);
    div()
        .pt(clear(left.over))
        .pl(clear(left.left))
        .pr(clear(left.right))
        .child(field)
}

pub(super) fn ground(chat: &Conversation, message: &ChatMessage, screen: &Theme) -> Afloat {
    match full::is_own(chat, message) {
        true => Afloat::in_the_other_ink(screen),
        false => Afloat::over(screen),
    }
}

/// A message's parts, drawn in the theme of its ground, and what a press on it lands on.
pub(super) struct Drawn {
    pub(super) said: Vec<(Part, AnyElement)>,
    pub(super) under: Vec<AnyElement>,
    pub(super) pressed_by: Option<Stateful<Div>>,
}

pub(super) fn message(
    chat: &Conversation,
    (message, pane): (&ChatMessage, Pane),
    afloat: &Afloat,
    drawn: Drawn,
    cx: &mut Context<Conversation>,
    ladder: &Ladder,
) -> Div {
    let theme = &afloat.theme;
    let is_own = full::is_own(chat, message);
    let unsent = is_own
        .then(|| full::unsent(chat, message, cx, theme, ladder))
        .flatten();
    let sending = is_own
        .then(|| message::in_flight(chat, message, theme))
        .flatten();
    let seq = message.seq;
    let has_the_menu = chat.has_the_menu((pane, seq)) && !message.deleted && seq > 0;
    let is_ranged = chat.copy.is_some_and(|range| range.holds(pane, seq));
    let is_chosen = has_the_menu || is_ranged || chat.marked_as_linked(pane, seq);
    let hugs = |part: &Part| matches!(part, Part::Words | Part::Mark);
    let fills = drawn.said.iter().any(|(part, _)| !hugs(part));
    let words = full::parts(drawn.said, full::between(chat, message));
    let slab = in_a_slab(format!("chat-message-{}-slab", message.id), afloat)
        .relative()
        .flex_col()
        .gap(space::XXS)
        .when(is_chosen, |slab| slab.border_color(theme.accent))
        .children(drawn.pressed_by)
        .child(words)
        .children(drawn.under)
        .children(unsent)
        .children(sending.map(full::in_the_lower_edge));
    let slab = match (is_own, fills) {
        (true, false) => slab.max_w(relative(OWN_AT_MOST)),
        (true, true) => slab.w(relative(OWN_AT_MOST)),
        (false, false) => slab.max_w_full(),
        (false, true) => slab.w_full(),
    };
    let row = div().w_full().min_w(px(0.)).flex().flex_col();
    let row = match is_own {
        true => row.items_end(),
        false => row.items_start(),
    };
    row.child(slab)
}

pub(super) fn in_a_slab(id: String, afloat: &Afloat) -> Stateful<Div> {
    let slab = div().id(id).min_w(px(0.)).flex();
    afloat.slab(slab.px(space::LG).py(OVER_AND_UNDER))
}

/// `shown` in a slab where rows would stand; as it is where nothing floats.
pub(super) fn on_its_ground(
    chat: &Conversation,
    pane: Pane,
    shown: impl IntoElement,
    screen: &Theme,
) -> AnyElement {
    if !chat.floats {
        return shown.into_any_element();
    }
    let slab = in_a_slab("chat-floating".to_owned(), &Afloat::over(screen));
    let slab = slab.w_full().flex_col().child(shown);
    let row = full::inset(div(), chat, pane).pt(BETWEEN);
    row.child(slab).into_any_element()
}
