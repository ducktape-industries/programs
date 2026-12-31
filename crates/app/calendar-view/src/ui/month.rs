//! Six weeks of days, each with the first things it holds. On a phone a day has room only for how
//! much that is, and a press on it goes to the days from there on.
use view::design::{self, space};
use view::prelude::*;
use view::{Bounds, Pixels};

use super::{Look, block, week};
use crate::days::{Day, WEEK, date};
use crate::drawn::Drawn;
use crate::held::Span;
use crate::laid::on_day;
use crate::moves::{Ground, dragged};
use crate::{Calendar, words};

/// How many marks a day on a phone has at the most.
const MARKS: usize = 3;
/// How many lines a day has where the weeks are as low as they get.
const LINES: usize = 2;
const LINE_H: f64 = 22.;
/// A day's number and the room around it and the lines.
const NUMBER_H: f64 = 32.;
const DAY_H: f64 = NUMBER_H + LINE_H * LINES as f64;
/// A day this wide has room for a clock beside a name.
const CLOCK_FROM: f64 = 150.;

/// What the days have room for, by the height of the weeks and the width of a day.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Room {
    lines: usize,
    clocks: bool,
}

fn room(ground: &Ground, weeks: i32, rem: Pixels) -> Room {
    let day = f64::from(f32::from(ground.size.height)) / f64::from(weeks);
    let rem = |pixels: f64| f64::from(f32::from(design::rem(pixels).to_pixels(rem)));
    let lines = (day - rem(NUMBER_H)) / rem(LINE_H);
    let wide = f64::from(f32::from(ground.size.width)) / f64::from(WEEK);
    Room {
        lines: (lines as usize).max(LINES),
        clocks: wide >= rem(CLOCK_FROM),
    }
}

pub(super) fn grid(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let (first, last) = view.window();
    let names = (first..first + WEEK).map(|day| {
        let name = match look.alone {
            true => words::weekday_letter(day),
            false => words::weekday_short(day).to_owned(),
        };
        div()
            .flex_1()
            .min_w_0()
            .px(space::SM)
            .py(space::XS)
            .when(look.alone, |name| name.flex().justify_center())
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(name)
    });
    let to = goes_to(view, first);
    let count = (last - first + 1) / WEEK;
    let rem = cx.rem_size();
    let has = room(&view.month_grid, count, rem);
    let weeks = (first..=last).step_by(WEEK as usize).map(|monday| {
        let days = (monday..monday + WEEK).map(|day| match look.alone {
            true => small(view, day, look, cx),
            false => whole(view, day, to == Some(day), has, look, cx),
        });
        let days: Vec<AnyElement> = days.collect();
        div()
            .flex_1()
            .min_h(design::rem(if look.alone { 56. } else { DAY_H }))
            .flex()
            .border_t_1()
            .border_color(theme.border)
            .children(days)
    });
    let weeks: Vec<_> = weeks.collect();
    let measures = cx.listener(move |view: &mut Calendar, bounds: &Bounds<Pixels>, _, cx| {
        view.month_grid = Ground {
            shares: vec![1.; WEEK as usize],
            size: bounds.size,
        };
        if room(&view.month_grid, count, rem) != has {
            cx.notify();
        }
    });
    let weeks = div().w_full().h_full().flex().flex_col().children(weeks);
    let weeks = view::sensor("calendar-month-ground", weeks)
        .on_bounds(measures)
        .w_full()
        .flex_1();
    div()
        .size_full()
        .flex()
        .flex_col()
        .children((!look.alone).then(|| div().border_t_1().border_color(theme.border)))
        .child(super::columns(look).children(names))
        .child(
            div()
                .id("calendar-month")
                .role(Role::Group)
                .aria_label(words::month_and_year(view.day()))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(weeks),
        )
        .into_any_element()
}

/// The day under what is held by hand.
fn goes_to(view: &Calendar, first: Day) -> Option<Day> {
    let drag = view.drag.as_ref()?;
    let drawn = view.drawn(view.held.find(&drag.of)?)?;
    let was = (drawn.starts, drawn.ends);
    let to = dragged(drag, was, &view.month_grid, (Span::Month, first), 1.);
    (to != was).then_some(to.0.day)
}

