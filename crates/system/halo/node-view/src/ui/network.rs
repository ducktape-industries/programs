//! The network's pane: its height, block time, throughput and validators, whether more should validate
//! (`together`), the newest blocks' intervals (`pulse`), the History of the window shown, and the ways to where a
//! device meets it from elsewhere and to what else the whole network agrees on.
use view::design::{Ladder, Series, Span};
use view::prelude::*;
use view::{Div, Stateful};

use super::parts::Elsewhere;
use super::{computers, meet, parts, processing, pulse, together};
use crate::health::{Blocks, History, Range, Sample, Series as Window};
use crate::row::Status;
use crate::words::{self, EpochPlace};
use crate::{Nodes, Pick, is_answered, tell};

const SECOND: f64 = 1_000.;
const HOUR: f64 = 3_600. * SECOND;
const MILLIS_ROOM: f64 = 10_000.;
const SECONDS_ROOM: f64 = 5_000.;

type Titled = (&'static str, Words);

const INTERVAL: Titled = ("interval", crate::sentences::block_interval);
const COUNT: Titled = ("count", crate::sentences::transactions_per_block);
const THROUGHPUT: Titled = ("throughput", crate::sentences::transactions_per_second);

pub(super) fn render(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Div {
    let pane = div().id("nodes-network-pane").flex().flex_col();
    if !is_answered(&view.tip().status) {
        let id = "nodes-network-loading";
        let network = design::coming(id, say!(reading_node_status), ladder, theme);
        let network = network.head(design::Lead::Icon).facts(4);
        return div().child(pane.child(network.build()));
    }
    let elsewhere = elsewhere(view, ladder, theme);
    let meets = meets(ladder, theme, cx);
    if view.tip().status.failed().is_some() {
        return div().child(pane.child(meets).child(elsewhere));
    }
    let above = pane
        .child(summary(ladder, theme, cx))
        .children(together::block(view, ladder, theme))
        .child(pulse::strip(ladder, theme, cx))
        .child(history(ladder, theme, cx));
    let stands = view.history().is_answered();
    let below = stands.then_some([meets, elsewhere]);
    div().child(above.children(below.into_iter().flatten()))
}

fn meets(ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Div {
    let opens = computers::moves(Some("nodes-picked-back"), cx, |view, cx| {
        view.choose(Pick::Meet, cx)
    });
    let row = computers::goes_on(
        "nodes-network-meet",
        meet::title().to_owned(),
        say!(servers_and_network_link).to_owned(),
        opens,
        ladder,
        theme,
    );
    design::section(theme).child(row)
}

/// Where the rest of what holds for the whole network is set.
fn elsewhere(view: &Nodes, ladder: &Ladder, theme: &Theme) -> Div {
    let opens = |place: Elsewhere| {
        let open = parts::opens(view, place, ladder, theme);
        open.map(|open| div().flex().child(open.small()))
    };
    let agreed = design::quiet(say!(what_whole_network_agrees_on), theme);
    let files = design::quiet(say!(where_files_are_kept), theme);
    design::section(theme)
        .child(agreed.id("nodes-whole-network"))
        .children(opens(Elsewhere::NetworkSettings))
        .child(files.id("nodes-files"))
        .children(opens(Elsewhere::Storage))
}

pub(super) fn block_time(newest: &Blocks, status: &NodeStatus) -> (String, String) {
    let window = newest.series();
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
                say!(mean_of_blocks_range, range = from_to(window.range)),
            )
        }
        _ => (
            seconds(status.block_time_ms as f64),
            say!(networks_cadence).to_owned(),
        ),
    }
}

fn from_to(range: Range) -> String {
    let [first, last] = [range.first, range.last].map(design::grouped);
    format!("{first}–{last}")
}

fn seconds(ms: f64) -> String {
    say!(ms_s, ms = format_args!("{:.1}", ms / SECOND))
}

pub(super) fn synced(view: &Nodes) -> Option<(u64, u64)> {
    let tip = view.tip();
    tip.heard()?;
    let nodes = view.nodes.ready()?;
    let validators: Vec<_> = nodes.iter().filter(|node| node.validator).collect();
    let synced = validators
        .iter()
        .filter(|node| tip.cells(node).status == Status::InSync)
        .count();
    Some((synced as u64, validators.len() as u64))
}

