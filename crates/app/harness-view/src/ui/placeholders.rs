//! What stands where a read has not landed, laid out as what replaces it lays out: the rows of a
//! list, the lines of one with no faces, and a conversation's page.
use view::design::placeholder::{self, CAPTION, ROWS, TITLE};
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Stateful, relative};

use super::ways::inset;

const READING: &str = "Reading";
const HEADED: usize = 2;
const SAID: [f32; 4] = [0.9, 1., 0.94, 0.56];

fn part(width: f32, role: design::Type, theme: &Theme) -> Div {
    placeholder::line(role, relative(width), theme.surface_raised)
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
    inset(
        placeholder::region(id, READING, div().children(rows)),
        ladder,
    )
}

/// Rows of words alone.
pub(super) fn lines(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let rows = (0..ROWS).map(|_| row(false, theme, ladder));
    inset(
        placeholder::region(id, READING, div().children(rows)),
        ladder,
    )
}

/// One line of words, where words stand.
pub(super) fn words(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let line = placeholder::line(ladder.secondary, CAPTION, theme.surface_raised);
    placeholder::region(id, READING, div().child(line))
}

pub(super) fn progress(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let fill = theme.surface_raised;
    let about = div()
        .pb(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .children((0..HEADED).map(|_| placeholder::line(ladder.title, CAPTION, fill)))
        .child(part(0.3, ladder.secondary, theme));
    let stands = div()
        .flex_1()
        .min_w_0()
        .child(part(0.4, ladder.title, theme))
        .child(part(0.6, ladder.secondary, theme));
    let stands = div()
        .flex()
        .items_center()
        .gap(space::LG)
        .child(placeholder::face(ladder.avatar_detail, fill))
        .child(stands);
    let shapes = div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(about)
        .child(stands)
        .child(div().children(SAID.map(|width| part(width, ladder.body, theme))));
    placeholder::region(id, READING, shapes)
}
