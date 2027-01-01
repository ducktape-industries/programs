//! What stands where a read has not landed, laid out as what replaces it lays out: the rows of a
//! list, the lines of one with no faces, and a conversation's page.
use view::design::placeholder::{self, CAPTION, PAGE, ROWS};
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Stateful, relative};

const READING: Words = crate::sentences::reading;
const HEADED: usize = 2;
const SAID: [f32; 4] = [0.9, 1., 0.94, 0.56];

fn part(width: f32, role: design::Type, theme: &Theme) -> Div {
    placeholder::line(role, relative(width), theme.surface_raised)
}

pub(super) fn rows(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let rows = coming(id, theme, ladder);
    rows.rows(design::Lead::Face, PAGE).build()
}

pub(super) fn choice(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    coming(id, theme, ladder)
        .rows(design::Lead::Nothing, 1)
        .build()
}

pub(super) fn lines(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let rows = coming(id, theme, ladder);
    rows.rows(design::Lead::Nothing, ROWS).build()
}

fn coming<'a>(id: String, theme: &'a Theme, ladder: &'a Ladder) -> design::Coming<'a> {
    let coming = design::coming(id, READING, ladder, theme);
    match ladder.touch {
        true => coming,
        false => coming.inset(),
    }
}

/// One line of words, where words stand.
pub(super) fn words(id: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    words_of(id, ladder.secondary, theme)
}

pub(super) fn words_of(id: String, role: design::Type, theme: &Theme) -> Stateful<Div> {
    let line = placeholder::line(role, CAPTION, theme.surface_raised);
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
