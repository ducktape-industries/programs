//! The Stats tab: every agent's usage over a day or a week as figures, token use and cache hit rate
//! per hour, a row per agent that opens its dashboard, and the conversations failing now.
use std::collections::BTreeMap;
use view::design::{Ladder, Series, Span, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::{caption, waiting};
use crate::stats::{Failing, Stats};
use crate::tokens::HOUR;
use crate::ui::tokens::{range_choice, short};
use crate::words::{failing_words, place_label};
use crate::{Agents, Screen};
use harness_contract::{AgentUsageStat, UsageStat};

const CELL: f32 = 84.;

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
            short(total.tokens()),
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
            div()
                .flex_1()
                .min_w(px(120.))
                .child(design::figure(id, label, value, ladder, theme).note(note))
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

fn cell(words: impl Into<SharedString>) -> Div {
    div().w(px(CELL)).flex_none().truncate().child(words.into())
}

fn columns(ladder: &Ladder) -> &'static [&'static str] {
    match ladder.touch {
        true => &["Tokens", "Hit rate", "Failures"],
        false => &[
            "Tokens",
            "Hit rate",
            "Turns",
            "Per turn",
            "Failures",
            "Compactions",
        ],
    }
}

fn agent_row(
    row: &AgentUsageStat,
    total: u64,
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let stat = &row.stat;
    let (hit, read) = cache_hit(&stat.usage);
    let name = view.agent_name(row.agent);
    let share = stat.tokens() as f64 * 100. / total.max(1) as f64;
    let tokens = format!("{} · {share:.0}%", short(stat.tokens()));
    let mut cells = vec![cell(tokens), cell(percent(hit, read))];
    if !ladder.touch {
        cells.push(cell(design::grouped(stat.responses)));
        cells.push(cell(per_turn(stat)));
    }
    let failures = cell(design::grouped(stat.model_failures))
        .when(stat.model_failures > 0, |failures| {
            failures.text_color(theme.danger)
        });
    cells.push(failures);
    if !ladder.touch {
        cells.push(cell(design::grouped(stat.summaries)));
    }
    let agent = row.agent;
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
    let mut agents: Vec<&AgentUsageStat> = stats.agents.iter().collect();
    agents.sort_by_key(|row| std::cmp::Reverse(row.stat.tokens()));
    let total = agents.iter().map(|row| row.stat.tokens()).sum();
    let header = div()
        .flex()
        .items_center()
        .gap(space::MD)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(div().flex_1().min_w_0().child("Agent"))
        .children(columns(ladder).iter().map(|label| cell(*label)))
        .child(div().flex_none().invisible().child("›"));
    let section = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(design::row_title("By agent", ladder, theme))
        .child(caption("Open one for its conversations.", theme));
    if agents.is_empty() {
        return section.child(design::quiet("No agent used a model in this range.", theme));
    }
    section.child(header).children(
        agents
            .into_iter()
            .map(|row| agent_row(row, total, view, cx, theme, ladder)),
    )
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
