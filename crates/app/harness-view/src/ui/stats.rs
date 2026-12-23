//! The Stats tab: every agent's usage over a day or a week as figures, token use and cache hit rate
//! per hour, a row per agent that opens its dashboard, in the order of the column pressed, and the
//! conversations failing now. A number that moves while it is watched shows it once.
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use view::design::{Ladder, Moved, Series, Span, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, StyleRefinement};

use super::{caption, waiting};
use crate::stats::{Column, Failing, Reads, Stats};
use crate::tokens::HOUR;
use crate::ui::tokens::{range_choice, short};
use crate::words::{failing_words, place_label};
use crate::{Agents, Screen};
use harness_contract::{AgentUsageStat, UsageStat};

const CELL: f32 = 84.;
const BRUSH: f32 = 6.;
const FIGURE: f32 = 140.;
const ARROW: Rems = rem(11.);

fn percent(part: u64, whole: u64) -> String {
    match whole {
        0 => "–".to_owned(),
        whole => format!("{:.1}%", part as f64 * 100. / whole as f64),
    }
}

fn cache_hit(usage: &harness_contract::Usage) -> (u64, u64) {
    let read_from_cache = usage.cache_read;
    (
        read_from_cache,
        usage.input + read_from_cache + usage.cache_write,
    )
}

fn per_turn(stat: &UsageStat) -> String {
    stat.tokens()
        .checked_div(stat.responses)
        .map_or_else(|| "–".to_owned(), short)
}

fn summed(agents: &[AgentUsageStat]) -> UsageStat {
    let mut total = UsageStat::default();
    for row in agents {
        let (usage, stat) = (&mut total.usage, &row.stat);
        usage.input += stat.usage.input;
        usage.output += stat.usage.output;
        usage.cache_read += stat.usage.cache_read;
        usage.cache_write += stat.usage.cache_write;
        total.responses += stat.responses;
        total.model_failures += stat.model_failures;
        total.summaries += stat.summaries;
    }
    total
}

fn head(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(space::MD)
        .when(!ladder.touch, |head| {
            head.child(design::heading("stats-title", "Stats", 1, theme))
        })
        .child(range_choice(view, ladder, theme, cx))
}

fn figures(stats: &Stats, view: &Agents, theme: &Theme, ladder: &Ladder) -> Div {
    let total = summed(&stats.agents);
    let (hit, read) = cache_hit(&total.usage);
    let failing = stats.failing.len();
    let shown = [
        (
            "tokens",
            "Tokens",
            design::grouped(total.tokens()),
            format!("in {}", view.tokens.range.label()),
        ),
        (
            "cache",
            "Cache hit rate",
            percent(hit, read),
            "read ÷ (read + write + input)".to_owned(),
        ),
        (
            "turns",
            "Turns",
            design::grouped(total.responses),
            format!("{} tokens a turn", per_turn(&total)),
        ),
        (
            "failures",
            "Failures",
            design::grouped(total.model_failures),
            format!("{failing} failing now"),
        ),
        (
            "compactions",
            "Compactions",
            design::grouped(total.summaries),
            "summaries written".to_owned(),
        ),
    ];
    div()
        .flex()
        .flex_wrap()
        .gap(space::LG)
        .children(shown.into_iter().map(|(key, label, value, note)| {
            let id = SharedString::from(format!("stats-figure-{key}"));
            div().flex_1().min_w(px(FIGURE)).child(
                design::figure(id, label, value, ladder, theme)
                    .note(note)
                    .rolls(),
            )
        }))
}

