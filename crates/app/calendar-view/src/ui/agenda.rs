//! The days under each other, each with what it holds: how a phone shows them.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Hsla};

use super::{Look, block, week};
use crate::Calendar;
use crate::days::Day;
use crate::held::Thing;
use crate::laid::on_day;
use crate::words;

const CLOCK_W: f64 = 64.;
/// How many faces stand beside a name before they are counted.
const FACES: usize = 3;
/// How many lines a name takes at the most. The event's own page has it whole.
const NAME_LINES: usize = 3;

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
        .id(SharedString::from(format!("calendar-list-{first}")))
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

/// What stands beside a name, level with the first of its lines.
fn beside_the_name(look: Look) -> Div {
    div()
        .flex_none()
        .h(look.ladder.body.line_h())
        .flex()
        .items_center()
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
    let clock = clock.map(|clock| {
        let clock = div()
            .text_type(ladder.secondary)
            .figures()
            .text_color(theme.muted)
            .child(clock);
        design::on_baseline(clock, ladder.secondary.size, ladder.body.size)
    });
    let clock = beside_the_name(look)
        .w(design::rem(CLOCK_W))
        .justify_end()
        .children(clock);
    let name = block::colours(&drawn, theme).name;
    let title = div()
        .min_w_0()
        .line_clamp(NAME_LINES)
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
            block::faces(view, &drawn.who, of, FACES, look)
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
        .children(line);
    let lead = block::lead(view, &drawn, name, look).map(|lead| {
        beside_the_name(look)
            .w(ladder.avatar_inline.side)
            .justify_center()
            .child(lead)
    });
    let is_marked = drawn.is_due & !drawn.is_over;
    let clear = Hsla::transparent_black();
    let level = |part: Div| {
        part.flex()
            .items_start()
            .py(space::SM)
            .border_1()
            .border_color(clear)
    };
    let inside = level(div())
        .flex_1()
        .min_w_0()
        .gap(space::SM)
        .px(space::SM)
        .when(is_marked, |inside| inside.border_color(theme.border_strong))
        .children(lead)
        .child(words)
        .children(faces.map(|faces| beside_the_name(look).child(faces)));
    // one thing may last over many days, and is a row in each
    let row = div()
        .id(SharedString::from(format!("{}-on-{day}", drawn.of.id())))
        .w_full()
        .flex_none()
        .flex()
        .items_start()
        .gap(space::XS)
        .pl(space::SM)
        .pr(space::MD)
        .py(space::XXS);
    let row = block::opens_row(row, view, &drawn, look, cx);
    let clock = level(div()).flex_none().child(clock);
    Some(row.child(clock).child(inside).into_any_element())
}
