//! The agent's tabs and its dashboard: a range, its figures, four charts over it and ranked tables
//! whose rows open the calls behind them, a page at a time, each drawn apart. Each table and each
//! chart is one Tab stop, its rows and columns named by the figures they draw.
use super::{
    CALLS_AHEAD, DAY, Dashboard, Filter, HOUR, Interval, REFRESH, Ranked, Span, State, Tab, Table,
};
use crate::read::Detail;
use crate::ui::{caption, panel, waiting};
use crate::walked::List;
use crate::words::{Called, conversation_label};
use crate::{Agents, Screen};
use harness_contract::{UsageCause, UsageFacet, UsageKind, UsageRecord, UsageStat, UsageStatRow};
use view::design::{Ladder, Orientation, Presses, Rows, space, widths};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Sensor, Stateful};

const CELL: f32 = 84.;
const NAME_AT_LEAST: f32 = 180.;
const PLOT_HEIGHT: f32 = 112.;
const COLUMN_GAP: f32 = 2.;
const WIDEST_TABLE_CELLS: f32 = 9.;

fn compact(view: &Agents, ladder: &Ladder, cx: &App) -> bool {
    let gap = f32::from(space::MD.to_pixels(cx.rem_size()));
    let widest = NAME_AT_LEAST + (CELL + gap) * WIDEST_TABLE_CELLS;
    ladder.touch || !crate::ui::side_fits(view, px(widest), cx)
}

fn grown(part: Div, share: f32) -> Div {
    let mut part = part;
    part.style().flex_grow = Some(share.max(0.));
    part
}

fn rows_of(items: Vec<AnyElement>, per_row: usize, gap: Rems) -> Div {
    let mut items = items.into_iter().peekable();
    let mut rows = Vec::new();
    while items.peek().is_some() {
        let row: Vec<AnyElement> = items.by_ref().take(per_row.max(1)).collect();
        let missing = per_row.saturating_sub(row.len());
        rows.push(
            div()
                .flex()
                .gap(gap)
                .children(
                    row.into_iter()
                        .map(|item| div().flex_1().min_w_0().child(item)),
                )
                .children((0..missing).map(|_| div().flex_1())),
        );
    }
    div().flex().flex_col().gap(gap).children(rows)
}

pub(crate) fn short(number: u64) -> String {
    let scaled = |value: f64, unit: &str| match value {
        value if value < 10. => format!("{value:.2}{unit}"),
        value if value < 100. => format!("{value:.1}{unit}"),
        value => format!("{value:.0}{unit}"),
    };
    match number {
        0..10_000 => design::grouped(number),
        10_000..1_000_000 => scaled(number as f64 / 1e3, "K"),
        1_000_000..1_000_000_000 => scaled(number as f64 / 1e6, "M"),
        _ => scaled(number as f64 / 1e9, "B"),
    }
}

pub(crate) fn took(ms: u64) -> String {
    match ms {
        0..1_000 => say!(ms_ms, ms),
        1_000..60_000 => format!("{:.1}s", ms as f64 / 1e3),
        60_000..3_600_000 => format!("{}m", ms / 60_000),
        _ => format!("{:.1}h", ms as f64 / 3.6e6),
    }
}

fn share(part: u64, whole: u64) -> Option<f64> {
    (whole > 0).then(|| part as f64 / whole as f64)
}

fn percent(part: u64, whole: u64) -> String {
    share(part, whole).map_or_else(|| "–".into(), |share| format!("{:.1}%", share * 100.))
}

/// Some of the tokens of these answers, or a dash where nobody counted them.
fn counted(stat: &UsageStat, tokens: u64) -> String {
    match stat.is_counted() {
        true => short(tokens),
        false => "–".to_owned(),
    }
}

fn cache_hit(stat: &UsageStat) -> (u64, u64) {
    let usage = &stat.usage;
    (
        usage.cache_read,
        usage.input + usage.cache_read + usage.cache_write,
    )
}

fn quantile(timing: &harness_contract::Timing, per_mille: u64) -> String {
    timing.quantile(per_mille).map_or_else(|| "–".into(), took)
}

fn or_dash(count: u64) -> String {
    match count {
        0 => "–".into(),
        count => design::grouped(count),
    }
}

pub(crate) fn tabs(
    view: &Agents,
    conversations: usize,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let (picked, calls) = {
        let usage = view.usage();
        let lit = view.look.stands_under(usage.tab);
        (lit, usage.counted())
    };
    let shown = view.look.tabs();
    let at = shown.iter().position(|tab| *tab == picked);
    let bar = design::composite("agent-tabs", Role::TabList, say!(agent))
        .orientation(Orientation::Horizontal)
        .wrap()
        .active(at.unwrap_or(0), shown.len())
        .on_move(cx.processor(|view: &mut Agents, index: usize, _, cx| {
            view.usage_tab(view.look.tabs()[index], cx);
        }));
    let items = bar.items();
    let tabs: Vec<_> = shown
        .iter()
        .copied()
        .enumerate()
        .map(|(index, tab)| {
            let label = match (tab, calls) {
                (Tab::Conversations, _) => say!(conversations_conversations, conversations),
                (Tab::Record, _) => view.look.record().to_owned(),
                (Tab::Calls, Some(calls)) => say!(calls_and_count, calls),
                _ => tab.label().to_owned(),
            };
            let click = items.click(index);
            let id = SharedString::from(format!("agent-tab-{}", tab.word()));
            items.placed(
                index,
                design::tab(id, label, tab == picked, ladder, theme, click),
                Role::Tab,
            )
        })
        .collect();
    design::strip(bar.build().flex().children(tabs), ladder, theme)
}

