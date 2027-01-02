//! The rows under a finger and in a narrow pane: each as two lines, what it is called with an amount
//! beside it and two more things under both, each thing at one place in every row. A press opens a row.
use std::ops::Range;

use tables_contract::Total;
use tables_contract::sheet::Sheet;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::told::Slots;
use super::{Look, bar, dots, fresh, grid, here, table};
use crate::arranged::{Head, Line};
use crate::at::GRID;
use crate::sends::RowButton;
use crate::{Tables, words};

const LINE_H: Rems = design::rem(56.);
/// Lines with nothing in them after the last row, which the picture of a call or the edge of the screen
/// may lie over.
const TAIL: usize = 2;
/// The choice takes the same room in every row, including where it has a long name.
const CHOICE_W: Rems = design::rem(92.);
/// The second line, which keeps its room where a row has nothing for it.
const SECOND_H: Rems = design::rem(18.);

pub(super) fn rows(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let count = view.open.arranged.lines.len().saturating_sub(1);
    let message = grid::refused(view, look, cx).or_else(|| table::nothing(view, look, cx));
    let body = match message {
        Some(message) => div()
            .id("table-message")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(message)
            .into_any_element(),
        None => list(view, count, look, cx),
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(table::views(view, None, look, cx))
        .children(names(view, look).filter(|_| count > 0))
        .child(body)
        .children(grid::under_way(view, look, cx))
        .child(foot(view, look, cx))
        .into_any_element()
}

fn list(view: &Tables, count: usize, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let (ladder, theme) = (*look.ladder, *look.theme);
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
        let slots = Slots::of(view);
        let drawn = range.map(|at| line_of(view, at, (&sheet, &slots), &items, look, cx));
        drawn.collect::<Vec<AnyElement>>()
    });
    let lines = uniform_list("table-lines", count + TAIL, lines)
        .track_scroll(&view.open.scroll)
        .flex_1()
        .min_h_0();
    design::focus_shown(walked.build(), &theme, |style| style)
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(lines)
        .into_any_element()
}

/// What the first line of each row is, over them, where there is an amount to compare them by.
fn names(view: &Tables, look: Look) -> Option<Div> {
    let Look { ladder, theme, .. } = look;
    let amount = Slots::of(view).amount?;
    let first = view.open.shown().first().map(|column| column.name.clone());
    let head = |name: String| div().min_w_0().truncate().child(name);
    let names = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .h(design::rem(28.))
        .mr(design::bar_room(ladder.touch))
        .px(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .font_weight(design::weight::MEDIUM)
        .text_color(theme.muted)
        .child(head(first.unwrap_or_default()).flex_1())
        .child(head(amount.name.clone()));
    Some(names)
}

fn line_of(
    view: &Tables,
    at: usize,
    (sheet, slots): (&Sheet, &Slots),
    items: &design::Items,
    look: Look,
    cx: &App,
) -> AnyElement {
    let heads = &view.open.arranged.heads;
    let line = match view.open.arranged.lines.get(at) {
        Some(Line::Head(head)) => heads
            .get(*head)
            .map(|head| head_line(view, head, slots, look)),
        Some(Line::Row { row, .. }) => Some(row_line(view, *row, (sheet, slots), look, cx)),
        Some(Line::New) | None => None,
    };
    let Some(line) = line else {
        return div().h(LINE_H).into_any_element();
    };
    let line = line.border_b_1().border_color(look.theme.border);
    items.item(at, line, Role::ListBoxOption).into_any_element()
}

/// Two lines beside two more at the right, both pairs on the same two lines of text.
fn two_lines(first: Div, second: Div, look: Look) -> Div {
    let Look { ladder, theme, .. } = look;
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .child(first.min_w_0().text_type(ladder.body))
        .child(
            second
                .min_w_0()
                .text_type(ladder.secondary)
                .text_color(theme.muted),
        )
}

fn head_line(view: &Tables, head: &Head, slots: &Slots, look: Look) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let folds = match head.is_folded {
        true => "chevron-right",
        false => "chevron-down",
    };
    let shown = view.open.shown();
    let totals = shown.iter().zip(&head.totals);
    let totals = totals.filter(|(_, total)| !total.is_empty());
    let amount = slots.amount.map(|column| column.column);
    let mut compared = None;
    let mut others = Vec::new();
    let mut aloud = vec![grid::head_aloud(view, &head.is, &head.said)];
    let count = say!(rows_count, count = head.rows as u64);
    aloud.push(count.clone());
    for (column, total) in totals {
        let name = column.name.clone();
        let name = match column.total {
            Total::Sum => name,
            which => say!(
                total_of,
                total = words::total(which).to_owned(),
                column = name
            ),
        };
        aloud.push(say!(
            column_and_value,
            column = name.clone(),
            said = total.clone()
        ));
        let value = div().text_type(ladder.body).figures().child(total.clone());
        let caption = div().text_type(ladder.secondary).text_color(theme.muted);
        let pair = div()
            .flex_none()
            .flex()
            .flex_col()
            .items_end()
            .child(caption.child(name))
            .child(value);
        match Some(column.column) == amount {
            true => compared = Some(pair),
            false => others.push(pair),
        }
    }
    let is = grid::head_words(view, &head.is, &head.said, look);
    let group = two_lines(is, div().child(count), look).flex_none();
    let details = div()
        .id(SharedString::from(format!("table-totals-{}", head.said)))
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(space::SM)
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .child(group)
        .child(div().flex_1())
        .children(others);
    div()
        .id(SharedString::from(format!("table-group-{}", head.said)))
        .aria_label(aloud.join(", "))
        .aria_expanded(!head.is_folded)
        .aria_selected(false)
        .w_full()
        .h(LINE_H)
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::BLOCK)
        .bg(theme.surface)
        .child(design::icon(folds, ladder.icon_row).text_color(theme.muted))
        .child(details)
        .children(compared)
}

