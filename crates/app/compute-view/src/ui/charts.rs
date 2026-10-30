//! A provider's History block: CPU, Memory, Storage, Runs running and Network over the chosen range, for
//! all its nodes or one, every chart reading the moment picked on any of them.
use view::design::{Ladder, Series, Span};
use view::prelude::*;
use view::{Div, Stateful};

use crate::history::{Load, Range, Sample, Traffic, load, traffic};
use crate::{Compute, Offer};

const HIGH: f64 = 85.;

type Measure = (&'static str, &'static str, fn(&Load) -> Option<f64>);
const SECOND: u64 = 1_000;
const BITS_PER_BYTE: f64 = 8.;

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
    let samples = &series.samples;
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
            let shown = drawn(view, id, title, series, span, percent, ladder, theme, cx)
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
        count,
        ladder,
        theme,
        cx,
    )
    .grid(grid);
    charts.push(runs.into_any_element());
    let networked = match network(view, samples, span, ladder, theme, cx) {
        Some(network) => {
            charts.push(network.into_any_element());
            true
        }
        None => false,
    };
    let network_unread = measured && !networked;
    let sends_network = samples.last().is_some_and(|sample| {
        sample
            .nodes
            .iter()
            .filter(|seen| node.is_none_or(|node| seen.name == node))
            .any(|seen| seen.network_received.is_some())
    });
    let network_words = match sends_network {
        true => "No network history in this range yet.".to_owned(),
        false => format!(
            "No network history: {}'s beat sends no network readings.",
            offer.name
        ),
    };
    let block = match network_unread {
        true => block.child(design::quiet(network_words, theme)),
        false => block,
    };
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
    words: fn(f64) -> String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> design::Chart {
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
    let chart = design::chart(format!("history-{id}"), title, series, span, ladder, theme)
        .reading(now, aside);
    picking(view, id, chart, cx)
}

fn picking(
    view: &Compute,
    id: &'static str,
    chart: design::Chart,
    cx: &mut Context<Compute>,
) -> design::Chart {
    let plot = format!("history-{id}");
    let plotted = view.plots.get(&plot).copied();
    chart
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

fn percent(value: f64) -> String {
    format!("{value:.0}%")
}

fn count(value: f64) -> String {
    format!("{value:.0}")
}

fn bits(bits_per_second: f64) -> String {
    let scales = [(1e9, "Gb/s"), (1e6, "Mb/s"), (1e3, "kb/s")];
    match scales
        .into_iter()
        .find(|(scale, _)| bits_per_second >= *scale)
    {
        Some((scale, unit)) => format!("{:.1} {unit}", bits_per_second / scale),
        None => format!("{bits_per_second:.0} b/s"),
    }
}

fn ceiling(most: f64) -> f64 {
    let magnitude = 10f64.powf(most.max(1.).log10().floor());
    [1., 2., 5., 10.]
        .into_iter()
        .map(|step| step * magnitude)
        .find(|top| *top >= most)
        .unwrap_or(10. * magnitude)
}

fn network(
    view: &Compute,
    samples: &[Sample],
    span: Span,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Option<design::Chart> {
    let rates = traffic(samples, view.node.as_deref());
    let (_, latest) = rates.last()?;
    let louder = |rate: &Traffic| rate.received.max(rate.sent);
    let most = rates
        .iter()
        .map(|(_, rate)| louder(rate))
        .fold(0., f64::max);
    let top = ceiling(most * BITS_PER_BYTE);
    let line = |side: fn(&Traffic) -> f64| Series {
        points: rates
            .iter()
            .map(|(time, rate)| (*time, side(rate) * BITS_PER_BYTE))
            .collect(),
        top,
        step: false,
    };
    let both = |rate: &Traffic| {
        let received = bits(rate.received * BITS_PER_BYTE);
        let sent = bits(rate.sent * BITS_PER_BYTE);
        format!("{received} in · {sent} out")
    };
    let picked = span
        .picked
        .and_then(|time| rates.iter().min_by_key(|(at, _)| at.abs_diff(time)));
    let aside = match picked {
        Some((time, rate)) => format!("{} at {}", both(rate), when(view.range, *time)),
        None => {
            let (time, rate) = rates
                .iter()
                .max_by(|one, other| louder(&one.1).total_cmp(&louder(&other.1)))?;
            format!("peak {} at {}", both(rate), when(view.range, *time))
        }
    };
    let grid = [0., top / 2., top].map(|value| (value, SharedString::from(bits(value))));
    let received = line(|rate| rate.received);
    let chart = design::chart("history-network", "Network", received, span, ladder, theme)
        .beside(line(|rate| rate.sent))
        .reading(both(latest), aside)
        .grid(grid);
    Some(picking(view, "network", chart, cx))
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
