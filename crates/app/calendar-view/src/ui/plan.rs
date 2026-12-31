//! What leads to what over six weeks: every plan with its steps under each other, each step where
//! it stands in time and joined to the one before it. A phone lists the steps with their days.
use view::design::{self, space};
use view::prelude::*;
use view::{Bounds, Pixels, relative};

use super::{Look, block, week};
use crate::days::{At, Day, WEEK, date, is_weekend};
use crate::drawn::{Drawn, Tone};
use crate::held::{Of, Span, Thing};
use crate::moves::{Ground, dragged};
use crate::plans::{Plan, plans as joined};
use crate::{Calendar, words};

const NAMES_W: f64 = 256.;
const STEP_H: f64 = 34.;
const BAR_H: f64 = 22.;

pub(super) fn plans(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let plans = joined(view.held.items(), view.window());
    if plans.is_empty() {
        let (title, about) = (say!(no_plans), say!(what_makes_a_plan));
        let glyph = "chart-gantt";
        let empty = design::empty_state("calendar-no-plans", glyph, title, about, ladder, theme);
        return empty.size_full().into_any_element();
    }
    let drawn = plans.iter().map(|plan| match look.alone {
        true => listed(view, plan, look, cx),
        false => charted(view, plan, look, cx),
    });
    let drawn: Vec<AnyElement> = drawn.collect();
    let list = div()
        .id("calendar-plans")
        .role(Role::List)
        .aria_label(say!(plans))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(drawn)
        .children(look.alone.then(super::list_end));
    div()
        .size_full()
        .flex()
        .flex_col()
        .children((!look.alone).then(|| weeks(view, look, cx)))
        .child(list)
        .into_any_element()
}

/// Where some days stand in the six weeks: how far in they begin and how wide they are.
fn place(view: &Calendar, first: Day, last: Day) -> Option<(f32, f32)> {
    let (from, until) = view.window();
    let days = (until - from + 1) as f32;
    let (first, last) = (first.max(from), last.min(until));
    (first <= last).then(|| {
        (
            (first - from) as f32 / days,
            (last - first + 1) as f32 / days,
        )
    })
}

fn weeks(view: &Calendar, look: Look, cx: &Context<Calendar>) -> impl IntoElement + use<> {
    let theme = look.theme;
    let (first, last) = view.window();
    let weeks = (first..=last).step_by(WEEK as usize).map(|monday| {
        let of = date(monday);
        let month = words::month_short(of.month).to_owned();
        div()
            .flex_1()
            .px(space::SM)
            .border_l_1()
            .border_color(theme.border)
            .child(say!(day_and_month, day = of.day, month))
    });
    let weeks: Vec<_> = weeks.collect();
    let measures = cx.listener(move |view: &mut Calendar, bounds: &Bounds<Pixels>, _, _| {
        view.plan_grid = Ground {
            shares: vec![1.; (last - first + 1) as usize],
            size: bounds.size,
        };
    });
    let weeks = view::sensor(
        "calendar-plan-ground",
        div().w_full().flex().children(weeks),
    );
    super::columns(look)
        .items_center()
        .h(design::rem(STEP_H))
        .border_t_1()
        .border_b_1()
        .border_color(theme.border)
        .text_type(look.ladder.secondary)
        .text_color(theme.muted)
        .child(div().flex_none().w(design::rem(NAMES_W)))
        .child(weeks.on_bounds(measures).flex_1().min_w_0())
}

/// By what it is called by, and not by where that stands among the items, which is another place once
/// others are read.
fn plan_id(view: &Calendar, plan: &Plan) -> SharedString {
    let named = view.held.items().get(plan.named_by).map(Of::item);
    let named = named.map(|of| of.id()).unwrap_or_default();
    format!("calendar-plan-{named}").into()
}