fn range_bar(
    state: &State,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let picked = Span::ALL.iter().position(|span| *span == state.span);
    let pick = cx.listener(|view: &mut Agents, span: &Span, _, cx| view.usage_span(*span, cx));
    let choices = Span::ALL.map(|span| {
        let id = format!("usage-span-{}", span.word().unwrap_or("custom"));
        (ElementId::Name(id.into()), SharedString::from(span.label()))
    });
    let spans = design::segmented(
        "usage-span",
        say!(range),
        ladder,
        theme,
        picked,
        choices,
        move |index, window, app| pick(&Span::ALL[index], window, app),
    );
    let refresh = design::button(
        REFRESH,
        say!(refresh),
        ladder,
        theme,
        cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.usage_refresh(cx)),
    )
    .kind(design::Kind::Quiet)
    .busy(state.refreshes)
    .result(say!(up_to_date), state.answers.of(REFRESH, cx))
    .flush();
    let stale = state.data.refused().map(|why| {
        let again = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.usage_refresh(cx));
        design::refused("usage-kept", design::sentence(why), ladder, theme, again)
    });
    let date = |id: &'static str, name: &'static str, typed: &TextField, label: &'static str| {
        let input = Input::new(id, typed, name).placeholder("YYYY-MM-DD");
        let field = design::field(input, ladder, theme).label(label);
        let room = div().id(format!("{id}-room")).flex_none();
        room.w(widths::COLUMN).child(field)
    };
    let custom = (state.span == Span::Custom).then(|| {
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap(space::SM)
            .child(date(
                "usage-from",
                say!(start_date),
                &state.from,
                say!(start_utc),
            ))
            .child(date(
                "usage-to",
                say!(end_date),
                &state.to,
                say!(end_excluded),
            ))
            .child(design::button(
                "usage-apply",
                say!(apply),
                ladder,
                theme,
                cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.usage_apply(cx)),
            ))
    });
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(space::LG)
                .child(spans)
                .child(refresh),
        )
        .children(custom)
        .children(stale)
        .children(state.problem.as_ref().map(|problem| {
            caption(problem.clone(), theme)
                .id("usage-problem")
                .role(Role::Alert)
                .aria_live(view::accesskit::Live::Assertive)
        }))
}

fn before_words(span: Span) -> &'static str {
    match span {
        Span::Day => say!(n24_hours_before),
        Span::Week => say!(n7_days_before),
        Span::Month => say!(n30_days_before),
        Span::Custom => say!(range_before),
    }
}

fn change(now: u64, before: u64, span: Span) -> String {
    match share(now, before) {
        Some(ratio) => {
            let moved = (ratio - 1.) * 100.;
            say!(
                moved_on_span,
                moved = format_args!("{:+.0}", moved),
                span = before_words(span)
            )
        }
        None => say!(none_in_span, span = before_words(span)),
    }
}

fn reasons_note(data: &Dashboard) -> String {
    let rows = data
        .table(Table::Reasons)
        .map(|ranked| ranked.rows.as_slice());
    let retried: Vec<String> = rows
        .unwrap_or_default()
        .iter()
        .filter_map(|row| match &row.facet {
            UsageFacet::Reason {
                cause: UsageCause::Retry,
                reason,
                ..
            } => Some(format!("{} {}", row.stat.retries, reason)),
            _ => None,
        })
        .take(2)
        .collect();
    match retried.is_empty() {
        true => say!(model_calls_tried_again).into(),
        false => retried.join(" · "),
    }
}

fn figures(
    data: &Dashboard,
    span: Span,
    per_row: usize,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let whole = &data.whole;
    let (hit, read) = cache_hit(whole);
    let (hit_before, read_before) = cache_hit(&data.before);
    let hit_moved = share(hit, read)
        .zip(share(hit_before, read_before))
        .map_or_else(
            || say!(of_input_tokens).to_owned(),
            |(now, before)| {
                say!(
                    before_pts_of_input_tokens,
                    before = format_args!("{:+.1}", (now - before) * 100.)
                )
            },
        );
    let calls = whole.calls();
    let compactions_note = match whole.untokened_summaries {
        0 => say!(compaction_summaries).to_owned(),
        count => say!(count_without_token_count, count),
    };
    let mut shown = vec![
        (
            "tokens",
            say!(tokens),
            counted(whole, whole.tokens()),
            match whole.is_counted() {
                true => change(whole.tokens(), data.before.tokens(), span),
                false => say!(tokens_not_recorded).to_owned(),
            },
        ),
        (
            "response",
            say!(response_time),
            quantile(&whole.response_time, 950),
            say!(
                p95_p50_response_time,
                response_time = quantile(&whole.response_time, 500)
            ),
        ),
        (
            "failure",
            say!(failure_rate),
            percent(whole.failures(), calls),
            say!(whole_of_calls_model_and, whole = whole.failures(), calls),
        ),
        ("cache", say!(cache_hit), percent(hit, read), hit_moved),
    ];
    if !ladder.touch {
        let per_response = whole.tokens().checked_div(whole.responses);
        let each = per_response.filter(|_| whole.is_counted()).map_or_else(
            || "–".to_owned(),
            |each| say!(each_tokens_each, each = short(each)),
        );
        shown.extend([
            (
                "responses",
                say!(responses),
                design::grouped(whole.responses),
                each,
            ),
            (
                "tools",
                say!(tool_runs),
                design::grouped(whole.tool_runs),
                say!(ms_running, ms = took(whole.run_time.ms)),
            ),
            (
                "retries",
                say!(retries),
                design::grouped(whole.retries),
                reasons_note(data),
            ),
            (
                "compactions",
                say!(compactions),
                design::grouped(whole.summaries),
                compactions_note,
            ),
        ]);
    }
    let figures = shown
        .into_iter()
        .map(|(key, label, value, note)| {
            let id = SharedString::from(format!("usage-figure-{key}"));
            design::figure(id, label, value, ladder, theme)
                .note(note)
                .into_any_element()
        })
        .collect();
    rows_of(figures, per_row, space::LG)
}

type Column = (Interval, Vec<(f64, Hsla)>, Vec<String>);

