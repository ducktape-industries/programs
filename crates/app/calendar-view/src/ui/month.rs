//! The days of a month, each with the first things it holds, on one sheet with the months before it
//! and after it. On a phone a day has room for the beginning of each name alone, and a press anywhere
//! on it goes to the days from there on.
use view::design::{self, placeholder, space};
use view::prelude::*;
use view::{Bounds, Pixels, relative};

use super::{Look, block, here, week};
use crate::days::{Day, WEEK, date, is_weekend};
use crate::drawn::Drawn;
use crate::endless::IN_SIGHT;
use crate::held::Span;
use crate::laid::by_day;
use crate::moves::{Ground, dragged};
use crate::offers::On;
use crate::{Calendar, words};

/// How many lines a day has where the weeks are as low as they get.
const LINES: usize = 2;
const LINE_H: f64 = 22.;
const SMALL_LINE_H: f64 = 20.;
/// A day's number and the room around it and the lines.
const NUMBER_H: f64 = 32.;
const DAY_H: f64 = NUMBER_H + LINE_H * LINES as f64;
const SMALL_DAY_H: f64 = NUMBER_H + SMALL_LINE_H * LINES as f64;
/// A day this wide has room for a clock beside a name.
const CLOCK_FROM: f64 = 150.;

/// What a day has room for.
#[derive(Clone, Copy)]
struct Room {
    lines: usize,
    clocks: bool,
}

impl Room {
    /// How many of a day's things it shows. How many more there are takes a line too.
    fn of(self, things: usize) -> usize {
        match things > self.lines {
            true => self.lines - 1,
            false => things,
        }
    }
}

/// How high a week is drawn: as many stand in sight as any month has, where that leaves room for what
/// a day holds.
pub(crate) fn week_h(view: &Calendar, rem: Pixels) -> Pixels {
    let least = design::rem(if view.alone { SMALL_DAY_H } else { DAY_H });
    let shared = view.month_grid.size.height / IN_SIGHT as f32;
    shared.max(least.to_pixels(rem))
}

fn room(view: &Calendar, bar: Pixels, rem: Pixels) -> Room {
    let count = |pixels: Pixels| f64::from(f32::from(pixels));
    let of = |pixels: f64| count(design::rem(pixels).to_pixels(rem));
    let line = of(if view.alone { SMALL_LINE_H } else { LINE_H });
    let lines = (count(week_h(view, rem)) - of(NUMBER_H)) / line;
    let wide = count(view.month_grid.size.width - bar) / f64::from(WEEK);
    Room {
        lines: (lines as usize).max(LINES),
        clocks: wide >= of(CLOCK_FROM),
    }
}

pub(super) fn grid(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let (first, _) = view.window();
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
    let measures = cx.listener(|view: &mut Calendar, bounds: &Bounds<Pixels>, _, cx| {
        let ground = Ground {
            shares: vec![1.; WEEK as usize],
            size: bounds.size,
        };
        if view.month_grid != ground {
            view.month_grid = ground;
            view.rows.weeks.list.remeasure();
            cx.notify();
        }
    });
    let is_alone = look.alone;
    let draws = cx.processor(move |view: &mut Calendar, at: usize, window, cx| {
        let look = Look {
            ladder: &window.ladder(),
            theme: cx.global::<Theme>(),
            alone: is_alone,
        };
        days_of_a_week(view, view.rows.weeks.day_at(at), look, cx)
    });
    // how high a week is goes by the ground, so the weeks come once that is measured
    let is_measured = view.month_grid.size.height > px(0.);
    let weeks = is_measured
        .then(|| view::list("calendar-weeks", view.rows.weeks.list.clone(), draws).size_full());
    let ground = view::sensor("calendar-month-ground", div().size_full().children(weeks))
        .on_bounds(measures)
        .w_full()
        .flex_1()
        .min_h_0();
    div()
        .id("calendar-month")
        .role(Role::Group)
        .aria_label(words::month_and_year(view.day_in_sight()))
        .size_full()
        .flex()
        .flex_col()
        .children((!look.alone).then(|| div().border_t_1().border_color(theme.border)))
        .child(super::columns(look).children(names))
        .child(ground)
        .into_any_element()
}

