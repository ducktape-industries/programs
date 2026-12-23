//! Token use on the Agents view: reported tokens per hour stacked by agent or by model, or one
//! agent's by conversation, and below the chart each one's share of the range.
use std::collections::BTreeMap;
use view::design::{Ladder, Series, Span, Stacks, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Agents;
use crate::tokens::{By, HOUR, Range, Row};

const LAYERS: usize = 5;

pub(crate) fn short(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => format!("{:.1}k", tokens as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", tokens as f64 / 1e6),
        _ => format!("{:.1}B", tokens as f64 / 1e9),
    }
}

fn name(view: &Agents, agent: u64) -> String {
    view.roster
        .ready()
        .map_or_else(|| format!("account {agent}"), |roster| roster.name(agent))
}

const CHART: &str = "tokens-chart";
const CHART_TITLE: &str = "Tokens per hour";

struct Group {
    key: String,
    label: String,
    agent: Option<u64>,
    tokens: u64,
}

fn group_of(view: &Agents, row: &Row) -> Group {
    let (key, label, agent) = match (row.conversation, view.tokens.by, &row.model) {
        (Some(conversation), _, _) => (
            conversation.to_string(),
            format!("Conversation {conversation}"),
            None,
        ),
        (None, By::Agent, _) => (
            row.agent.to_string(),
            name(view, row.agent),
            Some(row.agent),
        ),
        (None, By::Model, Some((model, provider))) => {
            let named = match model.is_empty() {
                true => "Unnamed model".to_owned(),
                false => model.clone(),
            };
            let label = match provider {
                Some(provider) => format!("{provider} · {named}"),
                None => named,
            };
            (model.clone(), label, None)
        }
        (None, By::Model, None) => (String::new(), "Unnamed model".to_owned(), None),
    };
    Group {
        key,
        label,
        agent,
        tokens: row.tokens,
    }
}

fn when(range: Range, time: u64) -> String {
    match range {
        Range::Week => format!("{} {}", design::day(time), design::clock(time)),
        Range::Day => design::clock(time),
    }
}

pub(crate) fn render(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let state = &view.tokens;
    let title = match state.agent {
        Some(agent) => format!("Token use · {}", name(view, agent)),
        None => "Token use".to_owned(),
    };
    let mut controls = div().flex().flex_wrap().items_center().gap(space::SM);
    controls = match state.agent {
        Some(_) => {
            let all =
                cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.tokens_of(None, cx));
            controls.child(design::button("tokens-all", "All agents", ladder, theme, all).small())
        }
        None => controls.child(by_choice(view, ladder, theme, cx)),
    };
    let block = div().id("tokens").flex().flex_col().gap(space::SM).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(space::MD)
            .child(design::row_title(title, ladder, theme).flex_none())
            .child(controls),
    );
    let hours = state.data.ready().filter(|hours| {
        let length = hours.to.saturating_sub(hours.from);
        hours.agent == state.agent && length == state.range.hours() * HOUR
    });
    let Some(hours) = hours else {
        let said = match state.data.failed() {
            Some(error) => {
                let words = format!("Token use not read: {}", error.message);
                design::quiet(words, theme).into_any_element()
            }
            None => {
                let reads = "Reading token use";
                design::chart_to_come(CHART, CHART_TITLE, reads, ladder, theme).into_any_element()
            }
        };
        return block.child(said).into_any_element();
    };
    let mut totals: BTreeMap<String, Group> = BTreeMap::new();
    for row in &hours.rows {
        let group = group_of(view, row);
        totals
            .entry(group.key.clone())
            .and_modify(|total| total.tokens += group.tokens)
            .or_insert(group);
    }
    let mut ranked: Vec<Group> = totals.into_values().collect();
    ranked.sort_by_key(|group| std::cmp::Reverse(group.tokens));
    let total: u64 = ranked.iter().map(|group| group.tokens).sum();
    if total == 0 {
        return block
            .child(design::quiet("No tokens reported in this range.", theme))
            .into_any_element();
    }
    let others = ranked.len() > LAYERS + 1;
    let shown = if others { LAYERS } else { ranked.len() };
    let layers = shown + usize::from(others);
    let layer_of = |key: &str| {
        ranked
            .iter()
            .take(shown)
            .position(|group| group.key == key)
            .unwrap_or(shown)
    };
    let mut columns: BTreeMap<u64, Vec<f64>> = (0..state.range.hours())
        .map(|index| (hours.from + index * HOUR, vec![0.; layers]))
        .collect();
    for row in &hours.rows {
        let key = group_of(view, row).key;
        if let Some(column) = columns.get_mut(&row.hour) {
            column[layer_of(&key)] += row.tokens as f64;
        }
    }
    let sums: Vec<(u64, f64)> = columns
        .iter()
        .map(|(hour, layers)| (*hour, layers.iter().sum()))
        .collect();
    let top = sums.iter().map(|(_, sum)| *sum).fold(1., f64::max);
    let picked = state
        .picked
        .and_then(|hour| sums.iter().find(|(start, _)| *start == hour));
    let tip = picked.map_or_else(String::new, |(hour, sum)| {
        format!("{} at {}", short(*sum as u64), when(state.range, *hour))
    });
    let aside = match picked {
        Some((hour, sum)) => format!("{} at {}", short(*sum as u64), when(state.range, *hour)),
        None => sums
            .iter()
            .max_by(|one, other| one.1.total_cmp(&other.1))
            .map_or_else(String::new, |(hour, sum)| {
                format!(
                    "peak {} at {}",
                    short(*sum as u64),
                    when(state.range, *hour)
                )
            }),
    };
    let grid = [0., top / 2., top].map(|value| (value, SharedString::from(short(value as u64))));
    let stacks = Stacks {
        columns: columns.into_iter().collect(),
        width: HOUR,
        top,
    };
    let span = Span {
        from: hours.from,
        to: hours.to,
        picked: state.picked,
    };
    let chart = design::chart(CHART, CHART_TITLE, Series::default(), span, ladder, theme)
        .stacked(stacks)
        .reading(
            format!("{} in {}", short(total), state.range.label()),
            aside,
        )
        .tip(tip)
        .grid(grid)
        .plotted(state.plotted)
        .on_bounds(
            cx.listener(|view: &mut Agents, bounds: &Bounds<Pixels>, _, cx| {
                view.tokens_plotted(*bounds, cx)
            }),
        )
        .on_pick(
            cx.listener(|view: &mut Agents, picked: &Option<u64>, _, cx| {
                view.tokens_picked(*picked, cx)
            }),
        );
    let mut legend = div().flex().flex_col().gap(space::XS);
    for (layer, group) in ranked.iter().take(shown).enumerate() {
        legend = legend.child(entry(
            &group.key,
            &group.label,
            group.tokens,
            total,
            layer,
            group.agent.filter(|_| state.agent.is_none()),
            ladder,
            theme,
            cx,
        ));
    }
    if others {
        let rest: u64 = ranked.iter().skip(shown).map(|group| group.tokens).sum();
        let label = format!("{} others", ranked.len() - shown);
        legend = legend.child(entry(
            "others", &label, rest, total, shown, None, ladder, theme, cx,
        ));
    }
    block
        .child(chart)
        .child(legend)
        .child(design::row_caption(
            "Reported model tokens (input, output, cache read and written), summed per hour.",
            ladder,
            theme,
        ))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn entry(
    key: &str,
    label: &str,
    tokens: u64,
    total: u64,
    layer: usize,
    opens: Option<u64>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Agents>,
) -> Stateful<Div> {
    let share = tokens as f64 * 100. / total.max(1) as f64;
    let row = div()
        .id(SharedString::from(format!("tokens-{key}")))
        .flex()
        .items_center()
        .gap(space::SM)
        .h(ladder.row)
        .text_type(ladder.secondary)
        .child(
            div()
                .flex_none()
                .size(design::rem(10.))
                .rounded_sm()
                .bg(design::shade(theme, layer)),
        )
        .child(div().flex_1().min_w_0().truncate().child(label.to_owned()))
        .child(
            div()
                .flex_none()
                .text_color(theme.muted)
                .child(format!("{} · {share:.0}%", short(tokens))),
        );
    match opens {
        Some(agent) => row
            .role(Role::Button)
            .aria_label(format!("Token use of {label}"))
            .focusable()
            .cursor_pointer()
            .on_click(
                cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                    view.tokens_of(Some(agent), cx)
                }),
            ),
        None => row,
    }
}

