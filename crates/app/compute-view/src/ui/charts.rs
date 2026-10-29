//! A provider's History block: CPU, Memory, Storage and Runs running over the chosen range, for
//! all its nodes or one, every chart reading the moment picked on any of them.
use view::design::{Ladder, Series, Span};
use view::prelude::*;
use view::{Div, Stateful};

use crate::history::{Load, Range, load};
use crate::{Compute, Offer};

const HIGH: f64 = 85.;

type Measure = (&'static str, &'static str, fn(&Load) -> Option<f64>);
const SECOND: u64 = 1_000;

pub(super) fn section(
    view: &Compute,
    offer: &Offer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let key = (offer.provider, offer.name.clone());
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .children(nodes(view, offer, ladder, theme, cx))
        .child(ranges(view, ladder, theme, cx));
    let block = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(design::space::MD)
                .child(design::row_title("History", ladder, theme).flex_none())
                .child(controls),
        );
    let board = view.board.ready();
    let unread = board.and_then(|board| board.unread.clone());
    let current = board
        .and_then(|board| board.history.as_ref())
        .filter(|series| series.offer == key && series.range == view.range);
    let shown = current.filter(|series| !series.samples.is_empty());
    let Some(series) = shown else {
        let words = match (unread, current) {
            (Some(unread), _) => format!("History not read: {unread}"),
            (None, Some(_)) => "No beats kept in this range yet.".to_owned(),
            (None, None) => "Reading the kept beats…".to_owned(),
        };
        return block.child(design::quiet(words, theme));
    };
    let node = view.node.as_deref();
    let loads: Vec<(u64, Load)> = series
        .samples
        .iter()
        .map(|sample| (sample.time, load(sample, node)))
        .collect();
    let to = loads.last().map_or(0, |(time, _)| *time);
    let span = Span {
        from: to.saturating_sub(view.range.blocks() * SECOND),
        to,
        picked: view.picked,
    };
    let measured = loads.iter().any(|(_, load)| load.cpu.is_some());
    let mut charts: Vec<AnyElement> = Vec::new();
    if measured {
        let measures: [Measure; 3] = [
            ("cpu", "CPU", |load| load.cpu),
            ("memory", "Memory", |load| load.memory),
            ("storage", "Storage", |load| load.storage),
        ];
        for (id, title, measure) in measures {
            let points = loads
                .iter()
                .filter_map(|(time, load)| measure(load).map(|value| (*time, value)))
                .collect();
            let series = Series {
                points,
                top: 100.,
                step: false,
            };
            let grid =
                [0., 50., 100.].map(|value| (value, SharedString::from(format!("{value:.0}%"))));
            let shown = drawn(view, id, title, series, span, true, ladder, theme, cx)
                .grid(grid)
                .limit(HIGH, "High 85%");
            charts.push(shown.into_any_element());
        }
    }
    let most = loads.iter().map(|(_, load)| load.runs).max().unwrap_or(0);
    let top = most.max(2).next_multiple_of(2);
    let series = Series {
        points: loads
            .iter()
            .map(|(time, load)| (*time, load.runs as f64))
            .collect(),
        top: top as f64,
        step: true,
    };
    let grid =
        [0, top / 2, top].map(|value| (value as f64, SharedString::from(design::grouped(value))));
    let runs = drawn(
        view,
        "runs",
        "Runs running",
        series,
        span,
        false,
        ladder,
        theme,
        cx,
    )
    .grid(grid);
    charts.push(runs.into_any_element());
    let block = match measured {
        true => block,
        false => block.child(design::quiet(
            format!("No load history: {}'s beat sends no readings.", offer.name),
            theme,
        )),
    };
    match ladder.touch {
        true => block.children(charts),
        false => {
            let mut rows = div().flex().flex_col().gap(design::space::MD);
            let mut charts = charts.into_iter();
            while let Some(first) = charts.next() {
                let second = charts.next();
                rows = rows.child(
                    div()
                        .flex()
                        .gap(design::space::XL)
                        .child(div().flex_1().min_w_0().child(first))
                        .child(div().flex_1().min_w_0().children(second)),
                );
            }
            block.child(rows)
        }
    }
}

fn when(range: Range, time: u64) -> String {
    match range {
        Range::Week => format!("{} {}", design::day(time), design::clock(time)),
        _ => design::clock(time),
    }
}

#[allow(clippy::too_many_arguments)]
fn drawn(
    view: &Compute,
    id: &'static str,
    title: &'static str,
    series: Series,
    span: Span,
    percent: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> design::Chart {
    let words = move |value: f64| match percent {
        true => format!("{value:.0}%"),
        false => format!("{value:.0}"),
    };
    let now = series
        .points
        .last()
        .map_or_else(String::new, |(_, value)| format!("{} now", words(*value)));
    let peak = series
        .points
        .iter()
        .copied()
        .max_by(|one, other| one.1.total_cmp(&other.1));
    let aside = match span.picked.and_then(|time| design::nearest(&series, time)) {
        Some((time, value)) => format!("{} at {}", words(value), when(view.range, time)),
        None => peak.map_or_else(String::new, |(time, value)| {
            format!("peak {} at {}", words(value), when(view.range, time))
        }),
    };
    let plot = format!("history-{id}");
    let plotted = view.plots.get(&plot).copied();
    design::chart(plot.clone(), title, series, span, ladder, theme)
        .reading(now, aside)
        .plotted(plotted)
        .on_bounds(
            cx.listener(move |view: &mut Compute, bounds: &Bounds<Pixels>, _, cx| {
                view.plotted(plot.clone(), *bounds, cx)
            }),
        )
        .on_pick(
            cx.listener(|view: &mut Compute, picked: &Option<u64>, _, cx| view.pick(*picked, cx)),
        )
}

fn ranges(
    view: &Compute,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let choices = Range::ALL.map(|range| {
        (
            ElementId::from(SharedString::from(format!("history-{}", range.key()))),
            SharedString::from(range.label()),
        )
    });
    let picked = Range::ALL.iter().position(|range| *range == view.range);
    let entity = cx.entity().downgrade();
    design::segmented(
        "history-range",
        "History shown",
        ladder,
        theme,
        picked,
        choices,
        move |index, _, cx| {
            let range = Range::ALL[index.min(Range::ALL.len() - 1)];
            let _ = entity.update(cx, |view, cx| view.set_range(range, cx));
        },
    )
}

fn nodes(
    view: &Compute,
    offer: &Offer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Option<Stateful<Div>> {
    if offer.nodes.len() < 2 {
        return None;
    }
    let names: Vec<String> = offer.nodes.iter().map(|node| node.name.clone()).collect();
    let choices: Vec<(ElementId, SharedString)> = std::iter::once((
        ElementId::from("history-all-nodes"),
        SharedString::from("All nodes"),
    ))
    .chain(names.iter().map(|name| {
        (
            ElementId::from(SharedString::from(format!("history-node-{name}"))),
            SharedString::from(name.clone()),
        )
    }))
    .collect();
    let picked = match &view.node {
        None => Some(0),
        Some(node) => names.iter().position(|name| name == node).map(|at| at + 1),
    };
    let entity = cx.entity().downgrade();
    Some(design::segmented(
        "history-node",
        "Nodes shown",
        ladder,
        theme,
        picked,
        choices,
        move |index, _, cx| {
            let node = index.checked_sub(1).and_then(|at| names.get(at).cloned());
            let _ = entity.update(cx, |view, cx| view.set_node(node, cx));
        },
    ))
}