fn days_of_a_week(view: &Calendar, monday: Day, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let theme = look.theme;
    let last = monday + WEEK - 1;
    let rem = cx.rem_size();
    let is_read = view.held.is_read(monday);
    let is_near = view.rows.weeks.is_near(monday);
    // what is known of a day that isn't read now may be over by now
    let items = if is_read { view.held.items() } else { &[] };
    let days = by_day(items, monday, last).into_iter();
    let has = room(view, design::bar_room(look.ladder.touch), rem);
    let days: Vec<AnyElement> = match (is_near, look.alone) {
        (false, _) => days.map(|(day, _)| far(view, day, look)).collect(),
        (true, true) => days
            .map(|(day, things)| small(view, (day, things), has, look, cx))
            .collect(),
        (true, false) => {
            let to = goes_to(view, rem);
            let days = days.map(|(day, things)| {
                let is_under = to == Some(day);
                whole(view, (day, things), is_under, has, look, cx)
            });
            days.collect()
        }
    };
    let comes = is_near & !is_read;
    div()
        .id(SharedString::from(format!("calendar-week-{monday}")))
        .relative()
        .w_full()
        .h(week_h(view, rem))
        .flex()
        .border_t_1()
        .border_color(theme.border)
        .children(days)
        .children(comes.then(|| coming(monday, theme)))
        .into_any_element()
}

/// Where the things of a week will stand, so that days nobody has read yet don't look free.
fn coming(monday: Day, theme: &Theme) -> impl IntoElement + use<> {
    let bars = (0..WEEK).map(|_| {
        let bar = placeholder::bar(theme.surface_raised);
        let bar = bar.w(relative(0.7)).h(design::rem(LINE_H / 2.));
        div().flex_1().flex().justify_center().child(bar)
    });
    let bars = div().w_full().flex().children(bars);
    let id = SharedString::from(format!("calendar-week-{monday}-coming"));
    placeholder::region(id, say!(reading_the_days), bars)
        .absolute()
        .left_0()
        .right_0()
        .top(design::rem(NUMBER_H))
}

/// The day under what is held by hand.
fn goes_to(view: &Calendar, rem: Pixels) -> Option<Day> {
    let drag = view.drag.as_ref()?;
    let drawn = view.drawn(view.held.find(&drag.of)?)?;
    let was = (drawn.starts, drawn.ends);
    let weeks = (Span::Month, view.window().0);
    let step = f32::from(week_h(view, rem));
    let to = dragged(drag, was, &view.month_grid, weeks, step);
    (to != was).then_some(to.0.day)
}

/// The first day of a month says which one begins with it.
fn number(view: &Calendar, day: Day, look: Look) -> view::Div {
    let theme = look.theme;
    let is_today = day == view.today;
    let is_elsewhere = date(day).month != date(view.day_in_sight()).month;
    let is_first = date(day).day == 1;
    let words = match is_first {
        true => words::day_and_month(day),
        false => date(day).day.to_string(),
    };
    div()
        .flex_none()
        .h(design::rem(24.))
        .min_w(design::rem(24.))
        .px(space::XXS)
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .whitespace_nowrap()
        .when(is_first & look.alone, |number| {
            number.text_type(look.ladder.secondary)
        })
        .when(is_first | is_today, |number| {
            number.font_weight(theme.strong)
        })
        .when(is_elsewhere, |number| number.text_color(theme.muted))
        .when(is_today, |number| {
            number
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
        })
        .child(words)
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
        .when(block::stands_out(view, &drawn.of), |line| {
            line.bg(theme.surface_raised)
        })
        .child(block::line(view, drawn, colours.name, look))
        .children(clock)
}

/// The box of a day beside the others of its week.
fn cell(day: Day, theme: &Theme) -> view::Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .p(space::XXS)
        .border_l_1()
        .border_color(theme.border)
        .when(is_weekend(day), |cell| cell.bg(theme.surface))
}

/// A day that is drawn before anybody scrolls to it, by its number alone.
fn far(view: &Calendar, day: Day, look: Look) -> AnyElement {
    let number = number(view, day, look);
    match look.alone {
        true => div()
            .flex_1()
            .min_w_0()
            .flex()
            .justify_center()
            .pt(space::XXS)
            .child(number)
            .into_any_element(),
        false => cell(day, look.theme)
            .child(div().flex().child(number))
            .into_any_element(),
    }
}