fn row_line(
    view: &Tables,
    row: u64,
    (sheet, slots): (&Sheet, &Slots),
    look: Look,
    cx: &App,
) -> Stateful<Div> {
    let Look { theme, .. } = look;
    let lit = view.open.fresh.row(row, cx);
    let writer = fresh::writer(view, lit, look);
    let writer = writer.map(|name| name.bottom(space::SM).right(space::BLOCK));
    let cells = view.open.cells(row);
    let worked = sheet.line(&cells);
    let writing = view.open.writing_in_row(row);
    let aloud = here::aloud(view, &writing, slots.aloud(row, &worked));
    let id = format!("table-row-{}", view.open.named_by(row));
    let here = here::name(view, &writing, &id).map(|name| name.right_0());
    let amount = slots.amount.map(|amount| {
        let said = slots.says(Some(amount), &worked);
        div().flex_none().figures().child(said)
    });
    let name = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .font_weight(design::weight::MEDIUM)
        .child(slots.name(row, &worked));
    let choice = slots.choice.map(|column| {
        let dot = dots::dot(column, &worked.settled(column.column), theme);
        let said = slots.says(Some(column), &worked);
        div()
            .flex_none()
            .w(CHOICE_W)
            .flex()
            .items_center()
            .gap(space::XS)
            .children(dot)
            .child(div().min_w_0().truncate().child(said))
    });
    let left = match slots.choice {
        Some(_) => 1,
        None => 2,
    };
    let others = slots.others().take(left).map(|column| {
        let said = slots.named(Some(column), &worked);
        div().flex_1().min_w_0().truncate().child(said)
    });
    let first = div().flex().gap(space::SM).child(name).children(amount);
    let second = div().h(SECOND_H).flex().items_center().gap(space::SM);
    let second = second.children(choice).children(others);
    div()
        .id(SharedString::from(id))
        .aria_label(aloud)
        .aria_selected(false)
        .w_full()
        .h(LINE_H)
        .flex()
        .flex_col()
        .justify_center()
        .px(space::BLOCK)
        .relative()
        .children(fresh::light(lit, theme))
        .children(here::edge(view, &writing))
        .child(two_lines(first, second, look).w_full())
        .children(writer)
        .children(here)
}

/// How many rows there are, and the ways to look for one, to ask for some of them and to add one. The
/// search takes the whole line while it is open, right over the keyboard.
fn foot(view: &Tables, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let count = div().text_type(ladder.secondary).text_color(theme.muted);
    let count = count.child(grid::counted(view));
    let foot = div()
        .id("table-foot")
        .flex_none()
        .flex()
        .items_center()
        .gap(space::XS)
        .h(design::rem(56.))
        .px(space::BLOCK)
        .border_t_1()
        .border_color(theme.border);
    if view.is_searched() {
        let search = bar::search(view, look, cx).flex_1().min_w_0();
        return foot.child(search).child(count.flex_none());
    }
    let add = view.may_write().then(|| {
        let adds = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            view.adds_a_row_here(RowButton::New, cx)
        });
        design::button("table-add-row", say!(new_row), ladder, theme, adds)
            .kind(design::Kind::Primary)
            .enabled(!view.sends.is_out())
            .busy(view.adding_from(RowButton::New))
    });
    foot.child(design::beside(count).flex_1())
        .child(bar::search_button(look, cx))
        .child(bar::asks_button(view, look, cx))
        .children(add)
}
