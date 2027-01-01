//! The rows on the days of a month, each where a column of dates says. A press opens one, and carried to
//! another day it says that day, at the time it had.
use tables_contract::Cell;
use tables_contract::day::{Date, clock};
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::over::dropping;
use super::{Look, carried, dots, fresh, grid, here, row_name};
use crate::fresh::Lit;
use crate::month::Month;
use crate::offers::Menu;
use crate::sends::RowButton;
use crate::{Tables, words};

/// How many rows every day has room for, however low the page is.
const AT_LEAST: usize = 3;
const FOOT_H: Rems = design::rem(32.);
const CHIP_H: Rems = design::rem(22.);
/// A row of a day and what is between it and the next.
const EACH_H: f64 = 24.;
/// What a day is high beside its rows.
const DAY_H: f64 = 36.;
const WEEK_H: Rems = design::rem(DAY_H + AT_LEAST as f64 * EACH_H);
/// What the pointer is over for a day to show how one more row is begun on it.
const DAY: &str = "table-day";

/// How many rows a day has room for, as high as the weeks are drawn.
fn room(view: &Tables, weeks: usize, cx: &Context<Tables>) -> usize {
    let one = f64::from(f32::from(cx.rem_size())) / design::ROOT;
    let field = view.open.carry.field;
    let high = field.map_or(0., |field| f64::from(f32::from(field.size.height)));
    let rows = (high / one / weeks as f64 - DAY_H) / EACH_H;
    (rows as usize).max(AT_LEAST)
}

pub(super) fn calendar(view: &Tables, by: u32, look: Look, cx: &Context<Tables>) -> AnyElement {
    if let Some(refused) = grid::refused(view, look, cx) {
        return refused;
    }
    let theme = look.theme;
    let month = Month::of(view.day_shown());
    let rows = month.rows(&view.open.arranged);
    let room = room(view, month.weeks, cx);
    let shown = rows.iter().flat_map(|of| of.clone().take(room));
    let shown: Vec<u64> = shown.map(|at| view.open.arranged.order[at]).collect();
    let lit = view.open.lit.0.min(shown.len().saturating_sub(1));
    let count = shown.len();
    let opened = shown.clone();
    let walked = design::composite(
        "table-calendar",
        Role::ListBox,
        words::month(month.year, month.month),
    )
    .active(lit, count)
    .on_move(cx.processor(|view: &mut Tables, to: usize, _, cx| {
        view.open.lit.0 = to;
        cx.notify();
    }))
    .on_press(
        cx.listener(move |view: &mut Tables, press: &design::Press, _, cx| {
            if let Some(row) = opened.get(press.index) {
                view.opens_row(*row, cx);
            }
        }),
    );
    let items = walked.items();
    let over = view.lands_at();
    let mut chips = shown.into_iter().enumerate();
    let mut days = month.days().zip(rows).enumerate().map(|(at, (day, of))| {
        let chips = chips.by_ref().take(of.len().min(room));
        let chips = chips.map(|(place, row)| {
            let id = format!("table-chip-{}", view.open.named_by(row));
            let lit = view.open.fresh.row(row, cx);
            let (chip, said) = chip(view, row, by, id, lit, look);
            let chip = chip
                .aria_label(said)
                .aria_selected(view.open.is_beside(row));
            let chip = carried::card(view, row, at, chip, cx);
            items
                .item(place, chip, Role::ListBoxOption)
                .into_any_element()
        });
        let chips: Vec<AnyElement> = chips.collect();
        let left = of.len().saturating_sub(room);
        let cell = div()
            .group(DAY)
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(design::rem(2.))
            .px(space::XXS)
            .py(space::XXS)
            .border_r_1()
            .border_color(theme.border)
            .when(!month.holds(day), |cell| cell.bg(theme.surface))
            .when(over == Some(at), |cell| cell.bg(theme.accent_soft));
        cell.child(head_of_day(
            view,
            (day, month.holds(day), left),
            by,
            look,
            cx,
        ))
        .children(chips)
    });
    let weeks: Vec<Div> = (0..month.weeks)
        .map(|_| {
            div()
                .flex_1()
                .min_h(WEEK_H)
                .flex()
                .border_b_1()
                .border_color(theme.border)
                .children(days.by_ref().take(7).collect::<Vec<Div>>())
        })
        .collect();
    let weeks = design::focus_shown(walked.build(), theme, |style| style)
        .min_h_full()
        .flex()
        .flex_col()
        .child(carried::places(div().flex_1().flex().flex_col(), cx).children(weeks));
    let page = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head(month, view.today, look, cx))
        .child(names(look))
        .child(
            div()
                .id("table-month")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(weeks),
        )
        .child(foot(view, by, look, cx));
    let lifted = |row| {
        let (chip, _) = chip(view, row, by, "table-chip-carried".to_owned(), None, look);
        chip.bg(theme.background)
            .border_1()
            .border_color(theme.border_strong)
            .into_any_element()
    };
    carried::over(view, page, lifted, cx)
}