/// What a plan is called, and when it has to be done.
fn head(view: &Calendar, plan: &Plan, look: Look) -> Option<impl IntoElement + use<>> {
    let theme = look.theme;
    if plan.steps.len() == 1 {
        return None;
    }
    let (_, named) = week::of_item(view, plan.named_by)?;
    let late = plan.steps.iter().filter_map(|at| week::of_item(view, *at));
    let late = late
        .map(|(_, drawn)| drawn)
        .find(|drawn| drawn.is_due & (drawn.tone == Tone::Late));
    let (words, colour) = match late {
        Some(late) => {
            let day = words::day_beside(late.starts.day);
            let words = if late.of == named.of {
                say!(was_due_on, day)
            } else {
                say!(was_due, name = late.title, day)
            };
            (words, theme.danger)
        }
        None if named.is_due => {
            let words = match named.is_over {
                true => named.line.clone().unwrap_or_else(|| say!(done).to_owned()),
                false => say!(due_on, day = words::day_beside(named.starts.day)),
            };
            (words, theme.muted)
        }
        None => (String::new(), theme.muted),
    };
    let id = SharedString::from(format!("{}-plan", named.of.id()));
    let name = div()
        .flex_none()
        .max_w_full()
        .whitespace_normal()
        .font_weight(theme.strong)
        .when(!look.alone, |name| name.w(design::rem(NAMES_W - 16.)))
        .child(named.title.clone());
    let words = (!words.is_empty()).then(|| {
        div()
            .min_w_0()
            .whitespace_normal()
            .text_type(look.ladder.secondary)
            .text_color(colour)
            .child(words)
    });
    Some(
        div()
            .id(id)
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(named.title)
            .flex_none()
            .flex()
            .map(|row| {
                if look.alone {
                    row.flex_col().py(space::SM).gap(space::HAIR)
                } else {
                    row.items_center().py(space::XS).gap(space::SM)
                }
            })
            .min_h(design::rem(STEP_H + 4.))
            .px(space::MD)
            .bg(theme.surface_raised)
            .child(name)
            .children(words),
    )
}

fn when(drawn: &Drawn) -> String {
    let first = words::day_beside(drawn.starts.day);
    match drawn.starts.day == drawn.ends.day {
        true => first,
        false => say!(
            from_until,
            from = first,
            until = words::day_beside(drawn.ends.day)
        ),
    }
}

fn name(drawn: &Drawn, theme: &Theme) -> view::Hsla {
    block::colours(drawn, theme).name
}

fn date_colour(drawn: &Drawn, theme: &Theme) -> view::Hsla {
    match drawn.tone {
        Tone::Early | Tone::Late => theme.danger,
        _ => theme.muted,
    }
}

/// Whose it is, by the face or the flag that leads it.
fn leads(view: &Calendar, drawn: &Drawn, look: Look) -> AnyElement {
    let lead = block::lead(view, drawn, name(drawn, look.theme), look);
    let lead = lead.or_else(|| {
        let first = drawn.who.first()?;
        Some(block::face(view, *first, look).into_any_element())
    });
    let lead = lead.unwrap_or_else(|| div().into_any_element());
    div()
        .flex_none()
        .w(design::rem(24.))
        .flex()
        .justify_center()
        .child(lead)
        .into_any_element()
}

fn charted(view: &Calendar, plan: &Plan, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let theme = look.theme;
    let steps: Vec<Drawn> = plan
        .steps
        .iter()
        .filter_map(|at| week::of_item(view, *at))
        .map(|(_, drawn)| drawn)
        .collect();
    let names = steps.iter().map(|drawn| {
        let id = format!("{}-name", drawn.of.id());
        let row = div()
            .h(design::rem(STEP_H))
            .flex()
            .items_center()
            .gap(space::SM)
            .px(space::MD)
            .when(block::steps_back(view, &drawn.of), |row| row.opacity(0.45));
        let title = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(name(drawn, theme))
            .child(drawn.title.clone());
        let row = row.child(leads(view, drawn, look)).child(title);
        block::opens_row(id, row, view, (drawn, drawn.starts.day), look, cx)
    });
    let names: Vec<_> = names.collect();
    let (first, last) = view.window();
    let weekends = (first..=last)
        .filter(|day| is_weekend(*day))
        .filter_map(|day| {
            let (left, wide) = place(view, day, day)?;
            Some(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(left))
                    .w(relative(wide)),
            )
        });
    let weekends: Vec<_> = weekends.map(|day| day.bg(theme.surface)).collect();
    let today = place(view, view.today, view.today).map(|(left, wide)| {
        let line = div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(design::rem(1.5))
            .bg(theme.danger);
        line.left(relative(left + wide / 2.))
    });
    let bars = steps.iter().enumerate();
    let bars = bars.filter_map(|(at, drawn)| bar(view, at, drawn, look, cx));
    let bars: Vec<_> = bars.collect();
    let lines = joins(view, plan, &steps, theme);
    let chart = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h(design::rem(steps.len() as f64 * STEP_H))
        .overflow_hidden()
        .border_l_1()
        .border_color(theme.border)
        .children(weekends)
        .children(lines)
        .children(today)
        .children(bars);
    let names = div()
        .flex_none()
        .w(design::rem(NAMES_W))
        .flex()
        .flex_col()
        .children(names);
    div()
        .id(plan_id(view, plan))
        .role(Role::ListItem)
        .flex_none()
        .border_b_1()
        .border_color(look.theme.border)
        .flex()
        .flex_col()
        .children(head(view, plan, look))
        .child(div().flex().child(names).child(chart))
        .into_any_element()
}