fn summary(ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Memo {
    let (ladder, theme) = (*ladder, *theme);
    cx.part("nodes-status", move |view, _, _| {
        let tip = view.tip();
        match tip.status.ready() {
            Some(status) => summed_up(view, status, &ladder, &theme),
            None => div().id("nodes-status"),
        }
    })
}

fn summed_up(view: &Nodes, status: &NodeStatus, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let (tip, newest) = (view.tip(), view.newest());
    let epoch = EpochPlace::of(status);
    let place = epoch
        .as_ref()
        .map(|epoch| say!(epoch_epoch_in_text, epoch = epoch.epoch));
    let block = div()
        .flex()
        .flex_wrap()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(format!("{} ", say!(block_in_text)))
        .child(design::rolling(
            "nodes-pane-block",
            design::grouped(status.height),
            ladder.secondary,
        ))
        .children(place.map(|fact| format!(" · {fact}")));
    let answering = tip.answering();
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
            design::row_words(parts::title(
                "nodes-network-title",
                design::row_title(status.chain_id.clone(), ladder, theme),
            ))
            .child(block),
        );
    let head = design::section_bar(
        named,
        design::status("nodes-pane-pulse", words::pulse(answering), tone, theme),
    );
    let height = design::figure(
        "nodes-status-height",
        say!(height),
        design::grouped(status.height),
        ladder,
        theme,
    )
    .rolls();
    let height = match &epoch {
        Some(epoch) => height.note(say!(
            epoch_epoch_next,
            epoch = epoch.epoch,
            next = epoch.next()
        )),
        None => height,
    };
    let (time, time_note) = block_time(&newest, status);
    let validators = match synced(view) {
        Some((synced, of)) => {
            let nodes = view.nodes.ready().map_or(&[][..], |nodes| nodes.as_slice());
            let quiet = nodes
                .iter()
                .filter(|node| matches!(tip.cells(node).status, Status::Quiet { .. }))
                .count() as u64;
            let residents = nodes.iter().filter(|node| !node.validator).count() as u64;
            design::figure(
                "nodes-status-validators",
                say!(validators),
                say!(synced_of_of_in_sync, synced, of),
                ladder,
                theme,
            )
            .note(say!(quiet_quiet_residents, quiet, residents))
        }
        None => {
            let (id, none) = ("nodes-status-validators", words::NO_VALUE);
            let figure = design::figure(id, say!(validators), none, ladder, theme);
            match tip.unheard() {
                Some(why) => figure.note(words::unheard(why)),
                None => figure.note(say!(reading_members)).waiting(),
            }
        }
    };
    let cells = vec![
        height.into_any_element(),
        design::figure(
            "nodes-status-block-time",
            say!(block_time),
            time,
            ladder,
            theme,
        )
        .note(time_note)
        .into_any_element(),
        throughput(&newest, ladder, theme).into_any_element(),
        validators.into_any_element(),
    ];
    design::section(theme)
        .id("nodes-status")
        .child(head)
        .child(design::figures(cells, ladder))
}

fn throughput(newest: &Blocks, ladder: &Ladder, theme: &Theme) -> design::Figure {
    let figure = |rate: String| {
        let id = "nodes-status-transactions";
        design::figure(id, say!(transactions), rate, ladder, theme)
    };
    let Some(window) = newest.series() else {
        let unknown = figure(words::NO_VALUE.to_owned());
        return match newest.is_to_come() {
            true => unknown.note(say!(reading_block_history)).waiting(),
            false => unknown,
        };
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
        elapsed => say!(
            rate_a_second,
            rate = format_args!("{:.1}", counted as f64 * SECOND / elapsed as f64)
        ),
    };
    let (total, blocks) = (design::grouped(total), from_to(window.range));
    figure(rate).note(say!(total_in_blocks_blocks, total, blocks))
}

