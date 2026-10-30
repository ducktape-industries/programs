//! What every Nodes pane is built from: a ruled block and its title bar, a row of figures, a
//! table's rows, a split bar and the tone a member's state reads in.
use view::design::{Ladder, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use crate::row::Status;

pub(super) fn block(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
}

pub(super) fn bar(title: impl IntoElement, aside: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(design::space::MD)
        .child(title)
        .child(aside)
}

pub(super) fn head(
    title: impl IntoElement,
    status: Option<AnyElement>,
    caption: String,
    theme: &Theme,
) -> Div {
    bar(
        div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .min_w_0()
            .child(title)
            .children(status),
        design::quiet(caption, theme),
    )
}

pub(super) fn figures(cells: Vec<AnyElement>, ladder: &Ladder) -> Div {
    let columns = if ladder.touch { 2 } else { 4 };
    let mut grid = div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .pt(design::space::XS);
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        let mut line = div().flex().gap(design::space::LG);
        for _ in 0..columns {
            let cell = div().flex_1().min_w_0();
            line = line.child(match cells.next() {
                Some(figure) => cell.child(figure),
                None => cell,
            });
        }
        grid = grid.child(line);
    }
    grid
}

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
    let line = div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::MD)
        .min_h(ladder.row)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.secondary);
    let line = match header {
        true => line.text_type(ladder.caption).text_color(theme.muted),
        false => line,
    };
    line.children(
        cells
            .into_iter()
            .take(shown)
            .enumerate()
            .map(|(index, cell)| {
                let weight = if index == 0 { FIRST } else { 1. };
                grown(div().truncate().child(cell), weight)
            }),
    )
}

const FIRST: f32 = 1.4;

fn grown(element: Div, weight: f32) -> Div {
    let mut element = element.min_w(px(0.));
    element.style().flex_grow = Some(weight);
    element.style().flex_shrink = Some(1.);
    element.style().flex_basis = Some(px(0.).into());
    element
}

pub(super) fn split(
    id: impl Into<ElementId>,
    label: &'static str,
    parts: [f32; 2],
    reading: String,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let [first, second] = parts.map(|part| part.clamp(0., 1.));
    let free = (1. - first - second).max(0.);
    let track = div()
        .flex()
        .flex_1()
        .min_w_0()
        .h(design::space::LG)
        .bg(theme.border)
        .child(grown(div().h_full().bg(theme.foreground), first))
        .child(grown(div().h_full().bg(theme.muted), second))
        .child(grown(div().h_full(), free));
    let reading = div()
        .flex_none()
        .text_color(theme.foreground)
        .child(reading);
    let line = div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::MD)
        .text_type(ladder.secondary);
    match ladder.touch {
        true => line
            .flex_wrap()
            .child(div().w_full().text_color(theme.muted).child(label))
            .child(track)
            .child(reading),
        false => line
            .child(
                div()
                    .w(design::rem(96.))
                    .flex_none()
                    .text_color(theme.muted)
                    .child(label),
            )
            .child(track)
            .child(reading),
    }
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