fn by_choice(
    view: &Agents,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Agents>,
) -> Stateful<Div> {
    let choices = By::ALL.map(|by| {
        (
            ElementId::from(SharedString::from(format!("tokens-by-{}", by.key()))),
            SharedString::from(by.label()),
        )
    });
    let picked = By::ALL.iter().position(|by| *by == view.tokens.by);
    let entity = cx.entity().downgrade();
    design::segmented(
        "tokens-by",
        "Token use split",
        ladder,
        theme,
        picked,
        choices,
        move |index, _, cx| {
            let by = By::ALL[index.min(By::ALL.len() - 1)];
            let _ = entity.update(cx, |view, cx| view.tokens_by(by, cx));
        },
    )
}

pub(crate) fn range_choice(
    view: &Agents,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Agents>,
) -> Stateful<Div> {
    let choices = Range::ALL.map(|range| {
        (
            ElementId::from(SharedString::from(format!("tokens-{}", range.key()))),
            SharedString::from(range.label()),
        )
    });
    let picked = Range::ALL
        .iter()
        .position(|range| *range == view.tokens.range);
    let entity = cx.entity().downgrade();
    design::segmented(
        "tokens-range",
        "Stats shown",
        ladder,
        theme,
        picked,
        choices,
        move |index, _, cx| {
            let range = Range::ALL[index.min(Range::ALL.len() - 1)];
            let _ = entity.update(cx, |view, cx| view.tokens_range(range, cx));
        },
    )
}