struct Plot {
    key: &'static str,
    label: &'static str,
    now: String,
    columns: Vec<Column>,
    top: f64,
    keys: Vec<(&'static str, Hsla)>,
}

fn buckets(data: &Dashboard) -> Vec<(Interval, UsageStat)> {
    let first = data.interval.from / HOUR * HOUR;
    let count = (data.interval.to - first).div_ceil(data.step);
    (0..count)
        .map(|index| {
            let from = first + index * data.step;
            let stat = data
                .series
                .iter()
                .find(|(start, _)| *start == from)
                .map(|(_, stat)| stat.clone())
                .unwrap_or_default();
            let to = (from + data.step).min(data.interval.to);
            (Interval { from, to }, stat)
        })
        .collect()
}

fn plots(data: &Dashboard, theme: &Theme) -> Vec<Plot> {
    let shade = |opacity: f32| theme.foreground.opacity(opacity);
    let when = |at: &Interval| axis_words(at.from, data.step);
    let buckets = buckets(data);
    let tokens: Vec<_> = buckets
        .iter()
        .map(|(at, stat)| {
            let usage = &stat.usage;
            let layers = vec![
                (usage.output as f64, shade(1.)),
                (usage.input as f64, shade(0.6)),
                (usage.cache_write as f64, shade(0.4)),
                (usage.cache_read as f64, shade(0.18)),
            ];
            let lines = match stat.is_counted() {
                true => vec![
                    when(at),
                    say!(stat_tokens, stat = short(stat.tokens())),
                    say!(
                        output_output_input_input,
                        output = short(usage.output),
                        input = short(usage.input)
                    ),
                    say!(
                        cache_write_cache_write_cache_read,
                        cache_write = short(usage.cache_write),
                        cache_read = short(usage.cache_read)
                    ),
                ],
                false => vec![when(at), say!(tokens_not_recorded).to_owned()],
            };
            (*at, layers, lines)
        })
        .collect();
    let times: Vec<_> = buckets
        .iter()
        .map(|(at, stat)| {
            let p50 = stat.response_time.quantile(500).unwrap_or(0) as f64;
            let p95 = stat.response_time.quantile(950).unwrap_or(0) as f64;
            (
                *at,
                vec![(p50, shade(1.)), ((p95 - p50).max(0.), shade(0.25))],
                vec![
                    when(at),
                    say!(
                        p50_response_time_p95_stat,
                        response_time = quantile(&stat.response_time, 500),
                        stat = quantile(&stat.response_time, 950)
                    ),
                ],
            )
        })
        .collect();
    let calls: Vec<_> = buckets
        .iter()
        .map(|(at, stat)| {
            let failed = stat.failures();
            let fine = stat.calls().saturating_sub(failed);
            (
                *at,
                vec![(failed as f64, theme.danger), (fine as f64, shade(0.7))],
                vec![
                    when(at),
                    say!(stat_calls_failed_failed, stat = stat.calls(), failed),
                ],
            )
        })
        .collect();
    let hits: Vec<_> = buckets
        .iter()
        .map(|(at, stat)| {
            let (hit, read) = cache_hit(stat);
            (
                *at,
                vec![(share(hit, read).unwrap_or(0.), shade(0.6))],
                vec![when(at), say!(read_cache_hit, read = percent(hit, read))],
            )
        })
        .collect();
    let height = |columns: &[Column]| {
        columns
            .iter()
            .map(|(_, layers, _)| layers.iter().map(|(value, _)| value).sum::<f64>())
            .fold(0., f64::max)
    };
    let whole = &data.whole;
    let (hit, read) = cache_hit(whole);
    vec![
        Plot {
            key: "tokens",
            label: say!(tokens),
            now: counted(whole, whole.tokens()),
            top: height(&tokens),
            columns: tokens,
            keys: vec![
                (say!(output_in_text), shade(1.)),
                (say!(input_in_text), shade(0.6)),
                (say!(cache_write_in_text), shade(0.4)),
                (say!(cache_read_in_text), shade(0.18)),
            ],
        },
        Plot {
            key: "response",
            label: say!(response_time),
            now: say!(
                p95_response_time,
                response_time = quantile(&whole.response_time, 950)
            ),
            top: height(&times),
            columns: times,
            keys: vec![("p50", shade(1.)), ("p95", shade(0.25))],
        },
        Plot {
            key: "calls",
            label: say!(model_and_tool_calls),
            now: say!(
                whole_failures_failed,
                whole = whole.calls(),
                failures = whole.failures()
            ),
            top: height(&calls),
            columns: calls,
            keys: vec![
                (say!(calls_in_text), shade(0.7)),
                (say!(failed_in_text), theme.danger),
            ],
        },
        Plot {
            key: "cache",
            label: say!(cache_hit),
            now: percent(hit, read),
            top: 1.,
            columns: hits,
            keys: vec![(say!(share_of_input_tokens_read), shade(0.6))],
        },
    ]
}

struct ColumnTip {
    lines: Vec<String>,
    theme: Theme,
}

impl Render for ColumnTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("usage-column-tip")
            .flex()
            .flex_col()
            .px(space::SM)
            .py(space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_type(design::text::SECONDARY)
            .children(self.lines.clone())
    }
}

fn axis_words(at: u64, step: u64) -> String {
    match step < DAY {
        true => format!("{} {}", design::day(at), design::clock(at)),
        false => design::day(at),
    }
}

pub(super) fn between(over: Interval) -> String {
    let said = |at: u64| format!("{} {}", design::day(at), design::clock(at));
    let to = match design::day(over.from) == design::day(over.to) {
        true => design::clock(over.to),
        false => said(over.to),
    };
    say!(from_from_to_to, from = said(over.from), to)
}

fn every_call(state: &State) -> String {
    let over = match (state.span, state.interval) {
        (Span::Custom, Some(interval)) => between(interval),
        (Span::Custom, None) => say!(in_range).to_owned(),
        (span, _) => say!(in_last_span, span = span.label()),
    };
    say!(every_call_over_newest_first, over)
}