fn history(ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Memo {
    let (ladder, theme) = (*ladder, *theme);
    cx.part("nodes-health", move |view, _, cx| {
        windowed(&view.history(), &view.answers, &ladder, &theme, cx)
    })
}

struct Step {
    id: &'static str,
    label: &'static str,
    leads_on: bool,
    take: fn(&mut History, &mut Context<History>),
}

fn steps(health: &History) -> [Step; 3] {
    let step = |id, label, leads_on, take| Step {
        id,
        label,
        leads_on,
        take,
    };
    let (is_left, is_moved) = (!health.is_live(), !health.is_at_the_latest());
    [
        step(
            "nodes-history-older",
            say!(older),
            health.has_older(),
            History::older,
        ),
        step("nodes-history-newer", say!(newer), is_left, History::newer),
        step(
            "nodes-history-live",
            say!(latest),
            is_moved,
            History::latest,
        ),
    ]
}

fn windowed(
    health: &History,
    answers: &design::Answers,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let (asked, drawn) = (health.asked_for().get(), health.drawn().get());
    let shown = match (asked.refusal(), drawn.series()) {
        (None, Some(window)) => Some(window.range),
        _ => asked.range(),
    };
    let shown = shown.map(|range| say!(blocks_range, range = from_to(range)));
    let shown = super::list::caption_line(shown.unwrap_or_default(), ladder, theme);
    let coming = health.is_coming().then(|| {
        design::top_bar("nodes-history-reading", say!(reading_block_history), theme)
            .motion(design::shows_if_it_lasts())
    });
    let steps = steps(health).map(|step| {
        let press = cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
            tell(&view.history, cx, step.take)
        });
        design::button(step.id, step.label, ladder, theme, press)
            .named(say!(label_blocks, label = step.label))
            .small()
            .enabled(step.leads_on)
    });
    let steps = div()
        .flex()
        .flex_wrap()
        .gap(design::space::XS)
        .children(steps);
    let block = design::section(theme)
        .id("nodes-health")
        .child(design::section_bar(
            parts::title(
                "nodes-history-title",
                design::row_title(say!(history), ladder, theme),
            ),
            steps,
        ))
        .child(shown)
        .children(coming);
    if let Some(refusal) = asked.refusal() {
        let why = say!(
            history_unavailable_refusal,
            refusal = design::sentence(refusal)
        );
        let trying = asked.is_tried();
        return block.child(unread("nodes-history", why, trying, ladder, theme, cx));
    }
    let Some(window) = drawn.series() else {
        let coming = [INTERVAL, COUNT, THROUGHPUT].map(|(id, title)| {
            let of = format!("history-{id}");
            let coming =
                design::chart_to_come(of, title, say!(reading_block_history), ladder, theme);
            match (id, title) == INTERVAL {
                true => coming.limit(0., say!(cadence)).into_any_element(),
                false => coming.into_any_element(),
            }
        });
        return placed(block, coming.into(), cx);
    };
    charts(health, answers, window, block, ladder, theme, cx)
}

pub(super) fn unread(
    name: &str,
    why: String,
    is_tried: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    if is_tried {
        return design::refused_again(name, why, ladder, theme);
    }
    let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| {
        tell(&view.history, cx, History::retry);
    });
    design::refused(name, why, ladder, theme, retry)
}

fn charts(
    health: &History,
    answers: &design::Answers,
    window: &Window,
    block: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let points = &window.points;
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return block.child(design::quiet(say!(no_retained_facts_in_this), theme));
    };
    let span = Span {
        from: first.height.min(window.range.first),
        to: last.height.max(window.range.last) + 1,
        picked: health.picked,
    };
    let missing: Vec<(u64, u64)> = absent(points, window.range.first, window.range.last);
    let unknown: Vec<(u64, u64)> = points
        .iter()
        .filter(|point| point.interval_ms.is_none())
        .map(|point| (point.height, point.height + 1))
        .chain(missing.iter().copied())
        .collect();
    let cadence = window.cadence_ms as f64;
    let interval = Series {
        points: measured(points, |point| point.interval_ms.map(|ms| ms as f64)),
        top: ceiling(peak(points, |point| point.interval_ms.map(|ms| ms as f64)).max(2. * cadence)),
        step: false,
    };
    let interval_top = interval.top;
    let interval = drawn(health, INTERVAL, interval, span, millis, ladder, theme, cx)
        .grid(grid(interval_top, scale))
        .limit(cadence, say!(cadence_cadence, cadence = millis(cadence)))
        .gaps(unknown.clone());
    let count = Series {
        points: measured(points, |point| Some(f64::from(point.transactions))),
        top: ceiling(peak(points, |point| Some(f64::from(point.transactions))).max(2.)),
        step: true,
    };
    let count_top = count.top;
    let count = drawn(health, COUNT, count, span, whole, ladder, theme, cx)
        .grid(grid(count_top, whole))
        .gaps(missing);
    let rate = Series {
        points: measured(points, Sample::transactions_per_second),
        top: ceiling(peak(points, Sample::transactions_per_second).max(1.)),
        step: false,
    };
    let rate_top = rate.top;
    let rate = drawn(health, THROUGHPUT, rate, span, tenths, ladder, theme, cx)
        .grid(grid(rate_top, tenths))
        .gaps(unknown);
    let mut shown = vec![
        interval.into_any_element(),
        count.into_any_element(),
        rate.into_any_element(),
    ];
    if let Some(processing) = processing::chart(health, window, span, ladder, theme, cx) {
        shown.push(processing.into_any_element());
    }
    placed(block, shown, cx)
        .child(design::quiet(
            say!(shaded_columns_no_measurement_pointing),
            theme,
        ))
        .child(selected(health, points, ladder, theme, cx))
        .child(processing::details(
            health, window, answers, ladder, theme, cx,
        ))
}