fn number(view: &Calendar, day: Day, look: Look) -> impl IntoElement + use<> {
    let theme = look.theme;
    let is_today = day == view.today;
    let is_elsewhere = date(day).month != date(view.day()).month;
    div()
        .flex_none()
        .size(design::rem(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .when(is_elsewhere, |number| number.text_color(theme.muted))
        .when(is_today, |number| {
            number
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
                .font_weight(theme.strong)
        })
        .child(date(day).day.to_string())
}

/// One thing on a day. A month holds a hundred of them, so only what takes whole days has an edge all
/// round: what has a clock is led by its colour, and ends with when it begins.
fn line(view: &Calendar, drawn: &Drawn, day: Day, clocks: bool, look: Look) -> view::Div {
    let Look { ladder, theme, .. } = look;
    let Some(minute) = drawn.starts.minute else {
        return week::chip(view, drawn, look);
    };
    let colours = block::colours(drawn, theme);
    let clock = (clocks & (drawn.starts.day == day)).then(|| {
        div()
            .flex_none()
            .text_color(theme.muted)
            .child(words::clock(minute))
    });
    div()
        .size_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(space::XS)
        .px(space::XS)
        .border_l_2()
        .border_color(colours.edge)
        .text_type(ladder.secondary)
        .when(block::is_open(view, &drawn.of), |line| {
            line.bg(theme.surface_raised)
        })
        .child(block::line(view, drawn, colours.name, look))
        .children(clock)
}

fn whole(
    view: &Calendar,
    day: Day,
    is_under: bool,
    has: Room,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let here = on_day(view.held.items(), day);
    let is_too_much = here.len() > has.lines;
    let shown = match is_too_much {
        true => has.lines - 1,
        false => here.len(),
    };
    let left = here.len() - shown;
    let lines = here.into_iter().take(shown).filter_map(|at| {
        let (_, drawn) = week::of_item(view, at)?;
        // what lasts over some days is a thing to press in each of them
        let id = block::id_on(&drawn, day);
        let line = line(view, &drawn, day, has.clocks, look);
        let line = week::held(view, id, &drawn, line, None, look, cx);
        Some(
            div()
                .flex_none()
                .w_full()
                .h(design::rem(LINE_H))
                .pb(space::HAIR)
                .child(line),
        )
    });
    let lines: Vec<_> = lines.collect();
    let opens = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| shows(view, day, cx));
    let more = (left > 0).then(|| {
        let id = SharedString::from(format!("calendar-more-{day}"));
        let words = say!(more_things, things = left as u64);
        design::button(id, words, ladder, theme, opens)
            .kind(design::Kind::Quiet)
            .small()
            .flush()
    });
    let opens = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| shows(view, day, cx));
    let head = div()
        .id(SharedString::from(format!("calendar-day-{day}")))
        .role(Role::Button)
        .aria_label(words::long_day(day, view.today))
        .focusable()
        .on_click(opens)
        .flex_none()
        .child(number(view, day, look));
    let head = design::focus_shown(head, theme, |style| style);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .p(space::XXS)
        .border_l_1()
        .border_color(theme.border)
        .when(crate::days::is_weekend(day), |cell| cell.bg(theme.surface))
        .when(is_under, |cell| cell.bg(theme.accent_soft))
        .child(div().flex().child(head))
        .children(lines)
        .children(more)
        .into_any_element()
}

fn shows(view: &mut Calendar, day: Day, cx: &mut Context<Calendar>) {
    view.at = Some(day);
    view.shows_span(Span::Day, cx);
}

/// A day on a phone: its number, and a mark for each of the first things in it.
fn small(view: &Calendar, day: Day, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let theme = look.theme;
    let here = on_day(view.held.items(), day);
    let things = here.len();
    let marks = here.into_iter().take(MARKS).filter_map(|at| {
        let (_, drawn) = week::of_item(view, at)?;
        let colour = block::colours(&drawn, theme).name;
        Some(div().size(design::rem(5.)).rounded_full().bg(colour))
    });
    let marks: Vec<_> = marks.collect();
    let opens = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| shows(view, day, cx));
    let name = words::long_day(day, view.today);
    let name = match things {
        0 => name,
        _ => say!(day_with_things, day = name, things = things as u64),
    };
    let cell = div()
        .id(SharedString::from(format!("calendar-day-{day}")))
        .role(Role::Button)
        .aria_label(name)
        .focusable()
        .on_click(opens)
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(space::XXS)
        .py(space::XS)
        .child(number(view, day, look))
        .child(div().flex().gap(space::HAIR).children(marks));
    design::pressed(cell, look.ladder).into_any_element()
}
