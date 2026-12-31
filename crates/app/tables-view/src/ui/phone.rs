//! The rows under a finger and in a narrow pane: each as two lines, what it is called with an amount
//! beside it and the rest under both, a press opening it.
use std::ops::Range;

use tables_contract::sheet::Sheet;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::told::{Told, told};
use super::{Look, bar, fresh, grid, here, table};
use crate::Tables;
use crate::arranged::Line;
use crate::at::GRID;

const LINE_H: Rems = design::rem(60.);
/// How many columns the second line has room for.
const REST: usize = 4;

pub(super) fn rows(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let (ladder, theme) = (*look.ladder, *look.theme);
    let count = view.open.arranged.lines.len().saturating_sub(1);
    let walked = design::composite(GRID, Role::ListBox, table::name(view))
        .active(view.open.lit.0, count)
        .track_scroll(&view.open.scroll)
        .on_move(cx.processor(|view: &mut Tables, line: usize, _, cx| {
            view.open.lit.0 = line;
            cx.notify();
        }))
        .on_press(
            cx.listener(|view: &mut Tables, press: &design::Press, window, cx| {
                let line = view.open.arranged.lines.get(press.index).copied();
                match line {
                    Some(Line::Row { row, .. }) => view.opens_row(row, cx),
                    _ => view.presses(press.index, None, window, cx),
                }
            }),
        );
    let items = walked.items();
    let lines = cx.processor(move |view: &mut Tables, range: Range<usize>, _, cx| {
        let look = Look {
            ladder: &ladder,
            theme: &theme,
            alone: true,
        };
        view.open.sees(&range);
        let open = &view.open;
        let sheet = Sheet::of(open.columns.iter().chain(&open.gone), view.today);
        let drawn = range.map(|at| line_of(view, at, &sheet, &items, look, cx));
        drawn.collect::<Vec<AnyElement>>()
    });
    let lines = uniform_list("table-lines", count, lines)
        .track_scroll(&view.open.scroll)
        .flex_1()
        .min_h_0();
    let list = design::focus_shown(walked.build(), &theme, |style| style)
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(lines);
    let search = div()
        .flex_none()
        .px(space::MD)
        .py(space::SM)
        .child(bar::search(view, look, cx));
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(table::tabs(view, look, cx))
        .child(search)
        .child(list)
        .children(grid::under_way(view, look, cx))
        .child(foot(view, look, cx))
        .into_any_element()
}

fn line_of(
    view: &Tables,
    at: usize,
    sheet: &Sheet,
    items: &design::Items,
    look: Look,
    cx: &App,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let line = match view.open.arranged.lines.get(at) {
        Some(Line::Head(head)) => {
            let Some(head) = view.open.arranged.heads.get(*head) else {
                return div().h(LINE_H).into_any_element();
            };
            let folds = if head.is_folded {
                "chevron-right"
            } else {
                "chevron-down"
            };
            let count = say!(rows_count, count = head.rows as u64);
            let totals = head.totals.iter().filter(|total| !total.is_empty());
            let totals: Vec<String> = totals.cloned().collect();
            div()
                .id(SharedString::from(format!("table-group-{}", head.said)))
                .aria_label(grid::head_aloud(view, &head.is, &head.said))
                .aria_expanded(!head.is_folded)
                .aria_selected(false)
                .w_full()
                .h(LINE_H)
                .flex()
                .items_center()
                .gap(space::SM)
                .px(space::MD)
                .bg(theme.surface)
                .child(design::icon(folds, ladder.icon_row).text_color(theme.muted))
                .child(grid::head_words(view, &head.is, &head.said, look).flex_1())
                .child(
                    div()
                        .flex_none()
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .child(
                            std::iter::once(count)
                                .chain(totals)
                                .collect::<Vec<_>>()
                                .join(" · "),
                        ),
                )
        }
        Some(Line::Row { row, .. }) => row_line(view, *row, sheet, look, cx),
        Some(Line::New) | None => return div().h(LINE_H).into_any_element(),
    };
    let line = line.border_b_1().border_color(theme.border);
    items.item(at, line, Role::ListBoxOption).into_any_element()
}

fn row_line(view: &Tables, row: u64, sheet: &Sheet, look: Look, cx: &App) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let lit = view.open.fresh.row(row, cx);
    let writer = fresh::writer(view, lit, look);
    let writer = writer.map(|name| name.bottom(space::SM).right(space::MD));
    let cells = view.open.cells(row);
    let told = told(view, row, &sheet.line(&cells));
    let writing = view.open.writing_in_row(row);
    let aloud = here::aloud(view, &writing, told.aloud());
    let Told { name, amount, rest } = told;
    let rest: Vec<String> = rest.into_iter().take(REST).collect();
    let rest = rest.join(" · ");
    let id = format!("table-row-{}", view.open.named_by(row));
    let here = here::name(view, &writing, &id).map(|name| name.right_0());
    div()
        .id(SharedString::from(id))
        .aria_label(aloud)
        .aria_selected(false)
        .w_full()
        .h(LINE_H)
        .flex()
        .flex_col()
        .justify_center()
        .px(space::MD)
        .relative()
        .children(fresh::light(lit, theme))
        .children(here::edge(view, &writing))
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_type(ladder.body)
                        .child(name),
                )
                .child(div().flex_none().text_type(ladder.body).child(amount)),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .truncate()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(rest),
        )
        .children(writer)
        .children(here)
}

fn foot(view: &Tables, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let asks = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.opens_asks(cx));
    let glyph = design::icon("funnel", ladder.icon);
    let has_asked = !view.open.asks.now.filters().is_empty();
    let asks = design::icon_button(
        "table-asks",
        glyph,
        say!(show_rows_where),
        ladder,
        theme,
        asks,
    )
    .toggled(has_asked);
    let add = view.may_write().then(|| {
        let adds = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.adds_a_row_here(cx));
        let glyph = design::icon("plus", ladder.icon);
        design::icon_button("table-add-row", glyph, say!(new_row), ladder, theme, adds)
            .busy(view.sends.is_out())
    });
    div()
        .id("table-foot")
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::MD)
        .py(space::XS)
        .border_t_1()
        .border_color(theme.border)
        .child(
            design::beside(div().text_type(ladder.secondary).text_color(theme.muted))
                .flex_1()
                .child(grid::counted(view)),
        )
        .child(asks)
        .children(add)
}
