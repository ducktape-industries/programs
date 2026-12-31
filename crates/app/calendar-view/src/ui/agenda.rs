//! The days under each other, each with what it holds: how a phone shows them.
use view::design::{self, space};
use view::prelude::*;

use super::{Look, block, week};
use crate::Calendar;
use crate::days::Day;
use crate::held::Thing;
use crate::laid::on_day;
use crate::words;

const CLOCK_W: f64 = 64.;

pub(super) fn list(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let (first, last) = view.window();
    let items = view.held.items();
    let days = (first..=last).map(|day| (day, on_day(items, day)));
    let days: Vec<(Day, Vec<usize>)> = days.filter(|(_, here)| !here.is_empty()).collect();
    let nothing = days.is_empty().then(|| {
        let title = say!(nothing_on_these_days);
        let empty = design::empty_state("calendar-empty", "calendar", title, "", ladder, theme);
        div().flex_none().py(space::XL).child(empty)
    });
    let days = days.into_iter().map(|(day, here)| {
        let rows = here
            .into_iter()
            .filter_map(|at| row(view, at, day, look, cx));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(head(view, day, look))
            .children(rows)
    });
    div()
        .id("calendar-list")
        .role(Role::Group)
        .aria_label(words::days(first, last))
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(nothing)
        .children(days)
        .child(super::list_end())
        .into_any_element()
}

fn head(view: &Calendar, day: Day, look: Look) -> impl IntoElement + use<> {
    let theme = look.theme;
    let near = match day - view.today {
        0 => Some(say!(today)),
        1 => Some(say!(tomorrow)),
        _ => None,
    };
    let near = near.map(|near| div().text_color(theme.muted).child(near));
    let named = if crate::days::date(day).month == crate::days::date(view.day()).month {
        words::short_day(day)
    } else {
        words::day_beside(day)
    };
    let day_name = div().font_weight(theme.strong).child(named);
    div()
        .id(SharedString::from(format!("calendar-day-{day}")))
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(words::long_day(day, view.today))
        .flex_none()
        .flex()
        .items_center()
        .gap(space::XS)
        .px(space::MD)
        .py(space::SM)
        .bg(theme.surface)
        .text_type(look.ladder.label)
        .child(day_name)
        .children(near)
}

fn row(
    view: &Calendar,
    at: usize,
    day: Day,
    look: Look,
    cx: &Context<Calendar>,
) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let (item, drawn) = week::of_item(view, at)?;
    let clock = drawn
        .starts
        .minute
        .filter(|_| drawn.starts.day == day)
        .map(words::clock);
    let clock = div()
        .flex_none()
        .w(design::rem(CLOCK_W))
        .flex()
        .justify_end()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .children(clock);
    let name = block::colours(&drawn, theme).name;
    let title = div()
        .min_w_0()
        .whitespace_normal()
        .text_type(ladder.body)
        .text_color(name)
        .when(drawn.is_due, |title| title.font_weight(theme.strong))
        .when(drawn.is_off, Styled::line_through)
        .child(drawn.title.clone());
    let line = drawn.line.clone().map(|line| {
        div()
            .whitespace_normal()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(line)
    });
    let faces = match item {
        Thing::Event(shown) => {
            let of = shown.in_it as usize;
            let of = of.saturating_sub(usize::from(shown.people.len() > drawn.who.len()));
            block::faces(view, &drawn.who, of, look)
        }
        Thing::Listed(_) => None,
    };
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(title)
        .children(line)
        .children(faces);
    let is_marked = drawn.is_due & !drawn.is_over;
    let inside = div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::SM)
        .py(space::SM)
        .border_1()
        .border_color(if is_marked {
            theme.border_strong
        } else {
            theme.background
        })
        .children(block::lead(view, &drawn, name, look))
        .child(words);
    // one thing may last over many days, and is a row in each
    let row = div()
        .id(SharedString::from(format!("{}-on-{day}", drawn.of.id())))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::XS)
        .pl(space::SM)
        .pr(space::MD)
        .py(space::XXS);
    let row = block::opens_row(row, view, &drawn, look, cx);
    Some(row.child(clock).child(inside).into_any_element())
}