fn placed(block: Stateful<Div>, shown: Vec<AnyElement>, cx: &mut Context<Nodes>) -> Stateful<Div> {
    match design::one_page(super::list::WIDTH, cx) {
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
    say!(value_ms, value = value.round() as u64)
}

pub(super) fn scale(ms: f64) -> String {
    let (seconds, hours) = (ms / SECOND, ms / HOUR);
    match ms {
        _ if ms <= MILLIS_ROOM => format!("{}ms", design::grouped(ms.round() as u64)),
        _ if seconds <= SECONDS_ROOM => format!("{}s", whole(seconds)),
        _ => format!("{}h", whole(hours)),
    }
}

fn whole(value: f64) -> String {
    let is_whole = (value - value.round()).abs() < f64::EPSILON;
    match is_whole {
        true => design::grouped(value.round() as u64),
        false => tenths(value),
    }
}

fn tenths(value: f64) -> String {
    format!("{value:.1}")
}

#[allow(clippy::too_many_arguments)]
fn drawn(
    health: &History,
    (id, title): Titled,
    series: Series,
    span: Span,
    words: fn(f64) -> String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> design::Chart {
    let is_newest = health.drawn().get().follows_the_tip();
    let now = match (series.points.last(), is_newest) {
        (Some((_, value)), true) => say!(value_now, value = words(*value)),
        (Some((height, value)), false) => {
            say!(value_at_height, value = words(*value), height = *height)
        }
        (None, _) => String::new(),
    };
    let aside = match span
        .picked
        .and_then(|height| design::nearest(&series, height))
    {
        Some((height, value)) => say!(value_at_height, value = words(value), height),
        None => series
            .points
            .iter()
            .copied()
            .max_by(|one, other| one.1.total_cmp(&other.1))
            .map_or_else(String::new, |(height, value)| {
                say!(peak_value_at_height, value = words(value), height)
            }),
    };
    let chart = design::chart(format!("history-{id}"), title, series, span, ladder, theme)
        .reading(now, aside)
        .ticks(design::grouped);
    picking(health, id, chart, cx)
}

pub(super) fn picking(
    health: &History,
    id: &'static str,
    chart: design::Chart,
    cx: &mut Context<Nodes>,
) -> design::Chart {
    let plot = format!("history-{id}");
    let plotted = health.plots.get(&plot).copied();
    chart
        .plotted(plotted, cx.rem_size())
        .on_bounds(
            cx.listener(move |view: &mut Nodes, bounds: &Bounds<Pixels>, _, cx| {
                tell(&view.history, cx, |history, cx| {
                    history.plotted(plot.clone(), *bounds, cx)
                })
            }),
        )
        .on_pick(
            cx.listener(|view: &mut Nodes, pointed: &Option<u64>, _, cx| {
                // None is a pointer that left the plot, whose block the row below still tells.
                if let Some(pointed) = *pointed {
                    tell(&view.history, cx, |history, cx| history.pick(pointed, cx));
                }
            }),
        )
}

fn selected(
    health: &History,
    points: &[Sample],
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let newest = points.last().map(|point| point.height);
    let told = health.picked.or(newest);
    let index = points.iter().position(|point| Some(point.height) == told);
    let previous = index
        .and_then(|index| index.checked_sub(1))
        .map(|index| points[index].height);
    let next = index
        .and_then(|index| points.get(index + 1))
        .map(|point| point.height);
    let choose = |height: Option<u64>, cx: &mut Context<Nodes>| {
        cx.listener(move |view: &mut Nodes, _, _, cx| {
            if let Some(height) = height {
                tell(&view.history, cx, |history, cx| history.pick(height, cx));
            }
        })
    };
    let detail = index.map_or_else(
        || say!(no_retained_facts_in_this).to_owned(),
        |index| {
            let point = &points[index];
            let interval = point
                .interval_ms
                .map_or(say!(unknown).into(), |ms| say!(ms_ms, ms));
            let rate = point
                .transactions_per_second()
                .map_or(say!(unknown).into(), |rate| format!("{rate:.2}/s"));
            say!(
                block_height_at_time_interval,
                height = point.height,
                time = design::date(point.time),
                interval,
                transactions = point.transactions,
                rate
            )
        },
    );
    let steps = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(
            design::button(
                "nodes-point-previous",
                say!(previous_block),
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
                say!(next_block),
                ladder,
                theme,
                choose(next, cx),
            )
            .small()
            .enabled(next.is_some()),
        );
    let line = div().id("nodes-health-detail");
    let line = match health.picked {
        Some(_) => design::announced(line),
        None => line,
    };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(
            design::room(line, design::rem(200.))
                .text_type(ladder.secondary)
                .child(detail),
        )
        .child(steps)
}

#[cfg(test)]
mod tests {
    use super::scale;

    #[test]
    fn a_scale_says_a_nights_stop_in_the_room_it_has() {
        for (ms, says) in [
            (950., "950ms"),
            (9_600., "9,600ms"),
            (54_000., "54s"),
            (3_600_000., "3,600s"),
            (43_200_000., "12h"),
        ] {
            assert_eq!(scale(ms), says);
        }
    }
}
