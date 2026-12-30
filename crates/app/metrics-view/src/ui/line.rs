//! How one thing of a figure went: what it is now beside a week before, and its line over the time
//! chosen, with the times nothing was read left out of it.
use metrics_contract::{Figure, Of, Series, Standing, Takes, program_in};
use view::design::{self, Span};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use super::Look;
use super::parts::{self, pressed, worded};
use crate::read::{Drawn, Went};
use crate::words::{self, Reach};
use crate::{Metrics, Route};

pub(super) fn of(
    view: &Metrics,
    figure: &Figure,
    series: &Series,
    look: Look,
    cx: &mut Context<Metrics>,
) -> Div {
    let things = view.open.things.as_ref().map(Paged::rows);
    let standing = things.unwrap_or_default().first();
    let program = matches!(figure.of, Of::Programs | Of::Parts(_));
    let program = program.then(|| program_in(&series.thing).to_owned());
    let program = program.map(|program| {
        let said = say!(all_of_program, program = design::program_called(&program));
        let route = Route::Program(program);
        let opens = pressed(cx, move |view, cx| view.go(route.clone(), cx));
        let opens = design::button("metrics-its-program", said, look.ladder, look.theme, opens);
        div().flex().child(opens.small())
    });
    worded()
        .gap(design::space::LG)
        .children(standing.map(|standing| stands(figure, standing, look)))
        .child(reaches(view, look, cx))
        .child(drawn(view, figure, look, cx))
        .child(design::quiet(view.reach.each_point(), look.theme))
        .children(program)
}

fn stands(figure: &Figure, standing: &Standing, look: Look) -> Div {
    let newest = match figure.takes {
        Takes::Growing => say!(last_five_minutes),
        Takes::Standing | Takes::Mean | Takes::Spread | Takes::Since => say!(now),
    };
    let stood = [
        ("metrics-now", newest, standing.newest),
        ("metrics-hour", say!(last_hour), standing.hour),
        ("metrics-day", say!(last_day), standing.day),
        (
            "metrics-week-before",
            say!(same_day_a_week_before),
            standing.day_a_week_before,
        ),
    ];
    let stood = stood.map(|(id, label, value)| {
        let value = words::amount(figure.unit, value);
        design::figure(id, label, value, look.ladder, look.theme).into_any_element()
    });
    design::figures(stood.into(), look.ladder)
}

fn reaches(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> Div {
    let choices = Reach::ALL.iter().enumerate();
    let choices = choices.map(|(at, reach)| {
        let id = ElementId::from(format!("metrics-reach-{at}"));
        (id, SharedString::from(reach.said()))
    });
    let pick = cx.processor(|view: &mut Metrics, picked: usize, _, cx| {
        let reach = Reach::ALL.get(picked).copied();
        view.reaches(reach.unwrap_or_default(), cx);
    });
    let picked = Reach::ALL.iter().position(|reach| *reach == view.reach);
    let reaches = design::segmented(
        "metrics-reaches",
        say!(how_far_back),
        look.ladder,
        look.theme,
        picked,
        choices,
        pick,
    );
    div().flex().child(reaches)
}

fn gaps(drawn: &Drawn, values: &[Option<u64>]) -> Vec<(u64, u64)> {
    let mut gaps: Vec<(u64, u64)> = Vec::new();
    let unread = values
        .iter()
        .enumerate()
        .filter(|(_, value)| value.is_none());
    for (at, _) in unread {
        let from = drawn.from + at as u64 * drawn.step;
        let to = from + drawn.step;
        match gaps.last_mut().filter(|(_, end)| *end == from) {
            Some((_, end)) => *end = to,
            None => gaps.push((from, to)),
        }
    }
    gaps
}

fn drawn(view: &Metrics, figure: &Figure, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let (id, title) = ("metrics-line", words::title(figure).to_owned());
    let line = &view.open.line;
    if let Some(refusal) = line.failed() {
        let again = |view: &mut Metrics, cx: &mut Context<Metrics>| {
            view.open.line = Reread::default();
            view.read_line(cx);
        };
        return parts::refused("metrics-line-unread", refusal, look, cx, again);
    }
    let Some(went) = line.ready() else {
        return design::chart_to_come(id, title, say!(reading), look.ladder, look.theme)
            .into_any_element();
    };
    let is_read = went.values.iter().any(Option::is_some);
    if !is_read {
        return design::quiet(say!(nothing_was_read_in_that_time), look.theme).into_any_element();
    }
    chart(view, figure, went, look, cx).into_any_element()
}

fn chart(
    view: &Metrics,
    figure: &Figure,
    Went { of, values }: &Went,
    look: Look,
    cx: &mut Context<Metrics>,
) -> Stateful<Div> {
    let says = words::scale(figure.unit);
    let points = values.iter().enumerate().filter_map(|(at, value)| {
        let time = of.from + at as u64 * of.step;
        value.map(|value| (time, value as f64))
    });
    let points: Vec<(u64, f64)> = points.collect();
    let most = points.iter().copied();
    let most = most.max_by(|one, other| one.1.total_cmp(&other.1));
    let top = words::top(figure.unit, most.map_or(0., |(_, value)| value));
    let line = design::Series {
        points,
        top,
        step: figure.takes == Takes::Growing,
    };
    let at = |time: u64| design::moment(time, view.now);
    let picked = view.open.picked;
    let picked = picked.and_then(|time| design::nearest(&line, time));
    let aside = match (picked, most) {
        (Some((time, value)), _) => say!(amount_at_when, amount = says(value), when = at(time)),
        (None, Some((time, value))) => say!(most_at_when, amount = says(value), when = at(time)),
        (None, None) => String::new(),
    };
    let span = Span {
        from: of.from,
        to: of.to,
        picked: view.open.picked,
    };
    let title = words::title(figure).to_owned();
    let bounds = cx.listener(|view: &mut Metrics, bounds: &Bounds<Pixels>, _, cx| {
        view.open.plotted = Some(*bounds);
        cx.notify();
    });
    let pick = cx.listener(|view: &mut Metrics, pointed: &Option<u64>, _, cx| {
        view.open.picked = *pointed;
        cx.notify();
    });
    let grid = [0., top / 2., top].map(|value| (value, SharedString::from(says(value))));
    design::chart("metrics-line", title, line, span, look.ladder, look.theme)
        .reading(String::new(), aside)
        .grid(grid)
        .gaps(gaps(of, values))
        .plotted(view.open.plotted, cx.rem_size())
        .on_bounds(bounds)
        .on_pick(pick)
        .into_element()
}