fn column_id(chart: &str, from: u64) -> SharedString {
    SharedString::from(format!("usage-{chart}-{from}"))
}

fn chart(
    view: &Agents,
    id: ElementId,
    plot: Plot,
    step: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let top = if plot.top > 0. { plot.top } else { 1. };
    let first = plot.columns.first().map(|(at, _, _)| at.from);
    let last = plot.columns.last().map(|(at, _, _)| at.from);
    let picked = {
        let usage = view.usage();
        let every = usage.filter.as_ref().filter(|shown| shown.facet.is_none());
        every.map(|shown| shown.interval)
    };
    let presses = plot.columns.iter().map(|(at, _, _)| {
        let filter = Filter {
            facet: None,
            interval: *at,
            label: say!(calls_at, at = between(*at)),
        };
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.usage_filter(Some(filter.clone()), cx)
        });
        Presses::of(column_id(plot.key, at.from)).press(open)
    });
    let presses = presses.collect();
    let named = design::heard([plot.label.to_owned(), plot.now.clone()]);
    let (line, made) = view.walks(List::Columns(plot.key), named, presses, cx);
    let mut under_the_keys = None;
    let columns = plot.columns.into_iter().enumerate();
    let columns = columns.map(|(at, (of, layers, lines))| {
        let theme = *theme;
        let lit = made.is_lit(at);
        if lit {
            under_the_keys = Some(lines.join(" · "));
        }
        let heard = design::heard(lines.clone());
        let filled: f64 = layers.iter().map(|(value, _)| value).sum();
        let empty = grown(div(), ((top - filled) / top).clamp(0., 1.) as f32);
        let column = div()
            .id(column_id(plot.key, of.from))
            .flex_1()
            .h_full()
            .flex()
            .flex_col_reverse()
            .when(lit, |column| column.bg(theme.surface_raised))
            .tooltip(move |_, cx| {
                cx.new(|_| ColumnTip {
                    lines: lines.clone(),
                    theme,
                })
                .into()
            })
            .children(layers.into_iter().map(|(value, colour)| {
                grown(
                    div().w_full().bg(colour),
                    ((value / top).clamp(0., 1.)) as f32,
                )
            }))
            .child(empty);
        made.option(at, column, picked == Some(of))
            .aria_label(heard)
    });
    let columns: Vec<_> = columns.collect();
    let now = under_the_keys.unwrap_or(plot.now);
    let keys = plot.keys.into_iter().map(|(name, colour)| {
        div()
            .flex()
            .items_center()
            .gap(space::XXS)
            .child(div().flex_none().size(space::SM).bg(colour))
            .child(name)
    });
    let axis = [first, last]
        .into_iter()
        .flatten()
        .map(|at| div().child(axis_words(at, step)));
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(space::XS)
        .p(space::LG)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(
            design::wraps(div().flex().gap(space::SM), ladder)
                .items_baseline()
                .justify_between()
                .child(
                    div()
                        .text_type(ladder.label)
                        .font_weight(FontWeight::MEDIUM)
                        .child(plot.label),
                )
                .child(design::quiet(now, theme)),
        )
        .child(
            line.h(px(PLOT_HEIGHT))
                .flex()
                .items_end()
                .gap(px(COLUMN_GAP))
                .border_b_1()
                .border_color(theme.border)
                .children(columns),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .children(axis),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(space::LG)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .children(keys),
        )
}

struct Cell {
    text: String,
    said: Option<String>,
    note: Option<String>,
    share: Option<f64>,
    bad: bool,
    wide: bool,
}

fn cell(text: impl Into<String>) -> Cell {
    Cell {
        text: text.into(),
        said: None,
        note: None,
        share: None,
        bad: false,
        wide: false,
    }
}

impl Cell {
    fn said(mut self, said: impl Into<String>) -> Self {
        self.said = Some(said.into());
        self
    }
    fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
    fn share(mut self, share: f64) -> Self {
        self.share = Some(share);
        self
    }
    fn bad(mut self, bad: bool) -> Self {
        self.bad = bad;
        self
    }
    fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
}

fn cells(
    id: SharedString,
    cells: Vec<Cell>,
    head: bool,
    compact: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let shown = cells.into_iter().filter(|cell| !(cell.wide && compact));
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::MD)
        .map(|row| design::wraps(row, ladder))
        .py(space::XS)
        .when(head, |row| {
            row.text_type(ladder.secondary).text_color(theme.muted)
        })
        .when(!head, |row| {
            row.min_h(ladder.hit)
                .border_t_1()
                .border_color(theme.border)
        });
    row.children(shown.enumerate().map(|(index, cell)| {
        let colour = if cell.bad {
            theme.danger
        } else {
            theme.foreground
        };
        let words = div()
            .child(cell.text)
            .when(!head, |words| words.text_color(colour));
        let note = cell.note.map(|note| caption(note, theme));
        let bar = cell.share.map(|share| {
            let share = share.clamp(0., 1.) as f32;
            div()
                .w_full()
                .h(space::XXS)
                .flex()
                .bg(theme.border)
                .child(grown(div().h_full().bg(theme.foreground), share))
                .child(grown(div(), 1. - share))
        });
        match (ladder.narrow, index) {
            (true, _) => div()
                .w_full()
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(words)
                .children(note)
                .children(bar)
                .into_any_element(),
            (false, 0) => div()
                .flex_1()
                .min_w(px(if compact { 0. } else { NAME_AT_LEAST }))
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(words.truncate())
                .children(note)
                .children(bar)
                .into_any_element(),
            (false, _) => div()
                .flex_none()
                .w(px(CELL))
                .flex()
                .flex_col()
                .items_end()
                .whitespace_nowrap()
                .child(words)
                .children(note)
                .into_any_element(),
        }
    }))
}

