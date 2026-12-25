//! What stands where a read has not landed, laid out as what replaces it lays out: the rows of a
//! list, the lines of one with no faces, and a piece of work's head, ask, answer and earlier asks.
use view::design::placeholder::{self, CAPTION, ROWS, TITLE};
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Stateful, relative};

use super::subject::{EDGE_OF_A_CARD, FACE_COLUMN, beside, face, inset, row_face};

const READING: &str = "Reading";
const HEADED: usize = 2;
const ANSWERED: [f32; 4] = [0.9, 1., 0.94, 0.56];
const EARLIER: usize = 2;

fn part(width: f32, role: design::Type, theme: &Theme) -> Div {
    let slot = div().w(relative(width));
    slot.child(placeholder::line(role, CAPTION * 4., theme.surface_raised))
}

fn row(faced: bool, theme: &Theme, ladder: &Ladder) -> Div {
    let fill = theme.surface_raised;
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(placeholder::line(ladder.body, TITLE, fill))
        .child(placeholder::line(ladder.secondary, CAPTION, fill));
    div()
        .flex()
        .items_center()
        .gap(space::MD)
        .py(space::SM)
        .children(faced.then(|| placeholder::face(ladder.avatar, fill)))
        .child(words)
}

/// Rows with a face each.
pub(super) fn rows(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let rows = (0..ROWS).map(|_| row(true, theme, ladder));
    inset(placeholder::region(id, READING), ladder).children(rows)
}

/// Rows of words alone.
pub(super) fn lines(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let rows = (0..ROWS).map(|_| row(false, theme, ladder));
    inset(placeholder::region(id, READING), ladder).children(rows)
}

/// One line of words, where words stand.
pub(super) fn words(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let line = placeholder::line(ladder.secondary, CAPTION, theme.surface_raised);
    placeholder::region(id, READING).child(line)
}

/// What a piece of work is and how it stands.
pub(super) fn head(id: &'static str, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let fill = theme.surface_raised;
    let title = (0..HEADED).map(|_| placeholder::line(ladder.title, CAPTION, fill));
    inset(placeholder::region(id, READING), ladder)
        .py(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .children(title)
        .child(placeholder::line(ladder.secondary, TITLE, fill))
}

/// An ask: who it is from and its first words.
pub(super) fn ask(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let body = div()
        .child(placeholder::line(
            ladder.body,
            TITLE / 2.,
            theme.surface_raised,
        ))
        .child(part(0.62, ladder.body, theme));
    let face = placeholder::face(face(ladder), theme.surface_raised);
    placeholder::region(id, READING).child(beside(face, body, ladder))
}

fn answer(theme: &Theme, ladder: &Ladder) -> Div {
    let fill = theme.surface_raised;
    let card = div()
        .my(space::SM)
        .pl(EDGE_OF_A_CARD)
        .py(space::XS)
        .border_1()
        .border_color(theme.border)
        .child(part(0.6, ladder.body, theme))
        .child(part(0.34, ladder.secondary, theme));
    let body = div()
        .child(placeholder::line(ladder.body, TITLE / 2., fill))
        .child(part(0.5, ladder.secondary, theme))
        .child(card)
        .children(ANSWERED.map(|width| part(width, ladder.body, theme)));
    beside(placeholder::face(face(ladder), fill), body, ladder)
}

fn earlier(theme: &Theme, ladder: &Ladder) -> Div {
    let words = div()
        .pb(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(part(0.4, ladder.secondary, theme))
        .child(part(0.8, ladder.body, theme))
        .child(part(0.64, ladder.secondary, theme));
    let face = placeholder::face(row_face(ladder), theme.surface_raised);
    let face = div().w(FACE_COLUMN).flex().justify_center().child(face);
    beside(face, words, ladder).pt(space::MD)
}

/// The asks before the ones that are read.
pub(super) fn asks(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let rows = (0..EARLIER).map(|_| earlier(theme, ladder));
    inset(placeholder::region(id, READING), ladder).children(rows)
}

/// An ask with what came of it, and the asks before it.
pub(super) fn work(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let newest = div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .py(space::BLOCK)
        .child(ask(format!("{id}-ask"), theme, ladder))
        .child(answer(theme, ladder));
    let before = (0..EARLIER).map(|_| earlier(theme, ladder));
    inset(placeholder::region(id, READING), ladder)
        .child(newest)
        .children(before)
}