/// A line from each step down to the next one that comes after it.
fn joins(view: &Calendar, plan: &Plan, steps: &[Drawn], theme: &Theme) -> Vec<AnyElement> {
    let items = view.held.items();
    let of = |event: calendar_contract::EventId| {
        steps
            .iter()
            .position(|step| matches!(step.of, Of::Event(one, _) if one == event))
    };
    let joins = plan.steps.iter().enumerate().filter_map(|(at, item)| {
        let Thing::Event(shown) = items.get(*item)? else {
            return None;
        };
        let before = shown
            .after
            .iter()
            .filter_map(|event| of(*event))
            .filter(|one| *one < at)
            .max()?;
        let (from, _) = place(view, steps[before].starts.day, steps[before].starts.day)?;
        let (to, _) = place(view, steps[at].starts.day, steps[at].starts.day)?;
        let top = before as f64 * STEP_H + (STEP_H + BAR_H) / 2.;
        let bottom = at as f64 * STEP_H + STEP_H / 2.;
        let line = div()
            .absolute()
            .left(relative(from))
            .w(relative((to - from).max(0.)))
            .top(design::rem(top))
            .h(design::rem(bottom - top))
            .ml(design::rem(8.))
            .border_l_1()
            .border_b_1()
            .border_color(theme.border_strong);
        Some(line.into_any_element())
    });
    joins.collect()
}

fn bar(
    view: &Calendar,
    at: usize,
    drawn: &Drawn,
    look: Look,
    cx: &Context<Calendar>,
) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let to = under_the_hand(view, drawn).unwrap_or((drawn.starts, drawn.ends));
    let (left, wide) = place(view, to.0.day, to.1.day)?;
    let colours = block::colours(drawn, theme);
    let is_open = block::stands_out(view, &drawn.of);
    let content = div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .map(|bar| match drawn.is_due {
            true => bar
                .bg(theme.background)
                .border_1()
                .border_color(colours.edge),
            false => bar
                .bg(colours.ground)
                .border_l_2()
                .border_color(colours.edge),
        })
        .when(is_open, |bar| bar.border_1().border_color(theme.foreground));
    let id = format!("{}-bar", drawn.of.id());
    let content = week::held(view, (id, drawn.starts.day), drawn, content, None, look, cx);
    let day = Drawn {
        starts: to.0,
        ends: to.1,
        ..drawn.clone()
    };
    let right = (1. - left - wide).max(0.);
    let words = div()
        .absolute()
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .map(|date| {
            if left > right {
                date.left_0()
                    .right(relative(1. - left))
                    .justify_end()
                    .pr(space::SM)
            } else {
                date.left(relative(left + wide)).right_0().pl(space::SM)
            }
        })
        .text_type(ladder.secondary)
        .text_color(date_colour(drawn, theme))
        .child(
            div()
                .min_w_0()
                .bg(theme.background)
                .truncate()
                .child(when(&day)),
        );
    let place = div()
        .absolute()
        .top(design::rem(at as f64 * STEP_H + (STEP_H - BAR_H) / 2.))
        .left_0()
        .right_0()
        .h(design::rem(BAR_H))
        .child(
            div()
                .absolute()
                .left(relative(left))
                .w(relative(wide))
                .h_full()
                .child(content),
        )
        .child(words);
    Some(place.into_any_element())
}

/// Where the hand that holds it would leave it.
fn under_the_hand(view: &Calendar, drawn: &Drawn) -> Option<(At, At)> {
    let drag = view.drag.as_ref().filter(|drag| drag.of == drawn.of)?;
    let was = (drawn.starts, drawn.ends);
    Some(dragged(
        drag,
        was,
        &view.plan_grid,
        (Span::Plan, view.window().0),
        1.,
    ))
}

fn listed(view: &Calendar, plan: &Plan, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let steps = plan.steps.iter().filter_map(|at| {
        let (_, drawn) = week::of_item(view, *at)?;
        let title = div()
            .min_w_0()
            .whitespace_normal()
            .text_type(ladder.body)
            .text_color(name(&drawn, theme))
            .child(drawn.title.clone());
        let when = div()
            .flex_none()
            .text_type(ladder.secondary)
            .text_color(date_colour(&drawn, theme))
            .child(when(&drawn));
        let id = format!("{}-step", drawn.of.id());
        let row = div()
            .w_full()
            .min_h(ladder.row)
            .flex()
            .items_center()
            .gap(space::SM)
            .px(space::MD)
            .child(leads(view, &drawn, look))
            .py(space::SM)
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(title)
                    .child(when),
            );
        let of = (&drawn, drawn.starts.day);
        Some(block::opens_row(id, row, view, of, look, cx))
    });
    let steps: Vec<_> = steps.collect();
    div()
        .id(plan_id(view, plan))
        .role(Role::ListItem)
        .flex_none()
        .border_b_1()
        .border_color(look.theme.border)
        .flex()
        .flex_col()
        .children(head(view, plan, look))
        .children(steps)
        .into_any_element()
}
