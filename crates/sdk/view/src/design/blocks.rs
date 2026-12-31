//! The pieces a pane is laid out from: a ruled section and its bar, the status line naming what
//! the pane shows, a strip of figures, label and value facts, a table's rows and cells, a bar
//! split into shares with its key, and the widths a column takes.
use super::{Ladder, rem, space};
use crate::prelude::*;
use crate::{AnyElement, Div, FontWeight, Hsla, Rems, Stateful};

pub mod widths {
    use super::rem;
    use crate::Rems;

    pub const NUMBER: Rems = rem(::design::width::NUMBER);
    pub const LABEL: Rems = rem(::design::width::LABEL);
    pub const COLUMN: Rems = rem(::design::width::COLUMN);
    pub const SIDE: Rems = rem(::design::width::SIDE);
    pub const DETAIL: Rems = rem(::design::width::DETAIL);
}

const SWATCH: Rems = rem(10.);

fn ruled(body: Div, theme: &Theme, control: Option<&Ladder>) -> Div {
    let frame = body
        .px(space::BLOCK)
        .border_b_1()
        .border_color(theme.border);
    match control {
        Some(ladder) if ladder.touch => frame.flex_none(),
        _ => frame.py(space::MD),
    }
}

fn bar(title: impl IntoElement, aside: Option<AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(space::MD)
        .child(title)
        .children(aside)
}

pub fn title_bar(
    title: impl Into<SharedString>,
    action: Option<AnyElement>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let title = div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .font_weight(FontWeight::MEDIUM)
        .child(title.into());
    let control = action.as_ref().map(|_| ladder);
    ruled(bar(title, action), theme, control)
}

pub fn section(theme: &Theme) -> Div {
    ruled(div().flex().flex_col().gap(space::SM), theme, None)
}

pub fn section_bar(title: impl IntoElement, aside: impl IntoElement) -> Div {
    bar(title, Some(aside.into_any_element()))
        .flex_wrap()
        .justify_between()
}

pub fn status_line(
    title: impl IntoElement,
    status: Option<AnyElement>,
    facts: Option<SharedString>,
    aside: Option<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let named = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .min_w_0()
        .child(title)
        .children(status)
        .children(facts.map(|facts| {
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(facts)
        }));
    section_bar(
        named,
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .children(aside),
    )
}

const FIGURE: Rems = rem(120.);

pub fn figures(cells: Vec<AnyElement>, ladder: &Ladder) -> Div {
    if !ladder.touch {
        return div()
            .flex()
            .flex_wrap()
            .gap_x(space::XL)
            .gap_y(space::LG)
            .pt(space::XS)
            .children(
                cells
                    .into_iter()
                    .map(|figure| super::room(div(), widths::COLUMN).child(figure)),
            );
    }
    let columns = 2;
    let mut grid = div().flex().flex_col().gap(space::LG).pt(space::XS);
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        let mut line = div().flex().flex_wrap().gap_x(space::XL).gap_y(space::LG);
        for _ in 0..columns {
            let cell = super::room(div(), FIGURE);
            line = line.child(match cells.next() {
                Some(figure) => cell.child(figure),
                None => cell,
            });
        }
        grid = grid.child(line);
    }
    grid
}

pub fn fact(
    label: impl Into<SharedString>,
    value: impl IntoElement,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let label = div().text_color(theme.muted).child(label.into());
    paired(label, value, ladder)
}

pub(super) fn paired(label: Div, value: impl IntoElement, ladder: &Ladder) -> Div {
    let line = div()
        .flex()
        .gap(space::MD)
        .py(space::XXS)
        .text_type(ladder.secondary);
    match ladder.touch | ladder.narrow {
        true => line
            .flex_col()
            .gap(space::HAIR)
            .child(label)
            .child(div().min_w_0().child(value)),
        false => line
            .child(label.w(widths::LABEL).flex_none())
            .child(div().flex_1().min_w_0().child(value)),
    }
}

/// How wide a table cell is: a fixed width, or its share of what the fixed ones leave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    /// Always this wide.
    Fixed(Rems),
    /// This share of the width left over.
    Share(f32),
}

pub fn cell(column: Column, child: impl IntoElement) -> Div {
    let cell = div().min_w_0().truncate().child(child);
    match column {
        Column::Fixed(fixed) => cell.w(fixed).flex_none(),
        Column::Share(share) => grown(cell, share),
    }
}

pub fn table_head(ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(space::MD)
        .py(space::XS)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
}

pub fn table_row(id: impl Into<ElementId>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .when(ladder.touch, Stateful::detent)
        .flex()
        .flex_none()
        .items_center()
        .gap(space::MD)
        .min_h(ladder.row)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
}

