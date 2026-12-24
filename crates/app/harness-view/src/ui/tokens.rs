//! Token use on the Agents view: reported tokens per hour stacked by agent or by model, or one
//! agent's by conversation, and below the chart each one's share of the range.
use view::design::{Ladder, Series, Span, Stacks, space};
use view::prelude::*;
use view::{Div, Memo, Stateful};

use crate::Agents;
use crate::tokens::{By, HOUR, Range, State, Whose};

pub(crate) fn short(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => format!("{:.1}k", tokens as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", tokens as f64 / 1e6),
        _ => format!("{:.1}B", tokens as f64 / 1e9),
    }
}

const TOKENS: &str = "tokens";
const CHART: &str = "tokens-chart";
const CHART_TITLE: &str = "Tokens per hour";

fn label(view: &Agents, whose: &Whose) -> String {
    match whose {
        Whose::Conversation(conversation) => format!("Conversation {conversation}"),
        Whose::Agent(agent) => view.agent_name(*agent),
        Whose::Model { model, provider } => {
            let named = match model.is_empty() {
                true => "Unnamed model",
                false => model.as_str(),
            };
            match provider {
                Some(provider) => format!("{provider} · {named}"),
                None => named.to_owned(),
            }
        }
    }
}

fn when(range: Range, time: u64) -> String {
    match range {
        Range::Week => format!("{} {}", design::day(time), design::clock(time)),
        Range::Day => design::clock(time),
    }
}

pub(crate) fn render(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(TOKENS, move |view, _, cx| {
        used(view, &view.tokens(), cx, &theme, &ladder)
    })
}

fn used(
    view: &Agents,
    state: &State,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let title = match state.agent {
        Some(agent) => format!("Token use · {}", view.agent_name(agent)),
        None => "Token use".to_owned(),
    };
    let mut controls = div().flex().flex_wrap().items_center().gap(space::SM);
    controls = match state.agent {
        Some(_) => {
            let all =
                cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.tokens_of(None, cx));
            controls.child(design::button("tokens-all", "All agents", ladder, theme, all).small())
        }
        None => controls.child(by_choice(state.by, ladder, theme, cx)),
    };
    let block = div().id(TOKENS).flex().flex_col().gap(space::SM).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(space::MD)
            .child(design::row_title(title, ladder, theme).flex_none())
            .child(controls),
    );
    let Some((hours, split)) = state.shown() else {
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
        return block.child(said);
    };
    if split.total == 0 {
        return block.child(design::quiet("No tokens reported in this range.", theme));
    }
    let (sums, top, total) = (&split.sums, split.top, split.total);
    let picked = state
        .used
        .hour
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
        columns: split.columns.clone(),
        width: HOUR,
        top,
    };
    let span = Span {
        from: hours.from,
        to: hours.to,
        picked: state.used.hour,
    };
    let chart = design::chart(CHART, CHART_TITLE, Series::default(), span, ladder, theme)
        .stacked(stacks)
        .reading(
            format!("{} in {}", short(total), state.range.label()),
            aside,
        )
        .tip(tip)
        .grid(grid)
        .plotted(state.used.plotted)
        .on_bounds(
            cx.listener(|view: &mut Agents, bounds: &Bounds<Pixels>, _, cx| {
                view.tokens_plotted(|tokens| &mut tokens.used, *bounds, cx)
            }),
        )
        .on_pick(
            cx.listener(|view: &mut Agents, picked: &Option<u64>, _, cx| {
                view.tokens_pointed(|tokens| &mut tokens.used, *picked, cx)
            }),
        );
    let mut legend = div().flex().flex_col().gap(space::XS);
    for (layer, (whose, tokens)) in split.ranked.iter().enumerate() {
        let opens = match whose {
            Whose::Agent(agent) if state.agent.is_none() => Some(*agent),
            _ => None,
        };
        let (key, label) = (whose.key(), label(view, whose));
        let share = (*tokens, total);
        legend = legend.child(entry(&key, &label, share, layer, opens, ladder, theme, cx));
    }
    if let Some((count, tokens)) = split.others {
        let (label, layer) = (format!("{count} others"), split.ranked.len());
        let share = (tokens, total);
        legend = legend.child(entry(
            "others", &label, share, layer, None, ladder, theme, cx,
        ));
    }
    block.child(chart).child(legend).child(design::row_caption(
        "Reported model tokens (input, output, cache read and written), summed per hour.",
        ladder,
        theme,
    ))
}

#[allow(clippy::too_many_arguments)]
fn entry(
    key: &str,
    label: &str,
    (tokens, total): (u64, u64),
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
        Some(agent) => design::pressed_row(row, ladder)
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

fn by_choice(by: By, ladder: &Ladder, theme: &Theme, cx: &mut Context<Agents>) -> Stateful<Div> {
    let choices = By::ALL.map(|by| {
        (
            ElementId::from(SharedString::from(format!("tokens-by-{}", by.key()))),
            SharedString::from(by.label()),
        )
    });
    let picked = By::ALL.iter().position(|each| *each == by);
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
    range: Range,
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
    let picked = Range::ALL.iter().position(|each| *each == range);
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
