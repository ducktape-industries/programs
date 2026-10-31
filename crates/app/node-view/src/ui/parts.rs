//! What the Nodes panes add to the kit: a table row that keeps its first columns on a phone, a
//! split bar of two shares and the tone a member's state reads in.
use view::design::{Column, Ladder, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use crate::row::Status;

pub(super) fn table_row(
    id: impl Into<ElementId>,
    cells: Vec<AnyElement>,
    wide: usize,
    header: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let shown = match ladder.touch {
        true => cells.len().min(wide),
        false => cells.len(),
    };
    let line = match header {
        true => design::table_head(ladder, theme).id(id).min_h(ladder.row),
        false => design::table_row(id, ladder, theme),
    };
    line.children(
        cells
            .into_iter()
            .take(shown)
            .enumerate()
            .map(|(index, cell)| {
                let share = if index == 0 { FIRST } else { 1. };
                design::cell(Column::Share(share), cell)
            }),
    )
}

const FIRST: f32 = 1.4;

pub(super) fn split(
    id: impl Into<ElementId>,
    label: &'static str,
    parts: [f32; 2],
    reading: String,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let [first, second] = parts.map(|part| part.clamp(0., 1.));
    let free = (1. - first - second).max(0.);
    let track = design::share_track(id, theme)
        .child(design::share_part(first).bg(theme.foreground))
        .child(design::share_part(second).bg(theme.muted))
        .child(design::share_part(free));
    design::share_row(label, track, reading, ladder, theme)
}

pub(super) fn share(part: u64, whole: u64) -> f32 {
    match whole {
        0 => 0.,
        whole => (part as f64 / whole as f64) as f32,
    }
}

pub(super) fn tone(status: &Status, answering: bool) -> Tone {
    if !answering {
        return Tone::Quiet;
    }
    match status {
        Status::InSync => Tone::Good,
        Status::Behind(_) => Tone::Warning,
        Status::Quiet { .. } => Tone::Danger,
        Status::Blank => Tone::Quiet,
    }
}