fn statuses(stat: &UsageStat) -> String {
    let failed: Vec<String> = stat
        .statuses
        .iter()
        .filter(|(status, _)| *status >= 400)
        .map(|(status, count)| format!("{count} × {status}"))
        .collect();
    match (failed.is_empty(), stat.request_failed) {
        (true, 0) => "–".into(),
        (true, failed) => design::grouped(failed),
        (false, _) => failed.join(" · "),
    }
}

fn cause_words(cause: UsageCause) -> &'static str {
    match cause {
        UsageCause::ModelFailure => say!(model_call_failed),
        UsageCause::Retry => say!(model_call_retried),
        UsageCause::ToolFailed => say!(tool_failed),
        UsageCause::ToolRefused => say!(tool_refused),
        UsageCause::RequestFailed => say!(egress_request_failed),
    }
}

fn label_of(facet: &UsageFacet, detail: Option<&Detail>, called: Called) -> String {
    match facet {
        UsageFacet::Whole => say!(every_call).into(),
        UsageFacet::Model { model, summary } => match summary {
            true => say!(model_compaction_summaries, model),
            false => model.clone(),
        },
        UsageFacet::Tool { name } => name.clone(),
        UsageFacet::Egress { service, method } => format!("{service} · {method}"),
        UsageFacet::Reason {
            cause,
            reason,
            place,
        } => [reason.as_str(), place.as_str(), cause_words(*cause)]
            .into_iter()
            .filter(|words| !words.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        UsageFacet::Conversation { conversation } => detail
            .into_iter()
            .flat_map(|detail| &detail.threads)
            .find(|row| row.id == *conversation)
            .map_or_else(
                || say!(conversation_conversation, conversation),
                |row| conversation_label(row, called),
            ),
    }
}

fn row_cells(table: Table, row: &UsageStatRow, most: u64, label: String, app: &App) -> Vec<Cell> {
    let stat = &row.stat;
    let last = || {
        let last = stat.last;
        let ages = move |now| (design::ago(now, last), design::ago_in_words(now, last));
        let (ago, said) = app.timed(ages).unwrap_or_else(|| ages(last));
        cell(ago).said(said).wide()
    };
    match table {
        Table::Models => {
            let usage = &stat.usage;
            let answered = stat.responses + stat.summaries;
            let rate = stat
                .timed_output
                .checked_mul(1000)
                .and_then(|output| output.checked_div(stat.response_time.ms))
                .map_or_else(|| "–".to_owned(), |rate| format!("{rate}/s"));
            vec![
                cell(label),
                cell(design::grouped(answered)),
                cell(counted(stat, usage.input)).wide(),
                cell(counted(stat, usage.cache_write)).wide(),
                cell(counted(stat, usage.cache_read)).wide(),
                cell(counted(stat, usage.output)).wide(),
                cell(
                    stat.tokens()
                        .checked_div(answered)
                        .filter(|_| stat.is_counted())
                        .map_or_else(|| "–".into(), short),
                )
                .wide(),
                cell(quantile(&stat.response_time, 500)).wide(),
                cell(quantile(&stat.response_time, 950)),
                cell(rate).wide(),
            ]
        }
        Table::Tools => {
            let runs = stat.tool_runs + stat.tool_refused;
            let failed = match stat.tool_failed {
                0 => "–".to_owned(),
                failed => format!(
                    "{} · {}",
                    design::grouped(failed),
                    percent(failed, stat.tool_runs)
                ),
            };
            vec![
                cell(label)
                    .note(say!(runs, runs))
                    .share(share(runs, most).unwrap_or(0.)),
                cell(failed).bad(stat.tool_failed > 0),
                cell(or_dash(stat.tool_refused))
                    .bad(stat.tool_refused > 0)
                    .wide(),
                cell(quantile(&stat.run_time, 500)).wide(),
                cell(quantile(&stat.run_time, 950)).wide(),
                cell(took(stat.run_time.ms)).wide(),
            ]
        }
        Table::Egress => vec![
            cell(label),
            cell(design::grouped(stat.requests)),
            cell(statuses(stat)).bad(stat.request_failed > 0),
            cell(quantile(&stat.request_time, 500)).wide(),
            cell(quantile(&stat.request_time, 950)).wide(),
        ],
        Table::Reasons => {
            let count = stat.failures() + stat.retries;
            vec![
                cell(label),
                cell(design::grouped(count)).bad(stat.failures() > 0),
                last(),
            ]
        }
        Table::Conversations => vec![
            cell(label),
            cell(design::grouped(stat.responses)).wide(),
            cell(counted(stat, stat.tokens())),
            cell(design::grouped(stat.tool_runs)).wide(),
            cell(or_dash(stat.failures())).bad(stat.failures() > 0),
            cell(or_dash(stat.summaries)).wide(),
            last(),
        ],
    }
}

fn header(table: Table) -> (&'static str, Vec<Cell>) {
    let named = |names: &[(&str, bool)]| {
        names
            .iter()
            .map(|(name, wide)| match wide {
                true => cell(*name).wide(),
                false => cell(*name),
            })
            .collect()
    };
    match table {
        Table::Models => (
            say!(models),
            named(&[
                (say!(model), false),
                (say!(responses), false),
                (say!(input), true),
                (say!(cache_write), true),
                (say!(cache_read), true),
                (say!(output), true),
                (say!(per_response), true),
                ("p50", true),
                ("p95", false),
                ("Output/s", true),
            ]),
        ),
        Table::Tools => (
            say!(tools),
            named(&[
                (say!(tool_and_runs), false),
                (say!(failed), false),
                (say!(refused), true),
                ("p50", true),
                ("p95", true),
                (say!(time_running), true),
            ]),
        ),
        Table::Egress => (
            say!(network),
            named(&[
                (say!(service_method), false),
                (say!(requests), false),
                (say!(errors), false),
                ("p50", true),
                ("p95", true),
            ]),
        ),
        Table::Reasons => (
            say!(failures_and_retries),
            named(&[
                (say!(reason_where), false),
                (say!(count), false),
                (say!(last), true),
            ]),
        ),
        Table::Conversations => (
            say!(conversations),
            named(&[
                (say!(conversation), false),
                (say!(responses), true),
                (say!(tokens), false),
                (say!(tool_runs), true),
                (say!(failed), false),
                (say!(compactions), true),
                (say!(last), true),
            ]),
        ),
    }
}

const NOTHING: &str = "–";

fn worded(head: &[Cell], cells: Vec<Cell>, compact: bool) -> Vec<Cell> {
    let kept = head.iter().zip(cells).enumerate();
    let kept = kept.filter(|(_, (_, cell))| !(cell.wide & compact));
    kept.map(|(at, (head, cell))| Cell {
        text: match at {
            0 => cell.text,
            _ => format!("{} {}", head.text, cell.text),
        },
        ..cell
    })
    .collect()
}

fn heard(head: &[Cell], cells: &[Cell], compact: bool) -> String {
    let drawn = head.iter().zip(cells).enumerate();
    let drawn = drawn.filter(|(_, (_, cell))| !(cell.wide & compact) & (cell.text != NOTHING));
    let lines = drawn.flat_map(|(at, (head, cell))| {
        let said = cell.said.as_ref().unwrap_or(&cell.text);
        let said = match at {
            0 => said.clone(),
            _ => format!("{} {said}", head.text),
        };
        [Some(said), cell.note.clone()].into_iter().flatten()
    });
    design::heard(lines)
}

fn table(agent: u64, table: Table, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    let id = SharedString::from(format!("usage-{}", table.word()));
    cx.part(id.clone(), move |view, _, cx| {
        let usage = view.usage();
        let data = usage.dashboard(agent);
        let ranked = data.map(|data| {
            let none = Ranked::default();
            let ranked = data.table(table).unwrap_or(&none);
            rows_ranked(view, table, ranked, data.interval, cx, &theme, &ladder)
        });
        div()
            .id(id.clone())
            .flex()
            .flex_col()
            .min_w_0()
            .children(ranked.into_iter().flatten())
    })
}

#[allow(clippy::too_many_arguments)]
fn rows_ranked(
    view: &Agents,
    table: Table,
    ranked: &Ranked,
    interval: Interval,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let (title, head) = header(table);
    let key = table.word();
    let most = ranked
        .rows
        .iter()
        .map(|row| row.stat.tool_runs + row.stat.tool_refused)
        .max()
        .unwrap_or(0);
    let called = view.called();
    let detail = (table == Table::Conversations).then(|| view.detail());
    let detail = detail.as_ref().and_then(|detail| detail.data.ready());
    let compact = compact(view, ladder, cx);
    let labels = ranked.rows.iter();
    let labels: Vec<String> = labels
        .map(|row| label_of(&row.facet, detail, called))
        .collect();
    let row_id = |index: usize| SharedString::from(format!("usage-{key}-{index}"));
    let presses = ranked.rows.iter().zip(&labels);
    let presses = presses.map(|(row, label)| {
        let filter = Filter {
            facet: Some(row.facet.clone()),
            interval,
            label: label.clone(),
        };
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.usage_filter(Some(filter.clone()), cx)
        });
        Presses::of(format!("{:?}", row.facet)).press(open)
    });
    let presses: Vec<Presses> = presses.collect();
    let walked = (!presses.is_empty()).then(|| {
        let list = view.walks(List::Ranked(table), title, presses, cx);
        let (list, made) = design::partly(list, ranked.more);
        let rows = ranked.rows.iter().zip(labels).enumerate();
        let rows = rows.map(|(index, (row, label))| {
            let surface = theme.surface;
            let shown = row_cells(table, row, most, label, cx);
            let heard = heard(&head, &shown, compact);
            let shown = match ladder.narrow {
                true => worded(&head, shown, compact),
                false => shown,
            };
            let row = cells(row_id(index), shown, false, compact, theme, ladder)
                .when(made.is_lit(index), |row| row.bg(surface))
                .hover(move |style| style.bg(surface))
                .map(|row| design::pressed_row(row, ladder));
            made.option(index, row, false).aria_label(heard)
        });
        let rows: Vec<_> = rows.collect();
        list.flex().flex_col().children(rows)
    });
    let empty = walked
        .is_none()
        .then(|| caption(say!(none_in_this_range), theme));
    let more = ranked.more.then(|| {
        design::button(
            SharedString::from(format!("usage-{key}-more")),
            say!(more),
            ladder,
            theme,
            cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.usage_more(table, cx)),
        )
        .kind(design::Kind::Quiet)
    });
    let title = design::section_head(
        SharedString::from(format!("usage-{key}-head")),
        title,
        ladder,
        theme,
    );
    let columns = (!ladder.narrow).then(|| {
        let id = SharedString::from(format!("usage-{key}-columns"));
        cells(id, head, true, compact, theme, ladder)
    });
    let mut drawn = vec![title.into_any_element()];
    drawn.extend(columns.map(IntoElement::into_any_element));
    drawn.extend(walked.map(IntoElement::into_any_element));
    drawn.extend(empty.map(IntoElement::into_any_element));
    drawn.extend(more.map(IntoElement::into_any_element));
    drawn
}

