//! The days under each other, each with what it holds: how a phone shows them, and what a finger takes from one
//! of them to another (`lifts.rs`).
use view::design::{self, placeholder, space};
use view::prelude::*;
use view::{Bounds, Div, Hsla, Pixels, Sensor, Stateful, deferred, relative};

use super::{Look, block, here, week};
use crate::Calendar;
use crate::days::Day;
use crate::drawn::Drawn;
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
/// How much is seen of a row whose thing a finger took from it.
const LEFT_BEHIND: f32 = 0.45;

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

/// Tells where a part of a day lies, for as long as a finger has something over the days.
fn lies(view: &Calendar, part: &str, day: Day, cx: &Context<Calendar>) -> Option<Sensor> {
    let id = SharedString::from(format!("{part}-lies"));
    let part = id.clone();
    let told = cx.listener(move |view: &mut Calendar, lies: &Bounds<Pixels>, _, _| {
        view.lies.insert(part.clone(), (day, *lies));
    });
    let sensor = design::lies(id).on_bounds(told);
    view.has_a_finger_over_it().then_some(sensor)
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
    let id = SharedString::from(format!("calendar-day-{day}-all"));
    let lies = lies(view, &id, day, cx);
    div()
        .id(id)
        .relative()
        .w_full()
        .when(view.lands_on(day), |all| all.bg(theme.hover))
        .flex()
        .flex_col()
        // a day with nothing on it has a height too, so that it can be the first in sight
        .pb(space::HAIR)
        .children(rows)
        .children(comes)
        .children(lies)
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
    let ground = match here::is_of(view, &on) | view.lands_on(day) {
        true => theme.hover,
        false => theme.surface,
    };
    let head = div()
        .id(id.clone())
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(words::long_day(day, view.today))
        .relative()
        .w_full()
        .px(space::MD)
        .py(space::SM)
        .bg(ground)
        .child(name)
        .children(lies(view, &id, day, cx));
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

/// The clock of a thing and all that is told of it, side by side.
fn line(view: &Calendar, item: &Thing, drawn: &Drawn, day: Day, look: Look) -> [Div; 2] {
    let Look { ladder, theme, .. } = look;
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
    let name = block::colours(drawn, theme).name;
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
    let lead = block::lead(view, drawn, name, look).map(|lead| {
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
    [level(div()).flex_none().child(clock), inside]
}

fn beside_each_other() -> Div {
    div()
        .w_full()
        .flex_none()
        .flex()
        .items_start()
        .gap(space::XS)
        .pl(space::SM)
        .pr(space::MD)
        .py(space::XXS)
}

fn row(
    view: &Calendar,
    at: usize,
    day: Day,
    look: Look,
    cx: &Context<Calendar>,
) -> Option<AnyElement> {
    let (item, drawn) = week::of_item(view, at)?;
    // one thing may last over many days, and is a row in each
    let id = SharedString::from(format!("{}-on-{day}", drawn.of.id()));
    let line = || line(view, item, &drawn, day, look);
    let row = beside_each_other().relative();
    let row = block::opens_row(id.to_string(), row, view, (&drawn, day), look, cx);
    let row = match look.ladder.touch & view.is_taken_along(&drawn.of) {
        true => under_a_finger(row, (On::Thing(drawn.of.clone(), day), id), cx),
        false => row,
    };
    let lifted = view.is_lifted(&drawn.of, day);
    let there = line().map(|part| part.when(lifted.is_some(), |part| part.opacity(LEFT_BEHIND)));
    let lifted = lifted.map(|down| {
        let theme = look.theme;
        let lifted = beside_each_other()
            .id("calendar-lifted")
            .absolute()
            .left_0()
            .top(down)
            .bg(theme.surface_raised)
            .border_y_1()
            .border_color(theme.border_strong);
        deferred(lifted.children(line()))
    });
    Some(row.children(there).children(lifted).into_any_element())
}

/// What a finger that holds a row does from there on. The row that was held hears it, wherever it goes.
fn under_a_finger(
    row: Stateful<Div>,
    held: (On, SharedString),
    cx: &Context<Calendar>,
) -> Stateful<Div> {
    let moves = cx.listener(|view: &mut Calendar, finger: &MouseMoveEvent, _, cx| {
        view.takes_along(finger.position, cx);
    });
    let lifts_off = cx.listener(move |view: &mut Calendar, up: &MouseUpEvent, window, cx| {
        view.puts_down(held.clone(), up.position, window, cx);
    });
    let is_cut_off = cx.listener(|view: &mut Calendar, _: &(), _, cx| {
        view.puts_back_what_is_held(cx);
    });
    row.on_mouse_move(moves)
        .on_mouse_up(MouseButton::Left, lifts_off)
        .on_press_cancel(is_cut_off)
}