fn hit_rate(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let state = &view.tokens;
    let hours = state.data.ready().filter(|hours| {
        let length = hours.to.saturating_sub(hours.from);
        hours.agent == state.agent && length == state.range.hours() * HOUR
    });
    let Some(hours) = hours else {
        return design::waiting(
            "harness-hit-rate-reading",
            "Reading the cache hit rate",
            theme,
        )
        .into_any_element();
    };
    let title = match state.agent {
        Some(agent) => format!("Cache hit rate per hour · {}", view.agent_name(agent)),
        None => "Cache hit rate per hour".to_owned(),
    };
    let mut by_hour: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    for row in &hours.rows {
        let (hit, read) = cache_hit(&row.usage);
        let summed = by_hour.entry(row.hour).or_default();
        summed.0 += hit;
        summed.1 += read;
    }
    let share = |(hit, read): (u64, u64)| hit as f64 / read.max(1) as f64;
    let points: Vec<(u64, f64)> = by_hour
        .iter()
        .filter(|(_, (_, read))| *read > 0)
        .map(|(hour, summed)| (*hour, share(*summed)))
        .collect();
    if points.is_empty() {
        return design::quiet("No input tokens reported in this range.", theme).into_any_element();
    }
    let (hit, read) = by_hour
        .values()
        .fold((0, 0), |(hit, read), each| (hit + each.0, read + each.1));
    let when = |hour: u64| match state.range.hours() > 24 {
        true => format!("{} {}", design::day(hour), design::clock(hour)),
        false => design::clock(hour),
    };
    let picked = view
        .stats
        .picked
        .and_then(|hour| points.iter().find(|(at, _)| *at == hour).copied());
    let words = |(hour, share): &(u64, f64)| format!("{:.1}% at {}", share * 100., when(*hour));
    let aside = match picked {
        Some(point) => words(&point),
        None => points
            .iter()
            .min_by(|one, other| one.1.total_cmp(&other.1))
            .map_or_else(String::new, |point| format!("lowest {}", words(point))),
    };
    let series = Series {
        points,
        top: 1.,
        step: false,
    };
    let span = Span {
        from: hours.from,
        to: hours.to,
        picked: view.stats.picked,
    };
    let grid = [(0., "0%"), (0.5, "50%"), (1., "100%")]
        .map(|(value, label)| (value, SharedString::from(label)));
    design::chart("stats-cache-chart", title, series, span, ladder, theme)
        .reading(percent(hit, read), aside)
        .tip(picked.as_ref().map(words).unwrap_or_default())
        .grid(grid)
        .plotted(view.stats.plotted)
        .on_bounds(
            cx.listener(|view: &mut Agents, bounds: &Bounds<Pixels>, _, cx| {
                view.stats_plotted(*bounds, cx)
            }),
        )
        .on_pick(
            cx.listener(|view: &mut Agents, picked: &Option<u64>, _, cx| {
                view.stats_picked(*picked, cx)
            }),
        )
        .into_any_element()
}

impl Column {
    fn label(self) -> &'static str {
        match self {
            Column::Agent => "Agent",
            Column::Tokens => "Tokens",
            Column::HitRate => "Hit rate",
            Column::Turns => "Turns",
            Column::PerTurn => "Per turn",
            Column::Failures => "Failures",
            Column::Compactions => "Compactions",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Column::Agent => "agent",
            Column::Tokens => "tokens",
            Column::HitRate => "hit-rate",
            Column::Turns => "turns",
            Column::PerTurn => "per-turn",
            Column::Failures => "failures",
            Column::Compactions => "compactions",
        }
    }

    fn reads(self, stat: &UsageStat) -> Reads {
        let counted = |count: u64| (design::grouped(count), count as f64);
        let shared = |part: u64, whole: u64| part as f64 / whole.max(1) as f64;
        let (words, value) = match self {
            Column::Agent => (String::new(), 0.),
            Column::Tokens => (short(stat.tokens()), stat.tokens() as f64),
            Column::HitRate => {
                let (hit, read) = cache_hit(&stat.usage);
                (percent(hit, read), shared(hit, read))
            }
            Column::Turns => counted(stat.responses),
            Column::PerTurn => (per_turn(stat), shared(stat.tokens(), stat.responses)),
            Column::Failures => counted(stat.model_failures),
            Column::Compactions => counted(stat.summaries),
        };
        Reads { words, value }
    }
}

fn numbers(ladder: &Ladder) -> &'static [Column] {
    match ladder.touch {
        true => &[Column::Tokens, Column::HitRate, Column::Failures],
        false => &[
            Column::Tokens,
            Column::HitRate,
            Column::Turns,
            Column::PerTurn,
            Column::Failures,
            Column::Compactions,
        ],
    }
}

fn ordered<'a>(stats: &'a Stats, view: &Agents) -> Vec<&'a AgentUsageStat> {
    let mut agents: Vec<&AgentUsageStat> = stats.agents.iter().collect();
    match view.stats.order.by {
        Column::Agent => {
            agents.sort_by_cached_key(|row| view.agent_name(row.agent).to_lowercase());
        }
        by => {
            let value = |row: &AgentUsageStat| by.reads(&row.stat).value;
            agents.sort_by(|one, other| value(other).total_cmp(&value(one)));
        }
    }
    if view.stats.order.reversed {
        agents.reverse();
    }
    agents
}

