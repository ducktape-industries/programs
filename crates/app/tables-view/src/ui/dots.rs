//! The marks that tell the choices of a column apart wherever one stands: in its cell, over a group, on a
//! card and on a day. They go by the place of a choice among its column's and never by what it is called.
use tables_contract::{Cell, Column};
use view::design;
use view::prelude::*;
use view::{Div, Hsla};

use crate::Tables;

const INKS: usize = 4;

fn ink(at: usize, theme: &Theme) -> Hsla {
    match at % INKS {
        0 => theme.highlight,
        1 => theme.success,
        2 => theme.warning,
        _ => theme.muted,
    }
}

/// Whether each choice has a mark no other has: filled ones first, and then rings.
fn tells_apart(column: &Column) -> bool {
    column.choices.len() <= 2 * INKS
}

pub(crate) fn dot(column: &Column, cell: &Cell, theme: &Theme) -> Option<Div> {
    let Cell::Choice(choice) = cell else {
        return None;
    };
    let at = column
        .choices
        .iter()
        .position(|one| one.choice == *choice)?;
    let ink = ink(at, theme);
    let dot = div().flex_none().size(design::rem(6.)).rounded_full();
    tells_apart(column).then(|| match at < INKS {
        true => dot.bg(ink),
        false => dot.border_1().border_color(ink),
    })
}

/// The column whose marks stand for a row where there is room for one: the first shown.
pub(super) fn of_rows(view: &Tables) -> Option<&Column> {
    let mut shown = view.open.shown().into_iter();
    shown.find(|column| !column.choices.is_empty() & tells_apart(column))
}
