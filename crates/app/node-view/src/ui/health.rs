//! The node sections, Health, Network and Storage, under one picker; Health holds block-indexed
//! charts and one shared, accessible historical selection.
use crate::health::{Range, Sample};
use crate::{Nodes, Section};
use view::Div;
use view::design::Ladder;
use view::prelude::*;

pub(super) fn render(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = match view.section {
        Section::Health => history(view, cx, theme, ladder),
        Section::Network => super::traffic::render(view, cx, theme, ladder),
        Section::Storage => super::storage::render(view, cx, theme, ladder),
    };
    div()
        .id("nodes-sections")
        .flex()
        .flex_col()
        .pt_3()
        .child(picker(view, cx, theme, ladder))
        .child(body)
        .into_any_element()
}

fn picker(view: &Nodes, cx: &mut Context<Nodes>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let choices = Section::ALL.iter().map(|section| {
        (
            ElementId::from(section.id()),
            SharedString::from(section.label()),
        )
    });
    let picked = Section::ALL
        .iter()
        .position(|section| *section == view.section);
    let pick = cx.processor(|view: &mut Nodes, index: usize, _window, cx| {
        if let Some(section) = Section::ALL.get(index) {
            view.pick_section(*section, cx);
        }
    });
    design::segmented(
        "nodes-section",
        "Node section",
        ladder,
        theme,
        picked,
        choices,
        pick,
    )
    .into_any_element()
}

fn history(view: &Nodes, cx: &mut Context<Nodes>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let Some(status) = view.status.ready() else {
        return design::quiet("Health history needs node status.", theme).into_any_element();
    };
    let range = view.health.data.ready().map_or_else(
        || Range::for_status(status, view.health.end),
        |series| series.range,
    );
    let older = range.first.checked_sub(1);
    let next = range
        .last
        .saturating_add(u64::from(range.limit - 1))
        .min(status.height);
    let newer = (next < status.height).then_some(next);
    let controls = div()
        .flex()
        .flex_wrap()
        .gap_2()
        .child(
            design::button(
                "nodes-history-older",
                "Older",
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| view.health_range(older, cx)),
            )
            .enabled(older.is_some()),
        )
        .child(
            design::button(
                "nodes-history-newer",
                "Newer",
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| view.health_range(newer, cx)),
            )
            .enabled(range.last < status.height),
        )
        .child(
            design::button(
                "nodes-history-live",
                "Latest",
                ladder,
                theme,
                cx.listener(|view: &mut Nodes, _, _, cx| view.health_range(None, cx)),
            )
            .enabled(view.health.end.is_some()),
        )
        .child(design::button(
            "nodes-health-refresh",
            "Refresh",
            ladder,
            theme,
            cx.listener(|view: &mut Nodes, _, _, cx| view.retry_status(cx)),
        ));
    let body = match &view.health.data {
        Loadable::Ready(series) | Loadable::Reloading(series, _) => {
            charts(view, &series.points, series.range, cx, theme, ladder)
        }
        Loadable::Failed(refusal) => design::quiet(
            format!("History unavailable: {}", design::sentence(refusal)),
            theme,
        )
        .into_any_element(),
        _ => design::quiet("Reading block history…", theme).into_any_element(),
    };
    div()
        .id("nodes-health")
        .flex()
        .flex_col()
        .gap_3()
        .py_3()
        .child(design::heading("nodes-health-title", "Health", 2, theme))
        .child(controls)
        .child(design::quiet(
            format!(
                "Blocks {}–{} · one epoch-sized window · gaps are unknown",
                range.first, range.last
            ),
            theme,
        ))
        .child(body)
        .children(
            view.health
                .data
                .ready()
                .map(|series| super::processing::render(view, series, cx, theme)),
        )
        .children(
            matches!(view.health.data, Loadable::Reloading(_, _))
                .then(|| design::quiet("Updating history…", theme)),
        )
        .child(design::quiet(
            "All-block processing history is not exposed by this node interface yet.",
            theme,
        ))
        .into_any_element()
}

fn charts(
    view: &Nodes,
    points: &[Sample],
    range: Range,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let selected = points
        .iter()
        .position(|point| Some(point.height) == view.health.selected);
    let previous = selected
        .and_then(|index| index.checked_sub(1))
        .map(|index| points[index].height);
    let next = selected
        .and_then(|index| points.get(index + 1))
        .map(|point| point.height);
    let choose = |height: Option<u64>, cx: &Context<Nodes>| {
        cx.listener(move |view: &mut Nodes, _, _, cx| {
            view.health.selected = height;
            cx.notify();
        })
    };
    let detail = selected.map_or_else(
        || "No retained facts in this range. Nothing is measured as zero.".into(),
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
                point.height,
                design::date(point.time),
                point.transactions
            )
        },
    );
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(plot(
            "interval",
            "Block interval (ms)",
            points,
            range,
            view.health.selected,
            |point| point.interval_ms.map(|ms| ms as f64),
            theme,
        ))
        .child(plot(
            "count",
            "Transactions per block",
            points,
            range,
            view.health.selected,
            |point| Some(f64::from(point.transactions)),
            theme,
        ))
        .child(plot(
            "throughput",
            "Transactions per second",
            points,
            range,
            view.health.selected,
            Sample::transactions_per_second,
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(
                    design::button(
                        "nodes-point-previous",
                        "Previous block",
                        ladder,
                        theme,
                        choose(previous, cx),
                    )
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
                    .enabled(next.is_some()),
                ),
        )
        .child(div().id("nodes-health-detail").child(detail))
        .into_any_element()
}

fn plot(
    id: &'static str,
    label: &'static str,
    points: &[Sample],
    range: Range,
    selected: Option<u64>,
    value: fn(&Sample) -> Option<f64>,
    theme: &Theme,
) -> Div {
    let maximum = points.iter().filter_map(value).fold(0., f64::max);
    let mut points = points.iter().peekable();
    let columns = (range.first..=range.last).map(|height| {
        let point = points.next_if(|point| point.height == height);
        let measured = point.and_then(value);
        let bar = measured.map(|value| {
            div()
                .w_full()
                .h(rems(if maximum > 0. {
                    (6. * value / maximum) as f32
                } else {
                    0.
                }))
                .bg(if Some(height) == selected {
                    theme.foreground
                } else {
                    theme.muted
                })
        });
        let active = Some(height) == selected;
        div()
            .id(ElementId::Name(format!("nodes-{id}-{height}").into()))
            .flex()
            .flex_col()
            .justify_end()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .bg(if measured.is_none() {
                theme.border
            } else {
                theme.background
            })
            .when(active, |column| {
                column.border_b_2().border_color(theme.foreground)
            })
            .children(bar)
    });
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(format!("{label} · 0–{maximum:.2}"))
        .child(div().flex().h(rems(6.)).children(columns))
        .child(design::quiet(
            "Left to right by block height · shaded columns have no measurement; underline marks the selected block",
            theme,
        ))
}