fn table_head(
    column: Column,
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
) -> Stateful<Div> {
    let order = view.stats.order;
    let is_picked = order.by == column;
    let glyph = match order.reversed {
        false => "arrow-down",
        true => "arrow-up",
    };
    let label = column.label();
    let ascends = order.reversed != (column == Column::Agent);
    let spoken = match (is_picked, ascends) {
        (false, _) => format!("Order by {label}"),
        (true, true) => format!("Ordered by {label}, ascending"),
        (true, false) => format!("Ordered by {label}, descending"),
    };
    let head = div()
        .id(SharedString::from(format!("stats-by-{}", column.key())))
        .role(Role::Button)
        .aria_label(spoken)
        .focusable()
        .cursor_pointer()
        .on_click(
            cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.stats_ordered(column, cx)
            }),
        )
        .h_full()
        .flex()
        .items_center()
        .gap(space::XS)
        .when(is_picked, |head| head.text_color(theme.foreground))
        .child(label)
        .children(is_picked.then(|| design::icon(glyph, ARROW)));
    match column {
        Column::Agent => head.flex_1().min_w_0(),
        _ => head.w(px(CELL)).flex_none().flex_row_reverse(),
    }
}

/// Where a cell's number went since it was last drawn, and how many times it has gone anywhere.
#[derive(Clone, Copy)]
struct Went {
    up: bool,
    times: u64,
}

fn went(now: &Reads, moved: Option<&Moved<Reads>>) -> Option<Went> {
    let moved = moved?;
    let up = match now.value.partial_cmp(&moved.from.value)? {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => return None,
    };
    Some(Went {
        up,
        times: moved.times,
    })
}

fn cell(column: Column, words: String, tone: Hsla, went: Option<Went>, theme: &Theme) -> Div {
    let plate = div()
        .absolute()
        .top(px(2.))
        .bottom(px(2.))
        .left(px(-BRUSH))
        .right(px(-BRUSH))
        .px(px(BRUSH))
        .flex()
        .items_center()
        .justify_end()
        .child(div().min_w_0().truncate().child(words));
    let plate = match went {
        None => plate.text_color(tone).into_any_element(),
        Some(Went { up, times }) => {
            let brush = match up == (column != Column::Failures) {
                true => theme.success,
                false => theme.danger,
            };
            let glyph = match up {
                true => "arrow-up",
                false => "arrow-down",
            };
            let seen = StyleRefinement {
                opacity: Some(1.),
                ..Default::default()
            };
            let arrow = div()
                .id("went")
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(2.))
                .flex()
                .items_center()
                .opacity(0.)
                .motion(design::clears_from(seen, design::LIT))
                .child(design::icon(glyph, ARROW).text_color(brush));
            let id = (column.key(), times);
            design::lit(plate.child(arrow), id, brush, tone, design::LIT).into_any_element()
        }
    };
    div()
        .relative()
        .w(px(CELL))
        .h_full()
        .flex_none()
        .child(plate)
}

/// What every row of the table is drawn from beside its own usage.
struct Table<'a> {
    span: u64,
    total: u64,
    moves: HashMap<(u64, u64, Column), Moved<Reads>>,
    view: &'a Agents,
    theme: &'a Theme,
    ladder: &'a Ladder,
}