fn whole(
    view: &Calendar,
    (day, things): (Day, Vec<usize>),
    is_under: bool,
    has: Room,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let shown = has.of(things.len());
    let left = things.len() - shown;
    let lines = things.into_iter().take(shown).filter_map(|at| {
        let (_, drawn) = week::of_item(view, at)?;
        // what lasts over some days is a thing to press in each of them
        let id = block::id_on(&drawn, day);
        let line = line(view, &drawn, day, has.clocks, look);
        let line = week::held(view, (id, day), &drawn, line, None, look, cx);
        Some(
            div()
                .flex_none()
                .w_full()
                .h(design::rem(LINE_H))
                .pb(space::HAIR)
                // the day under it is pressed where nothing lies over it
                .block_mouse_except_scroll()
                .child(line),
        )
    });
    let lines: Vec<_> = lines.collect();
    let opens =
        || cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| view.shows_day(day, cx));
    let more = (left > 0).then(|| {
        let id = SharedString::from(format!("calendar-more-{day}"));
        let words = say!(more_things, things = left as u64);
        design::button(id, words, ladder, theme, opens())
            .kind(design::Kind::Quiet)
            .small()
            .flush()
    });
    let on = On::Day(day);
    let id = SharedString::from(format!("calendar-day-{day}"));
    let head = div()
        .id(id.clone())
        .role(Role::Button)
        .aria_label(words::long_day(day, view.today))
        .focusable()
        .on_click(opens())
        .flex_none()
        .child(number(view, day, look));
    let head = here::offers(head, view, (on.clone(), id.clone()), look, cx);
    let head = design::focus_shown(head, theme, |style| style);
    let makes = cx.listener(move |view: &mut Calendar, press: &MouseDownEvent, _, cx| {
        if press.click_count == 2 {
            view.makes(Some(view.next_hour_on(day)), cx);
        }
    });
    let cell = cell(day, theme)
        .id(SharedString::from(format!("calendar-day-{day}-all")))
        .role(Role::Group)
        .aria_label(words::long_day(day, view.today))
        .h_full()
        .when(!ladder.touch, |cell| {
            cell.on_mouse_down(MouseButton::Left, makes)
        })
        .when(here::is_of(view, &on), |cell| cell.bg(theme.hover))
        .when(is_under, |cell| cell.bg(theme.accent_soft))
        .child(div().flex().child(head))
        .children(lines)
        .children(more);
    here::pressed(cell, (on, id), look, cx).into_any_element()
}

/// The beginning of a name, cut where the day ends: dots would take what little room it has.
fn named(drawn: &Drawn, theme: &Theme) -> view::Div {
    let colours = block::colours(drawn, theme);
    let name = div()
        .size_full()
        .flex()
        .items_center()
        .px(space::HAIR)
        .overflow_hidden()
        .whitespace_nowrap()
        .bg(colours.ground)
        .text_color(colours.name)
        .when(drawn.is_off, Styled::line_through)
        .child(drawn.title.clone());
    small_line(theme).child(name)
}

fn small_line(theme: &Theme) -> view::Div {
    div()
        .flex_none()
        .w_full()
        .h(design::rem(SMALL_LINE_H))
        .pb(space::HAIR)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
}

/// A day on a phone: its number and the names of the first things in it.
fn small(
    view: &Calendar,
    (day, things): (Day, Vec<usize>),
    has: Room,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let theme = look.theme;
    let count = things.len();
    let shown = has.of(count);
    let left = count - shown;
    let names = things.into_iter().take(shown).filter_map(|at| {
        let (_, drawn) = week::of_item(view, at)?;
        Some(named(&drawn, theme))
    });
    let names: Vec<_> = names.collect();
    let more = (left > 0).then(|| {
        let line = small_line(theme).flex().justify_center();
        line.child(format!("+{left}"))
    });
    let opens =
        cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| view.shows_day(day, cx));
    let name = words::long_day(day, view.today);
    let name = match count {
        0 => name,
        _ => say!(day_with_things, day = name, things = count as u64),
    };
    let on = On::Day(day);
    let id = SharedString::from(format!("calendar-day-{day}"));
    let cell = div()
        .id(id.clone())
        .role(Role::Button)
        .aria_label(name)
        .focusable()
        .on_click(opens)
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .overflow_hidden()
        .px(space::HAIR)
        .pt(space::XXS)
        .when(here::is_of(view, &on), |cell| cell.bg(theme.hover))
        .child(number(view, day, look).mb(space::XXS))
        .children(names)
        .children(more);
    let cell = here::offers(cell, view, (on, id), look, cx);
    design::pressed(cell, look.ladder).into_any_element()
}
