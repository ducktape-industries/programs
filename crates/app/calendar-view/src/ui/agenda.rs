//! The days under each other, each with what it holds: how a phone shows them.
use view::design::{self, placeholder, space};
use view::prelude::*;
use view::{Div, Hsla, relative};

use super::{Look, block, here, week};
use crate::Calendar;
use crate::days::Day;
use crate::held::Thing;
use crate::laid::by_day;
use crate::offers::On;
use crate::words;

const CLOCK_W: f64 = 64.;
/// A line of a day that isn't read yet.
const COMING_H: f64 = 12.;
/// How many faces stand beside a name before they are counted.
const FACES: usize = 3;
/// How many lines a name takes at the most. The event's own page has it whole.
const NAME_LINES: usize = 3;

/// Every day, before the ones in sight and after them too, so that a day with nothing on it is seen to
/// be free. The name of the day that stands first is over the list. A name that comes to the top of the
/// list goes up there, so that nothing is ever read under the name of another day.
pub(super) fn list(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let (first, last) = view.window();
    let draws = cx.processor(move |view: &mut Calendar, at: usize, window, cx| {
        let look = Look {
            ladder: &window.ladder(),
            theme: cx.global::<Theme>(),
            alone: true,
        };
        let days = &view.rows.days;
        let day = days.day_at(at);
        if days.holds_what_is_on_it(at) {
            return whole(view, day, look, cx);
        }
        let id = SharedString::from(format!("calendar-day-{day}"));
        head(view, day, (id, !days.begins_at(at)), look, cx)
    });
    let days = view::list("calendar-list", view.rows.days.list.clone(), draws).size_full();
    let id = SharedString::new_static("calendar-day-in-sight");
    div()
        .id("calendar-days")
        .role(Role::Group)
        .aria_label(words::days(first, last))
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .child(head(view, first, (id, true), look, cx)),
        )
        .child(div().flex_1().min_h_0().child(days))
        .into_any_element()
}

/// What stands on a day, by its place among all that is held.
fn rows_of(view: &Calendar, day: Day) -> Vec<usize> {
    if !view.held.is_read(day) {
        return Vec::new();
    }
    let days = by_day(view.held.items(), day, day).into_iter();
    days.flat_map(|(_, rows)| rows).collect()
}

/// What a day holds. One that isn't read yet says that something may come.
fn whole(view: &Calendar, day: Day, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let theme = look.theme;
    let rows = rows_of(view, day).into_iter();
    let rows = rows.filter_map(|at| row(view, at, day, look, cx));
    let comes = (!view.held.is_read(day) & view.rows.days.is_near(day)).then(|| {
        let bar = placeholder::bar(theme.surface_raised);
        let bar = bar.w(relative(0.5)).h(design::rem(COMING_H));
        let id = SharedString::from(format!("calendar-day-{day}-coming"));
        let shapes = div()
            .pl(design::rem(CLOCK_W))
            .py(space::MD)
            .child(div().px(space::MD).child(bar));
        placeholder::region(id, say!(reading_the_days), shapes)
    });
    div()
        .id(SharedString::from(format!("calendar-day-{day}-all")))
        .w_full()
        .flex()
        .flex_col()
        // a day with nothing on it has a height too, so that it can be the first in sight
        .pb(space::HAIR)
        .children(rows)
        .children(comes)
        .into_any_element()
}

/// The name of a day, with room for it alone where it is read somewhere else.
fn head(
    view: &Calendar,
    day: Day,
    (id, is_said): (SharedString, bool),
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let theme = look.theme;
    let is_free = rows_of(view, day).is_empty();
    let day_and_month = div()
        .when(is_free, |name| name.text_color(theme.muted))
        .when(!is_free, |name| name.font_weight(theme.strong))
        .child(words::day_beside(day));
    let near = match day - view.today {
        0 => Some(say!(today)),
        1 => Some(say!(tomorrow)),
        _ => None,
    };
    let near = near.map(|near| div().text_color(theme.muted).child(near));
    let name = div()
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(look.ladder.label)
        .child(day_and_month)
        .children(near)
        .when(!is_said, Styled::invisible);
    let on = On::Day(day);
    let ground = match here::is_of(view, &on) {
        true => theme.hover,
        false => theme.surface,
    };
    let head = div()
        .id(id.clone())
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(words::long_day(day, view.today))
        .w_full()
        .px(space::MD)
        .py(space::SM)
        .bg(ground)
        .child(name);
    here::offers(head, view, (on, id), look, cx).into_any_element()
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
    let id = format!("{}-on-{day}", drawn.of.id());
    let row = div()
        .w_full()
        .flex_none()
        .flex()
        .items_start()
        .gap(space::XS)
        .pl(space::SM)
        .pr(space::MD)
        .py(space::XXS);
    let row = block::opens_row(id, row, view, (&drawn, day), look, cx);
    let clock = level(div()).flex_none().child(clock);
    Some(row.child(clock).child(inside).into_any_element())
}