fn agent_row(row: &AgentUsageStat, table: &Table, cx: &mut Context<Agents>) -> Stateful<Div> {
    let (stat, agent) = (&row.stat, row.agent);
    let (view, theme, ladder) = (table.view, table.theme, table.ladder);
    let name = view.agent_name(agent);
    let cells = numbers(ladder).iter().map(|column| {
        let reads = column.reads(stat);
        let went = went(&reads, table.moves.get(&(table.span, agent, *column)));
        let share = stat.tokens() as f64 * 100. / table.total.max(1) as f64;
        let (words, tone) = match column {
            Column::Tokens => (format!("{} · {share:.0}%", reads.words), theme.foreground),
            Column::Failures if stat.model_failures > 0 => (reads.words, theme.danger),
            _ => (reads.words, theme.foreground),
        };
        cell(*column, words, tone, went, theme)
    });
    div()
        .id(SharedString::from(format!("stats-agent-{agent}")))
        .flex()
        .items_center()
        .gap(space::MD)
        .h(ladder.row)
        .text_type(ladder.secondary)
        .role(Role::Button)
        .aria_label(format!("{name}'s usage, by conversation"))
        .focusable()
        .cursor_pointer()
        .motion(design::reorders())
        .on_click(
            cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.stats_open(agent, cx)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
        .children(cells)
        .child(div().flex_none().text_color(theme.muted).child("›"))
}

fn by_agent(
    stats: &Stats,
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let section = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(design::row_title("By agent", ladder, theme))
        .child(caption("Open one for its conversations.", theme));
    if stats.agents.is_empty() {
        return section.child(design::quiet("No agent used a model in this range.", theme));
    }
    let span = stats.span();
    let shown = stats.agents.iter().flat_map(|row| {
        let reads = |column: &Column| ((span, row.agent, *column), column.reads(&row.stat));
        numbers(ladder).iter().map(reads)
    });
    let table = Table {
        span,
        total: stats.agents.iter().map(|row| row.stat.tokens()).sum(),
        moves: view.stats.moves.of(shown, cx),
        view,
        theme,
        ladder,
    };
    let columns = [Column::Agent].iter().chain(numbers(ladder));
    let heads: Vec<_> = columns
        .map(|column| table_head(*column, view, cx, theme))
        .collect();
    let header = div()
        .flex()
        .items_center()
        .gap(space::MD)
        .h(ladder.row)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .children(heads)
        .child(div().flex_none().invisible().child("›"));
    let rows: Vec<_> = ordered(stats, view)
        .into_iter()
        .map(|row| agent_row(row, &table, cx))
        .collect();
    section.child(header).children(rows)
}

fn failing_row(
    failing: &Failing,
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let thread = failing.error.thread;
    let roster = view.roster.ready();
    let place = match &failing.channel {
        Some(channel) => place_label(failing.agent, &format!("chat/{channel}"), roster),
        None => "its agent's inbox".to_owned(),
    };
    let title = format!(
        "{} · conversation {thread} · {place}",
        view.agent_name(failing.agent)
    );
    div()
        .id(SharedString::from(format!("stats-failing-{thread}")))
        .flex()
        .items_center()
        .gap(space::SM)
        .py(space::XS)
        .role(Role::Button)
        .aria_label(title.clone())
        .focusable()
        .cursor_pointer()
        .on_click(
            cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.go(Screen::Thread(thread), cx)
            }),
        )
        .child(
            div()
                .flex_none()
                .size(px(6.))
                .rounded_full()
                .bg(theme.danger),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(
                    div()
                        .truncate()
                        .text_type(ladder.secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                )
                .child(caption(failing_words(&failing.error), theme).truncate()),
        )
        .child(div().flex_none().text_color(theme.muted).child("›"))
}

fn failing_now(
    stats: &Stats,
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let title = format!("Failing now · {}", stats.failing.len());
    let section = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(design::row_title(title, ladder, theme));
    if stats.failing.is_empty() {
        return section.child(design::quiet(
            "Every conversation's last model ask was answered.",
            theme,
        ));
    }
    section.children(
        stats
            .failing
            .iter()
            .map(|failing| failing_row(failing, view, cx, theme, ladder)),
    )
}

pub(crate) fn body(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let shown = div()
        .id("stats")
        .flex()
        .flex_col()
        .gap(space::XL)
        .child(head(view, cx, theme, ladder));
    if let Some(waiting) = waiting("stats", &view.stats.data, cx, theme, ladder) {
        return shown.child(waiting).into_any_element();
    }
    let Some(stats) = view.stats.data.ready() else {
        return shown.into_any_element();
    };
    let filling = (!stats.complete).then(|| {
        caption(
            "Harness is still adding the usage recorded before its stats began, so older hours count short.",
            theme,
        )
    });
    shown
        .children(filling)
        .child(figures(stats, view, theme, ladder))
        .child(super::tokens::render(view, cx, theme, ladder))
        .child(hit_rate(view, cx, theme, ladder))
        .child(by_agent(stats, view, cx, theme, ladder))
        .child(failing_now(stats, view, cx, theme, ladder))
        .into_any_element()
}
