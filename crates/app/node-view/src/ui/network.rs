//! The network's pane: its height, block time, throughput and validators, the newest blocks'
//! intervals (`pulse`), the History of the window shown (each block's interval and transactions, the
//! slow blocks' processing), and the vote.
use view::design::{Ladder, Series, Span};
use view::prelude::*;
use view::{Div, Stateful};

use super::{processing, pulse};
use crate::health::{Range, Sample, Series as Window};
use crate::row::Status;
use crate::words::{self, EpochPlace};
use crate::{Nodes, motions};

const SECOND: f64 = 1_000.;

type History = (&'static str, &'static str);

const INTERVAL: History = ("interval", "Block interval");
const COUNT: History = ("count", "Transactions per block");
const THROUGHPUT: History = ("throughput", "Transactions per second");

pub(super) fn render(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Div {
    let pane = div().id("nodes-network-pane").flex().flex_col();
    let pane = match view.status.ready().cloned() {
        Some(status) => pane
            .child(summary(view, &status, ladder, theme))
            .children(pulse::strip(view, ladder, theme, cx))
            .child(history(view, &status, ladder, theme, cx)),
        None => pane.child(design::section(theme).child(design::waiting(
            "nodes-network-loading",
            words::READING_STATUS,
            theme,
        ))),
    };
    div().child(pane.children(motions::sections(view, cx, theme, ladder)))
}

pub(super) fn block_time(view: &Nodes, status: &NodeStatus) -> (String, String) {
    let window = view.health.data.ready();
    let intervals: Vec<u64> = window
        .map(|window| {
            window
                .points
                .iter()
                .filter_map(|point| point.interval_ms)
                .collect()
        })
        .unwrap_or_default();
    match window {
        Some(window) if !intervals.is_empty() => {
            let mean = intervals.iter().sum::<u64>() as f64 / intervals.len() as f64;
            (
                seconds(mean),
                format!(
                    "mean of blocks {}–{}",
                    design::grouped(window.range.first),
                    design::grouped(window.range.last)
                ),
            )
        }
        _ => (
            seconds(status.block_time_ms as f64),
            words::CADENCE.to_owned(),
        ),
    }
}

fn seconds(ms: f64) -> String {
    format!("{:.1} s", ms / SECOND)
}

pub(super) fn synced(view: &Nodes) -> Option<(u64, u64)> {
    view.heard()?;
    let nodes = view.nodes.ready()?;
    let validators: Vec<_> = nodes.iter().filter(|node| node.validator).collect();
    let synced = validators
        .iter()
        .filter(|node| view.cells(node).status == Status::InSync)
        .count();
    Some((synced as u64, validators.len() as u64))
}

fn summary(view: &Nodes, status: &NodeStatus, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let epoch = EpochPlace::of(status);
    let motions = view
        .voting
        .motions
        .ready()
        .map(|motions| design::plural(motions.waiting.len() as u64, "motion", "motions"));
    let place = epoch
        .as_ref()
        .map(|epoch| format!("epoch {}", design::grouped(epoch.epoch)));
    let after = place.into_iter().chain(motions);
    let block = div()
        .flex()
        .flex_wrap()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child("block ")
        .child(design::rolling(
            "nodes-pane-block",
            design::grouped(status.height),
            ladder.caption,
        ))
        .children(after.map(|fact| format!(" · {fact}")));
    let answering = view.answering();
    let tone = match answering {
        true => design::Tone::Good,
        false => design::Tone::Danger,
    };
    let named = div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .min_w_0()
        .child(pulse::heart(status.height, theme))
        .child(
            design::row_words(design::row_title(status.chain_id.clone(), ladder, theme))
                .child(block),
        );
    let head = design::section_bar(
        named,
        design::status("nodes-pane-pulse", words::pulse(answering), tone, theme),
    );
    let height = design::figure(
        "nodes-status-height",
        words::HEIGHT,
        design::grouped(status.height),
        ladder,
        theme,
    )
    .rolls();
    let height = match &epoch {
        Some(epoch) => height.note(format!(
            "Epoch {} · {}",
            design::grouped(epoch.epoch),
            epoch.next()
        )),
        None => height,
    };
    let (time, time_note) = block_time(view, status);
    let (rate, count) = throughput(view);
    let validators = match synced(view) {
        Some((synced, of)) => {
            let nodes = view.nodes.ready().map_or(&[][..], |nodes| nodes.as_slice());
            let quiet = nodes
                .iter()
                .filter(|node| matches!(view.cells(node).status, Status::Quiet { .. }))
                .count() as u64;
            let residents = nodes.iter().filter(|node| !node.validator).count() as u64;
            design::figure(
                "nodes-status-validators",
                words::VALIDATORS,
                format!(
                    "{} of {} in sync",
                    design::grouped(synced),
                    design::grouped(of)
                ),
                ladder,
                theme,
            )
            .note(format!(
                "{} quiet · {}",
                design::grouped(quiet),
                design::plural(residents, "resident", "residents")
            ))
        }
        None => design::figure(
            "nodes-status-validators",
            words::VALIDATORS,
            words::NO_VALUE,
            ladder,
            theme,
        )
        .note(
            view.unheard()
                .map_or(words::READING_MEMBERS, words::unheard),
        ),
    };
    let cells = vec![
        height.into_any_element(),
        design::figure(
            "nodes-status-block-time",
            words::BLOCK_TIME,
            time,
            ladder,
            theme,
        )
        .note(time_note)
        .into_any_element(),
        design::figure(
            "nodes-status-transactions",
            words::TRANSACTIONS,
            rate,
            ladder,
            theme,
        )
        .note(count)
        .into_any_element(),
        validators.into_any_element(),
    ];
    design::section(theme)
        .id("nodes-status")
        .child(head)
        .child(design::figures(cells, ladder))
}

fn throughput(view: &Nodes) -> (String, String) {
    let Some(window) = view.health.data.ready() else {
        return (
            words::NO_VALUE.to_owned(),
            words::READING_HISTORY.to_owned(),
        );
    };
    let measured: Vec<&Sample> = window
        .points
        .iter()
        .filter(|point| point.interval_ms.is_some())
        .collect();
    let elapsed: u64 = measured.iter().filter_map(|point| point.interval_ms).sum();
    let counted: u64 = measured
        .iter()
        .map(|point| u64::from(point.transactions))
        .sum();
    let total: u64 = window
        .points
        .iter()
        .map(|point| u64::from(point.transactions))
        .sum();
    let rate = match elapsed {
        0 => words::NO_VALUE.to_owned(),
        elapsed => format!("{:.1} / s", counted as f64 * SECOND / elapsed as f64),
    };
    (rate, format!("{} in this window", design::grouped(total)))
}

fn history(
    view: &Nodes,
    status: &NodeStatus,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let range = view.health.data.ready().map_or_else(
        || Range::for_status(status, view.health.end),
        |window| window.range,
    );
    let older = range.first.checked_sub(1);
    let next = range
        .last
        .saturating_add(u64::from(range.limit - 1))
        .min(status.height);
    let newer = (next < status.height).then_some(next);
    let has_newer = range.last < status.height;
    let choices = [
        ("nodes-history-older", "Older"),
        ("nodes-history-newer", "Newer"),
        ("nodes-history-live", "Latest"),
    ]
    .map(|(id, label)| (ElementId::from(id), SharedString::from(label)));
    let pick = cx.processor(
        move |view: &mut Nodes, index: usize, _window, cx| match index {
            0 if older.is_some() => view.health_range(older, cx),
            1 if has_newer => view.health_range(newer, cx),
            2 => view.health_range(None, cx),
            _ => {}
        },
    );
    let live = view.health.end.is_none().then_some(2);
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::MD)
        .child(design::quiet(
            format!(
                "Blocks {}–{}",
                design::grouped(range.first),
                design::grouped(range.last)
            ),
            theme,
        ))
        .child(design::segmented(
            "nodes-history",
            "History window",
            ladder,
            theme,
            live,
            choices,
            pick,
        ))
        .child(
            design::button(
                "nodes-health-refresh",
                "Refresh",
                ladder,
                theme,
                cx.listener(|view: &mut Nodes, _, _, cx| view.retry_status(cx)),
            )
            .kind(design::Kind::Quiet)
            .small(),
        );
    let block = design::section(theme)
        .id("nodes-health")
        .child(design::section_bar(
            design::row_title(words::HISTORY, ladder, theme),
            controls,
        ));
    match &view.health.data {
        Loadable::Ready(window) | Loadable::Reloading(window, _) => {
            charts(view, window, status, block, ladder, theme, cx)
        }
        Loadable::Failed(refusal) => block.child(design::quiet(
            format!("History unavailable: {}", design::sentence(refusal)),
            theme,
        )),
        _ => {
            let coming = [INTERVAL, COUNT, THROUGHPUT].map(|(id, title)| {
                let id = format!("history-{id}");
                design::chart_to_come(id, title, words::READING_HISTORY, ladder, theme)
                    .into_any_element()
            });
            placed(block, coming.into(), ladder)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn charts(
    view: &Nodes,
    window: &Window,
    status: &NodeStatus,
    block: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let points = &window.points;
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return block.child(design::quiet(words::NOTHING_RETAINED, theme));
    };
    let span = Span {
        from: first.height.min(window.range.first),
        to: last.height.max(window.range.last) + 1,
        picked: view.health.pointed,
    };
    let missing: Vec<(u64, u64)> = absent(points, window.range.first, window.range.last);
    let unknown: Vec<(u64, u64)> = points
        .iter()
        .filter(|point| point.interval_ms.is_none())
        .map(|point| (point.height, point.height + 1))
        .chain(missing.iter().copied())
        .collect();
    let cadence = status.block_time_ms as f64;
    let interval = Series {
        points: measured(points, |point| point.interval_ms.map(|ms| ms as f64)),
        top: ceiling(peak(points, |point| point.interval_ms.map(|ms| ms as f64)).max(2. * cadence)),
        step: false,
    };
    let interval_top = interval.top;
    let interval = drawn(view, INTERVAL, interval, span, millis, ladder, theme, cx)
        .grid(grid(interval_top, scale))
        .limit(cadence, format!("Cadence {}", millis(cadence)))
        .gaps(unknown.clone());
    let count = Series {
        points: measured(points, |point| Some(f64::from(point.transactions))),
        top: ceiling(peak(points, |point| Some(f64::from(point.transactions))).max(2.)),
        step: true,
    };
    let count_top = count.top;
    let count = drawn(view, COUNT, count, span, whole, ladder, theme, cx)
        .grid(grid(count_top, whole))
        .gaps(missing);
    let rate = Series {
        points: measured(points, Sample::transactions_per_second),
        top: ceiling(peak(points, Sample::transactions_per_second).max(1.)),
        step: false,
    };
    let rate_top = rate.top;
    let rate = drawn(view, THROUGHPUT, rate, span, tenths, ladder, theme, cx)
        .grid(grid(rate_top, tenths))
        .gaps(unknown);
    let mut shown = vec![
        interval.into_any_element(),
        count.into_any_element(),
        rate.into_any_element(),
    ];
    if let Some(processing) = processing::chart(view, window, span, cadence, ladder, theme, cx) {
        shown.push(processing.into_any_element());
    }
    placed(block, shown, ladder)
        .child(design::quiet(words::CHART_NOTE, theme))
        .child(selected(view, points, ladder, theme, cx))
        .child(processing::details(view, window, theme))
}

fn placed(block: Stateful<Div>, shown: Vec<AnyElement>, ladder: &Ladder) -> Stateful<Div> {
    match ladder.touch {
        true => block.children(shown),
        false => {
            let mut rows = div().flex().flex_col().gap(design::space::LG);
            let mut shown = shown.into_iter();
            while let Some(left) = shown.next() {
                let right = shown.next();
                rows = rows.child(
                    div()
                        .flex()
                        .gap(design::space::XL)
                        .child(div().flex_1().min_w_0().child(left))
                        .child(div().flex_1().min_w_0().children(right)),
                );
            }
            block.child(rows)
        }
    }
}

fn absent(points: &[Sample], first: u64, last: u64) -> Vec<(u64, u64)> {
    let mut gaps = Vec::new();
    let mut expected = first;
    for point in points {
        if point.height > expected {
            gaps.push((expected, point.height));
        }
        expected = point.height + 1;
    }
    if expected <= last {
        gaps.push((expected, last + 1));
    }
    gaps
}

fn measured(points: &[Sample], value: impl Fn(&Sample) -> Option<f64>) -> Vec<(u64, f64)> {
    points
        .iter()
        .filter_map(|point| value(point).map(|measured| (point.height, measured)))
        .collect()
}

fn peak(points: &[Sample], value: impl Fn(&Sample) -> Option<f64>) -> f64 {
    points.iter().filter_map(value).fold(0., f64::max)
}

pub(super) fn ceiling(value: f64) -> f64 {
    let value = value.max(f64::MIN_POSITIVE);
    let magnitude = 10f64.powf(value.log10().floor());
    [1., 2., 5., 10.]
        .into_iter()
        .map(|step| step * magnitude)
        .find(|top| *top >= value)
        .unwrap_or(10. * magnitude)
}

pub(super) fn grid(top: f64, words: fn(f64) -> String) -> [(f64, SharedString); 3] {
    [0., top / 2., top].map(|value| (value, SharedString::from(words(value))))
}

pub(super) fn millis(value: f64) -> String {
    format!("{} ms", design::grouped(value.round() as u64))
}

pub(super) fn scale(value: f64) -> String {
    format!("{}ms", design::grouped(value.round() as u64))
}

fn whole(value: f64) -> String {
    design::grouped(value.round() as u64)
}

fn tenths(value: f64) -> String {
    format!("{value:.1}")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn drawn(
    view: &Nodes,
    (id, title): History,
    series: Series,
    span: Span,
    words: fn(f64) -> String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> design::Chart {
    let live = view.health.end.is_none();
    let now = match (series.points.last(), live) {
        (Some((_, value)), true) => format!("{} now", words(*value)),
        (Some((height, value)), false) => {
            format!("{} at {}", words(*value), design::grouped(*height))
        }
        (None, _) => String::new(),
    };
    let aside = match span
        .picked
        .and_then(|height| design::nearest(&series, height))
    {
        Some((height, value)) => format!("{} at {}", words(value), design::grouped(height)),
        None => series
            .points
            .iter()
            .copied()
            .max_by(|one, other| one.1.total_cmp(&other.1))
            .map_or_else(String::new, |(height, value)| {
                format!("peak {} at {}", words(value), design::grouped(height))
            }),
    };
    let chart = design::chart(format!("history-{id}"), title, series, span, ladder, theme)
        .reading(now, aside)
        .ticks(design::grouped);
    picking(view, id, chart, cx)
}

pub(super) fn picking(
    view: &Nodes,
    id: &'static str,
    chart: design::Chart,
    cx: &mut Context<Nodes>,
) -> design::Chart {
    let plot = format!("history-{id}");
    let plotted = view.plots.get(&plot).copied();
    chart
        .plotted(plotted)
        .on_bounds(
            cx.listener(move |view: &mut Nodes, bounds: &Bounds<Pixels>, _, cx| {
                view.plotted(plot.clone(), *bounds, cx)
            }),
        )
        .on_pick(
            cx.listener(|view: &mut Nodes, picked: &Option<u64>, _, cx| {
                view.pick_moment(*picked, cx)
            }),
        )
}

fn selected(
    view: &Nodes,
    points: &[Sample],
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let index = points
        .iter()
        .position(|point| Some(point.height) == view.health.selected);
    let previous = index
        .and_then(|index| index.checked_sub(1))
        .map(|index| points[index].height);
    let next = index
        .and_then(|index| points.get(index + 1))
        .map(|point| point.height);
    let choose = |height: Option<u64>, cx: &mut Context<Nodes>| {
        cx.listener(move |view: &mut Nodes, _, _, cx| {
            view.health.selected = height;
            cx.notify();
        })
    };
    let detail = index.map_or_else(
        || words::NOTHING_RETAINED.to_owned(),
        |index| {
            let point = &points[index];
            let interval = point
                .interval_ms
                .map_or("unknown".into(), |ms| format!("{ms} ms"));
            let rate = point
                .transactions_per_second()
                .map_or("unknown".into(), |rate| format!("{rate:.2}/s"));
            format!(
                "Block {} at {} · interval {interval} · {} transactions · {rate}",
                design::grouped(point.height),
                design::date(point.time),
                point.transactions
            )
        },
    );
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(
            div()
                .id("nodes-health-detail")
                .flex_1()
                .min_w(design::rem(200.))
                .text_type(ladder.secondary)
                .child(detail),
        )
        .child(
            design::button(
                "nodes-point-previous",
                "Previous block",
                ladder,
                theme,
                choose(previous, cx),
            )
            .small()
            .enabled(previous.is_some()),
        )
        .child(
            design::button(
                "nodes-point-next",
                "Next block",
                ladder,
                theme,
                choose(next, cx),
            )
            .small()
            .enabled(next.is_some()),
        )
}