/// The month, and at the other end the ways to another one and back to today.
fn head(month: Month, today: i32, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let turns = |to: Option<i32>| {
        cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.open.turned_to = to;
            view.open.lit.0 = 0;
            cx.notify();
        })
    };
    let before = design::icon("chevron-left", ladder.icon);
    let after = design::icon("chevron-right", ladder.icon);
    let before = design::icon_button(
        "table-month-before",
        before,
        say!(month_before),
        ladder,
        theme,
        turns(Some(month.turned(-1))),
    );
    let after = design::icon_button(
        "table-month-after",
        after,
        say!(month_after),
        ladder,
        theme,
        turns(Some(month.turned(1))),
    );
    let now = design::button("table-month-now", say!(today), ladder, theme, turns(None))
        .kind(design::Kind::Quiet)
        .enabled(!month.holds(today))
        .small();
    let name = words::month(month.year, month.month);
    let name = design::heading("table-month-name", name, 2, theme);
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::XXS)
        .h(design::rem(40.))
        .pl(space::BLOCK)
        .pr(space::SM)
        .child(design::beside(div().child(name)).flex_1())
        .child(before)
        .child(now)
        .child(after)
}

/// What the days go by, how many rows have none, and which mark is which choice.
fn foot(view: &Tables, by: u32, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let column = view.open.column(by);
    let column = column.or_else(|| view.open.gone.iter().find(|column| column.column == by));
    let heads = view.open.arranged.heads.iter();
    let elsewhere = heads.filter(|head| head.day().is_none());
    let elsewhere: usize = elsewhere.map(|head| head.rows).sum();
    let without = (elsewhere > 0).then(|| {
        let menu = Menu::Day(None);
        let opens = cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(menu, click, window, cx);
        });
        let name = say!(without_a_day, rows = elsewhere as u64);
        let button = design::button("table-no-day", name, ladder, theme, opens)
            .kind(design::Kind::Quiet)
            .small()
            .drops(view.has_open(menu));
        dropping(view, menu, button, cx)
    });
    let by = column.map(|column| say!(by_column, column = column.name.clone()));
    let said: Vec<String> = std::iter::once(grid::counted(view)).chain(by).collect();
    let choices = dots::of_rows(view);
    let marks = choices.into_iter().flat_map(|column| {
        let offered = column.choices.iter().filter(|choice| !choice.removed);
        offered.filter_map(|choice| {
            let dot = dots::dot(column, &Cell::Choice(choice.choice), theme)?;
            let mark = div().flex_none().flex().items_center().gap(space::XS);
            Some(mark.child(dot).child(choice.name.clone()))
        })
    });
    let marks: Vec<Div> = marks.collect();
    let key = choices.filter(|_| !marks.is_empty()).map(|column| {
        div()
            .id("table-colours")
            .min_w_0()
            .flex()
            .items_center()
            .gap(space::LG)
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .child(
                div()
                    .flex_none()
                    .font_weight(design::weight::MEDIUM)
                    .child(column.name.clone()),
            )
            .children(marks)
    });
    div()
        .id("table-count")
        .flex_none()
        .flex()
        .items_center()
        .gap(space::BLOCK)
        .h(FOOT_H)
        .px(space::BLOCK)
        .overflow_hidden()
        .border_t_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(div().min_w_0().truncate().child(said.join(" · ")))
        .children(without)
        .child(div().flex_1())
        .children(key)
}

