//! Words over a screen that is not their own, on a ground their embedder draws (`Given::floats_on`):
//! the reader's own in a soft box at the right, anyone else's bare, and the field in a row of its own
//! at the foot. No name, time or day is drawn beside them: who hears the row is told each. The words fade
//! out in the ground at the top, so what the embedder draws over them needs no line under it.
use view::design::{Afloat, Ladder, space};
use view::prelude::*;
use view::wire::gpui::{linear_color_stop, linear_gradient};
use view::{Div, Rems, Stateful, relative};

use super::full;
use crate::Conversation;
use crate::markup::Part;
use crate::message::ChatMessage;

pub(super) const CLEAR: Rems = space::BLOCK;
pub(super) const BETWEEN: Rems = space::SM;
/// Under the last of the words.
pub(super) const UNDER: Rems = space::LG;
const OWN_AT_MOST: f32 = 0.84;
const LINE: f64 = 1.;

/// The theme of what the conversation draws: that of the ground under it where it floats.
pub(super) fn theme(chat: &Conversation, screen: &Theme) -> Theme {
    match chat.floats {
        true => Afloat::over(screen).theme,
        false => *screen,
    }
}

/// What is left to keep clear at the right of rows whose bar takes its own room there.
pub(super) fn clear_beside_the_bar(ladder: &Ladder) -> Rems {
    match ladder.touch {
        true => CLEAR,
        false => Rems(0.),
    }
}

/// How far down from the top the words are not whole yet.
const FADES: Rems = space::BLOCK;

/// Where the rows fade out in the ground over them. The list's bar is left as it is.
pub(super) fn fades_out(theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let ground = theme.background;
    let (whole, none) = (ground, ground.opacity(0.));
    div()
        .id("chat-timeline-fades")
        .absolute()
        .top_0()
        .left_0()
        .right(design::bar_room(ladder.touch))
        .h(FADES)
        .bg(linear_gradient(
            180.,
            linear_color_stop(whole, 0.),
            linear_color_stop(none, 1.),
        ))
}

/// The room over the oldest of the words, by which it rests, with what every row keeps over it, below where
/// they fade out.
pub(super) fn over_the_oldest() -> Stateful<Div> {
    div().id("chat-timeline-clear").h(FADES - BETWEEN)
}

/// The row a field stands in, whose controls are this tall and keep as much clear at the sides as over
/// and under them, but `begins` at the left where that is another.
pub(super) fn fields_row(
    chat: &Conversation,
    field: AnyElement,
    (controls, begins): (Rems, Option<Rems>),
    theme: &Theme,
) -> Stateful<Div> {
    let row = design::rem(f64::from(chat.ground.field) - LINE);
    let around = Rems((row.0 - controls.0).max(0.) / 2.);
    let sides = (begins.unwrap_or(around), around);
    row_of(chat, field, sides, theme).py(around)
}

/// The row where a notice stands in the field's place, which brings its own room.
pub(super) fn notices_row(chat: &Conversation, notice: AnyElement, theme: &Theme) -> Stateful<Div> {
    row_of(chat, notice, (Rems(0.), Rems(0.)), theme)
}

fn row_of(
    chat: &Conversation,
    holds: AnyElement,
    (left, right): (Rems, Rems),
    theme: &Theme,
) -> Stateful<Div> {
    let ground = chat.ground;
    let clear = |pixels: u16, else_clear: Rems| match pixels {
        0 => else_clear,
        pixels => design::rem(f64::from(pixels)),
    };
    div()
        .id("chat-field-row")
        .flex_none()
        .min_h(design::rem(f64::from(ground.field)))
        .flex()
        .flex_col()
        .justify_center()
        .pl(clear(ground.left, left))
        .pr(clear(ground.right, right))
        .border_t_1()
        .border_color(theme.border)
        .child(holds)
}

/// A message's parts and what a press on it lands on.
pub(super) struct Drawn {
    pub(super) said: Vec<(Part, AnyElement)>,
    pub(super) under: Vec<AnyElement>,
    pub(super) pressed_by: Option<Stateful<Div>>,
}

pub(super) fn message(
    chat: &Conversation,
    message: &ChatMessage,
    drawn: Drawn,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Div {
    let row = div()
        .relative()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(space::XXS)
        .children(drawn.pressed_by);
    if !full::is_own(chat, message) {
        let words = full::parts(drawn.said, full::between(chat, message));
        return row.child(words).children(drawn.under);
    }
    let own = full::own(chat, message, drawn.said, None, (theme, ladder));
    let unsent = full::unsent(chat, message, cx, theme, ladder);
    row.items_end()
        .child(div().w(relative(OWN_AT_MOST)).child(own))
        .children(unsent)
        .children(drawn.under)
}