pub(super) fn grown<E: Styled>(element: E, share: f32) -> E {
    let mut element = element.min_w(px(0.));
    element.style().flex_grow = Some(share);
    element.style().flex_shrink = Some(1.);
    element.style().flex_basis = Some(px(0.).into());
    element
}

pub fn share_track(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_1()
        .min_w_0()
        .h(space::LG)
        .gap(space::HAIR)
        .bg(theme.surface_raised)
}

pub fn share_part(share: f32) -> Div {
    grown(div().h_full(), share.max(0.))
}

pub fn share_row(
    label: impl Into<SharedString>,
    track: impl IntoElement,
    reading: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let label = div().text_color(theme.muted).child(label.into());
    let reading = div()
        .flex_none()
        .flex()
        .justify_end()
        .text_color(theme.foreground)
        .child(reading.into());
    let line = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(ladder.secondary);
    match ladder.touch {
        true => line
            .flex_wrap()
            .child(label.w_full())
            .child(track)
            .child(reading),
        false => line
            .child(label.w(widths::NUMBER).flex_none())
            .child(track)
            .child(reading.min_w(widths::LABEL)),
    }
}

pub fn legend<Words: Into<SharedString> + Clone>(
    items: &[(Hsla, Words)],
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(space::LG)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .children(items.iter().map(|(colour, words)| {
            div()
                .flex()
                .items_center()
                .gap(space::XS)
                .child(div().size(SWATCH).flex_none().bg(*colour))
                .child(Into::<SharedString>::into(words.clone()))
        }))
}

#[cfg(test)]
mod tests {
    mod title_bar;

    use super::*;
    use crate::design::{POINTER, TOUCH};
    use crate::wire;

    fn lower_styled(element: impl IntoElement) -> (wire::Node, wire::Styles) {
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| element);
        (node, styles)
    }

    fn look(node: &wire::Node, styles: &wire::Styles) -> gpui::StyleRefinement {
        styles[node.style().expect("a styled node")].clone()
    }

    #[test]
    fn a_fixed_cell_keeps_its_width_and_a_shared_cell_grows_by_its_share() {
        let (fixed, styles) = lower_styled(cell(Column::Fixed(widths::NUMBER), "#41"));
        assert_eq!(
            look(&fixed, &styles).size.width,
            Some(widths::NUMBER.into())
        );
        assert_eq!(look(&fixed, &styles).flex_grow, Some(0.));
        let (shared, styles) = lower_styled(cell(Column::Share(1.5), "Asked from"));
        assert_eq!(look(&shared, &styles).flex_grow, Some(1.5));
        assert_eq!(look(&shared, &styles).size.width, None);
    }

    #[test]
    fn a_fact_stands_under_its_label_where_the_pane_is_narrow() {
        let narrow = Ladder {
            narrow: true,
            ..POINTER
        };
        let direction = |ladder: &Ladder| {
            let theme = Theme::light();
            let (line, styles) = lower_styled(fact("Runs on", "node 9c1e", ladder, &theme));
            look(&line, &styles).flex_direction
        };
        assert_eq!(direction(&narrow), direction(&TOUCH));
        assert_ne!(direction(&narrow), direction(&POINTER));
    }

    #[test]
    fn a_shares_parts_grow_by_their_share_and_a_negative_one_takes_none() {
        let (part, styles) = lower_styled(share_part(3.));
        assert_eq!(look(&part, &styles).flex_grow, Some(3.));
        let (part, styles) = lower_styled(share_part(-1.));
        assert_eq!(look(&part, &styles).flex_grow, Some(0.));
    }

    #[test]
    fn a_figure_strip_wraps_at_a_column_wide_under_a_pointer_and_is_two_across_under_a_finger() {
        let cells = || (0..4).map(|n| n.to_string().into_any_element()).collect();
        let (strip, _) = lower_styled(figures(cells(), &POINTER));
        assert_eq!(strip.children().len(), 4);
        let (strip, _) = lower_styled(figures(cells(), &TOUCH));
        assert_eq!(strip.children().len(), 2);
        assert_eq!(strip.children()[1].children().len(), 2);
    }

    #[test]
    fn a_fact_puts_its_label_beside_its_value_under_a_pointer_and_over_it_under_a_finger() {
        let theme = Theme::light();
        let (beside, styles) = lower_styled(fact("Node", "lat-build-1", &POINTER, &theme));
        let [label, _] = beside.children() else {
            panic!("a label and a value: {beside:?}");
        };
        assert_eq!(look(label, &styles).size.width, Some(widths::LABEL.into()));
        let (over, styles) = lower_styled(fact("Node", "lat-build-1", &TOUCH, &theme));
        assert_eq!(
            look(&over, &styles).flex_direction,
            Some(gpui::FlexDirection::Column)
        );
    }
}