fn names(look: Look) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let names =
        words::weekdays().map(|day| div().flex_1().min_w_0().truncate().px(space::SM).child(day));
    div()
        .flex_none()
        .flex()
        .py(space::XXS)
        .pr(design::bar_room(ladder.touch))
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .children(names)
}

/// The number of a day, how many more rows it has than there is room for, and a way to one more.
fn head_of_day(
    view: &Tables,
    (day, is_of_the_month, left): (i32, bool, usize),
    by: u32,
    look: Look,
    cx: &Context<Tables>,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let is_today = day == view.today;
    let number = div()
        .flex()
        .items_center()
        .justify_center()
        .min_w(design::rem(24.))
        .h(design::rem(24.))
        .font_weight(design::weight::MEDIUM)
        .when(is_today, |number| {
            number
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
        })
        .when(!is_today & !is_of_the_month, |number| {
            number.text_color(theme.muted)
        })
        .child(Date::of(day).day.to_string());
    let hover = theme.hover;
    let press = |id: String, name: String| {
        div()
            .id(SharedString::from(id))
            .role(Role::Button)
            .aria_label(name)
            .flex()
            .items_center()
            .h_full()
            .px(space::XXS)
            .rounded(design::rem(4.))
            .text_color(theme.muted)
            .hover(move |style| style.bg(hover))
    };
    let more = (left > 0).then(|| {
        let menu = Menu::Day(Some(day));
        let opens = cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(menu, click, window, cx);
        });
        let left = left as u64;
        let name = say!(more_on, count = left, day = words::day(day));
        let more = press(format!("table-day-more-{day}"), name)
            .focusable()
            .on_click(opens)
            .child(say!(more_here, count = left));
        dropping(view, menu, more, cx).h_full()
    });
    let adds = view.carries_cards().then(|| {
        let adds = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.adds_a_row_on(RowButton::Day, by, day, cx);
        });
        press(
            format!("table-day-add-{day}"),
            say!(new_row_in, name = words::day(day)),
        )
        .opacity(0.)
        .group_hover(DAY, |style| style.opacity(1.))
        .on_click(adds)
        .child(design::icon("plus", ladder.icon_row))
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(design::rem(24.))
        .text_type(ladder.secondary)
        .child(number)
        .child(div().flex_1())
        .children(adds)
        .children(more)
}

/// A row on its day, and what it says as it is read out.
fn chip(
    view: &Tables,
    row: u64,
    by: u32,
    id: String,
    lit: Option<Lit>,
    look: Look,
) -> (Stateful<Div>, String) {
    let Look { ladder, theme, .. } = look;
    let name = row_name(view, row);
    let at = match view.open.cell(row, by) {
        Cell::Day(day) => day.at.map(clock),
        _ => None,
    };
    let said = match at {
        Some(at) => format!("{at} {name}"),
        None => name,
    };
    let writing = view.open.writing_in_row(row);
    let aloud = here::aloud(view, &writing, said.clone());
    let here = here::name(view, &writing, &id).map(|name| name.right_0());
    let is_open = view.open.is_beside(row);
    let hover = theme.hover;
    let of = dots::of_rows(view);
    let dot = of.and_then(|of| dots::dot(of, &view.open.cell(row, of.column), theme));
    let chip = div()
        .id(SharedString::from(id))
        .flex_none()
        .w_full()
        .h(CHIP_H)
        .flex()
        .items_center()
        .gap(space::XS)
        .px(space::XS)
        .when(is_open, |chip| chip.bg(theme.highlight_soft))
        .when(!is_open, |chip| chip.hover(move |style| style.bg(hover)))
        .text_type(ladder.secondary)
        .relative()
        .children(fresh::light(lit, theme))
        .children(here::edge(view, &writing))
        .children(dot)
        .child(div().min_w_0().truncate().child(said))
        .children(fresh::writer(view, lit, look).map(|name| name.right_0()))
        .children(here);
    (chip, aloud)
}