const METRICS: &str = "usage-metrics";

pub(crate) fn metrics(
    agent: u64,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let metrics = cx.part(METRICS, move |view, _, cx| {
        dashboard(view, agent, cx, &theme, &ladder)
    });
    metrics.into_any_element()
}

fn dashboard(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let usage = view.usage();
    let state = &*usage;
    let body = div()
        .id(METRICS)
        .flex()
        .flex_col()
        .gap(space::XL)
        .child(range_bar(state, cx, theme, ladder));
    let room = div().id("usage-figures");
    let (range, is_read) = (Interval::key(state.interval), view.are_figures_read(agent));
    let look = (*theme, *ladder);
    body.child(cx.until_read(room, range, is_read, move |view, _, cx| {
        let (theme, ladder) = &look;
        measured(view, agent, cx, theme, ladder)
    }))
}

fn measured(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let usage = view.usage();
    let state = &*usage;
    let body = div().flex().flex_col().gap(space::XL);
    if let Some(status) = waiting("usage", &state.data, cx, theme, ladder) {
        return body.child(status);
    }
    let Some(data) = state.dashboard(agent) else {
        return body;
    };
    let mut notes = Vec::new();
    if !data.complete {
        notes.push(say!(older_calls_are_still_being).to_owned());
    }
    if data.whole.unattributed > 0 {
        notes.push(say!(
            events_without_attribution_are_left,
            unattributed = data.whole.unattributed
        ));
    }
    let notes = notes.into_iter().map(|note| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.warning)
            .child(note)
    });
    let step = data.step;
    let charts: Vec<_> = view::keyed(plots(data, theme), |plot| {
        format!("usage-chart-{}", plot.key)
    })
    .map(|(id, plot)| chart(view, id, plot, step, cx, theme, ladder).into_any_element())
    .collect();
    let ranked = |of: Table| table(agent, of, cx, theme, ladder).into_any_element();
    let halves = vec![ranked(Table::Egress), ranked(Table::Reasons)];
    let (models, tools) = (ranked(Table::Models), ranked(Table::Tools));
    let conversations = ranked(Table::Conversations);
    let per_row = if ladder.touch { 1 } else { 2 };
    let figure_gap = f32::from(space::LG.to_pixels(cx.rem_size()));
    let figures_per_row = if ladder.narrow {
        1
    } else if ladder.touch {
        2
    } else if crate::ui::side_fits(view, px((CELL + figure_gap) * 8.), cx) {
        8
    } else {
        4
    };
    let halves = rows_of(halves, per_row, space::XL);
    body.children(notes)
        .child(figures(data, state.span, figures_per_row, theme, ladder))
        .child(rows_of(charts, per_row, space::LG))
        .child(models)
        .child(tools)
        .child(halves)
        .child(conversations)
}

