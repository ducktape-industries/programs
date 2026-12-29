//! Words over a screen that is not their own, on a ground their embedder draws (`Given::floats_on`):
//! the reader's own in a soft box at the right, anyone else's bare, and the field in a row of its own
//! at the foot, or at the top where the ground hangs down from it. No name, time or day is drawn
//! beside them: who hears the row is told each.
use view::design::{Afloat, Ladder, space};
use view::prelude::*;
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

/// The words and the field in the order the ground has them, with what the embedder draws between them
/// left clear.
pub(super) fn stacked(
    chat: &Conversation,
    place: Stateful<Div>,
    words: Vec<AnyElement>,
    field: AnyElement,
) -> Stateful<Div> {
    let ground = chat.ground;
    if !ground.is_field_first {
        return place.children(words).child(field);
    }
    let between = design::rem(f64::from(ground.between));
    let place = place.child(field).child(div().flex_none().h(between));
    place.children(words)
}

/// The row a field stands in, whose controls are this tall and keep as much clear at the sides as over
/// and under them, but `begins` at the left where that is another.
pub(super) fn fields_row(
    chat: &Conversation,
    field: AnyElement,
    (controls, begins): (Rems, Option<Rems>),
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Div {
    let row = design::rem(f64::from(chat.ground.field) - LINE);
    let around = Rems((row.0 - controls.0).max(0.) / 2.);
    let sides = (begins.unwrap_or(around), around);
    row_of(chat, field, sides, cx, theme, |row| row.py(around))
}

/// The row where a notice stands in the field's place, which brings its own room.
pub(super) fn notices_row(
    chat: &Conversation,
    notice: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Div {
    let none = (Rems(0.), Rems(0.));
    row_of(chat, notice, none, cx, theme, |row| row)
}

/// An embedder that draws between the field and the words is told how tall the row stands.
fn row_of(
    chat: &Conversation,
    holds: AnyElement,
    (left, right): (Rems, Rems),
    cx: &mut Context<Conversation>,
    theme: &Theme,
    of: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> Div {
    let ground = chat.ground;
    let clear = |pixels: u16, else_clear: Rems| match pixels {
        0 => else_clear,
        pixels => design::rem(f64::from(pixels)),
    };
    let row = div()
        .id("chat-field-row")
        .min_h(design::rem(f64::from(ground.field)))
        .flex()
        .flex_col()
        .justify_center()
        .pl(clear(ground.left, left))
        .pr(clear(ground.right, right))
        .border_color(theme.border)
        .child(holds);
    let row = match ground.is_field_first {
        true => row.border_b_1(),
        false => row.border_t_1(),
    };
    let tells = (ground.between > 0).then(|| {
        let stands = cx.listener(
            |chat: &mut Conversation, row: &Bounds<Pixels>, window, cx| {
                let height = row.size.height / window.rem_size() * design::ROOT as f32;
                chat.tell_the_field(height.round() as u16, cx);
            },
        );
        let measured = view::sensor("chat-room-field", div().size_full());
        measured.absolute().inset_0().on_bounds(stands)
    });
    div().relative().flex_none().child(of(row)).children(tells)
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