fn kind_words(record: &UsageRecord) -> (String, String, bool) {
    match &record.kind {
        UsageKind::Model { model, usage, .. } => {
            let all = usage.input + usage.output + usage.cache_read + usage.cache_write;
            (
                say!(model_response_model, model),
                match usage.is_counted() {
                    true => say!(all_tokens, all = short(all)),
                    false => say!(tokens_not_recorded).into(),
                },
                false,
            )
        }
        UsageKind::Summary { usage, .. } => (
            say!(compaction_summary).into(),
            usage.map_or_else(
                || say!(tokens_not_recorded).into(),
                |usage| say!(output_tokens, output = short(usage.input + usage.output)),
            ),
            false,
        ),
        UsageKind::Tool { name, failed, .. } => {
            let timing = record
                .started
                .zip(record.finished)
                .map(|(from, to)| took(to.saturating_sub(from)));
            let outcome = match failed {
                Some(true) => say!(failed_in_text),
                Some(false) => "ok",
                None => say!(no_outcome_yet),
            };
            let words = timing.map_or(outcome.to_owned(), |timing| format!("{outcome} · {timing}"));
            (say!(tool_name, name), words, *failed == Some(true))
        }
        UsageKind::ToolRefusal { name, .. } => {
            (say!(refused_name, name), say!(refused_in_text).into(), true)
        }
        UsageKind::Retry { reason } => (say!(retry).into(), reason.clone(), false),
        UsageKind::ModelFailure { reason } => (say!(model_failure).into(), reason.clone(), true),
        UsageKind::Egress { request, .. } => (
            format!(
                "{} · {} {}",
                request.service, request.method, request.target
            ),
            request.status.map_or_else(
                || say!(no_answer).into(),
                |status| say!(http_status, status),
            ),
            request.failed == Some(true),
        ),
    }
}

fn call_id(record: &UsageRecord) -> SharedString {
    SharedString::from(format!("usage-call-{}", record.event))
}

/// What an opened call says of itself, leaving out what there is no record of.
fn facts(record: &UsageRecord) -> Vec<String> {
    let event = say!(
        event_event_block_height,
        event = record.event,
        height = record.height
    );
    let frame = record.frame.map(|seq| say!(frame_seq_in_text, seq));
    let execution = record.execution.as_deref();
    let execution = execution.map(|execution| say!(execution_execution, execution));
    let stands = [Some(event), frame, execution].into_iter().flatten();
    let mut facts = vec![stands.collect::<Vec<_>>().join(" · ")];
    let ran = record.started.zip(record.finished);
    facts.extend(ran.map(|(from, to)| say!(took_from, from = took(to.saturating_sub(from)))));
    if !record.attribution_known {
        facts.push(say!(attribution_unavailable_left_out_of).into());
    }
    if let UsageKind::Model { usage, tools, .. } = &record.kind {
        facts.push(match usage.is_counted() {
            true => say!(
                input_input_output_output_cache_read,
                input = usage.input,
                output = usage.output,
                cache_read = usage.cache_read,
                cache_write = usage.cache_write,
                tools = tools.len()
            ),
            false => say!(count_tool_calls_asked, tools = tools.len()),
        });
    }
    facts
}

fn call_row(
    at: usize,
    open: bool,
    record: &UsageRecord,
    made: &Rows,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (kind, figure, bad) = kind_words(record);
    let time = design::date(record.time);
    let of = say!(
        conversation_conversation,
        conversation = record.conversation
    );
    let facts = match open {
        true => facts(record),
        false => Vec::new(),
    };
    let lines = [time.clone(), kind.clone(), figure.clone(), of.clone()];
    let named = design::heard([time.clone(), kind.clone()]);
    let heard = design::heard(lines.into_iter().chain(facts.iter().cloned()));
    let surface = theme.surface;
    let line = div()
        .id(call_id(record))
        .flex()
        .items_center()
        .gap(space::MD)
        .py(space::XS)
        .min_h(ladder.hit)
        .border_t_1()
        .border_color(theme.border)
        .aria_label(heard)
        .aria_expanded(open)
        .when(made.is_lit(at), |line| line.bg(surface))
        .map(|line| design::pressed_row(line, ladder));
    let figure = div()
        .flex_none()
        .text_color(if bad { theme.danger } else { theme.foreground })
        .child(figure);
    let line = line.map(|line| match ladder.touch || ladder.narrow {
        true => {
            let under = div()
                .flex()
                .flex_wrap()
                .gap_x(space::SM)
                .child(design::quiet(time, theme))
                .child(figure)
                .child(design::quiet(of, theme));
            let words = div().flex_1().min_w_0().flex().flex_col();
            line.child(words.child(kind).child(under))
        }
        false => line
            .child(design::quiet(time, theme))
            .child(div().flex_1().min_w_0().truncate().child(kind))
            .child(figure)
            .child(design::quiet(of, theme)),
    });
    let line = line.child(design::fold_mark(open, ladder.icon_row).text_color(theme.muted));
    let row = div()
        .id(SharedString::from(format!("{}-row", call_id(record))))
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(made.press(at, 0, line, Role::Button).w_full())
        .children(facts.into_iter().map(|fact| caption(fact, theme)));
    let row = row.when(open, |row| {
        let conversation = design::button(
            SharedString::from(format!("usage-conversation-{}", record.event)),
            say!(open_conversation),
            ladder,
            theme,
            made.click(at, 1),
        )
        .kind(design::Kind::Quiet);
        row.child(div().flex().child(made.button(at, 1, conversation)))
    });
    made.row(at, named, row)
}

fn come_to(at: usize, cx: &Context<Agents>) -> Sensor {
    let seen = cx.listener(move |view: &mut Agents, _: &Bounds<Pixels>, _, cx| {
        view.usage_reached(at, cx);
    });
    sensor(format!("usage-calls-to-{at}"), div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(seen)
}

const CALLS: &str = "usage-calls";

pub(crate) fn calls(
    agent: u64,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let calls = cx.part(CALLS, move |view, _, cx| {
        behind(view, &view.usage(), agent, cx, &theme, &ladder)
    });
    calls.into_any_element()
}

fn behind(
    view: &Agents,
    state: &State,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let shown = state
        .filter
        .as_ref()
        .map_or_else(|| every_call(state), |filter| filter.label.clone());
    let clear = state.filter.as_ref().map(|_| {
        design::button(
            "usage-clear-filter",
            say!(show_every_call),
            ladder,
            theme,
            cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.usage_filter(None, cx)),
        )
        .kind(design::Kind::Quiet)
    });
    let body = panel(CALLS, theme.background, theme).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(space::SM)
            .child(design::section_head(
                "usage-calls-head",
                shown,
                ladder,
                theme,
            ))
            .children(clear),
    );
    let room = div().id("usage-calls-listed");
    let (range, is_read) = (
        Interval::key(state.listed_over()),
        view.are_calls_read(agent),
    );
    let look = (*theme, *ladder);
    body.child(cx.until_read(room, range, is_read, move |view, _, cx| {
        let (theme, ladder) = &look;
        calls_listed(view, agent, cx, theme, ladder)
    }))
}

fn calls_listed(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let usage = view.usage();
    let state = &*usage;
    let body = div().flex().flex_col().gap(space::XS);
    if let Some(status) = waiting(CALLS, &state.calls, cx, theme, ladder) {
        return body.child(status);
    }
    let filter = state.filter.as_ref();
    let Some(calls) = state.listed(agent) else {
        return body;
    };
    let shown: Vec<&UsageRecord> = calls.shown(filter).collect();
    let presses = shown.iter().map(|record| {
        let (event, conversation) = (record.event, record.conversation);
        let fold =
            cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.usage_fold(event, cx));
        let held = Presses::of(call_id(record)).press(fold);
        match state.open.contains(&event) {
            true => held.press(
                cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                    view.enter(Screen::Thread(conversation), cx)
                }),
            ),
            false => held,
        }
    });
    let presses: Vec<Presses> = presses.collect();
    let rows = (!presses.is_empty()).then(|| {
        let list = view.walks(List::Calls, say!(calls), presses, cx);
        let (list, made) = design::partly(list, calls.next.is_some());
        let drawn = state.drawn(calls, made.stands_at()).min(shown.len());
        let rows = shown.iter().enumerate().take(drawn).map(|(at, record)| {
            let open = state.open.contains(&record.event);
            call_row(at, open, record, &made, theme, ladder)
        });
        let mut rows: Vec<_> = rows.collect();
        let from = drawn.saturating_sub(CALLS_AHEAD);
        let last = div()
            .relative()
            .flex()
            .flex_col()
            .when(drawn < shown.len(), |last| last.child(come_to(from, cx)))
            .children(rows.split_off(from));
        list.flex().flex_col().children(rows).child(last)
    });
    let none = match (rows.is_none(), calls.next.is_some()) {
        (true, true) => Some(say!(none_among_these_calls_older)),
        (true, false) => Some(say!(no_calls)),
        _ => None,
    };
    let older = calls.next.as_ref().map(|_| {
        design::button(
            "usage-older",
            say!(older),
            ladder,
            theme,
            cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.usage_older(cx)),
        )
        .kind(design::Kind::Outline)
    });
    let newest = (!state.walked.is_empty()).then(|| {
        design::button(
            "usage-newest",
            say!(newest),
            ladder,
            theme,
            cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.usage_newest(cx)),
        )
        .kind(design::Kind::Quiet)
    });
    body.children(rows)
        .children(none.map(|none| caption(none, theme)))
        .child(div().flex().gap(space::SM).children(newest).children(older))
}
