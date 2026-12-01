//! The screens, the desktop's here and the phone's in `phone/`: both draw with what this module
//! holds (the badges, the folds, a pick, the front-matter editor in `setup`, `timeline`) and never
//! with each other's; their words are `words`'. Colour says something: an agent's tint, a state.
pub(crate) mod accounts;
mod agent;
pub(crate) mod budget;
mod context;
mod create;
mod list;
pub(crate) mod payload;
pub(crate) mod phone;
mod setup;
pub(crate) mod stats;
mod thread;
mod timeline;
pub(crate) mod tokens;

use harness::Thinking;
use view::design::Ladder;
use view::design::{fonts, space, text};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::read::{Card, Roster};
use crate::words::{thinking_short, thinking_words};
use crate::{Agents, Picture, Screen, State};

const LIST: f32 = 400.;

pub(crate) fn docked(view: &Agents) -> bool {
    let opens = matches!(
        view.screen,
        Screen::List | Screen::Budget | Screen::Stats | Screen::Agent(_)
    );
    let keeps = LIST + f32::from(space::BLOCK.to_pixels(px(view.rem))) * 3.;
    let side = f32::from(budget::narrowest(budget::SESSION_WEEKLY_SCOPED, view.rem));
    opens && design::docks(view.width, keeps, side)
}

pub(crate) fn side_width(view: &Agents) -> f32 {
    let block = f32::from(space::BLOCK.to_pixels(px(view.rem)));
    match docked(view) {
        true => view.width - LIST - block * 3.,
        false => view.width - block * 2.,
    }
}

fn split(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let side = match view.screen {
        Screen::Agent(agent) => agent::body(view, agent, cx, theme, ladder),
        Screen::Stats => stats::body(view, cx, theme, ladder),
        _ => budget_or_waiting(view, cx, theme, ladder),
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .gap(space::BLOCK)
        .child(
            div()
                .id("agents-list-pane")
                .w(px(LIST))
                .flex_none()
                .overflow_y_scroll()
                .pr(space::BLOCK)
                .border_r_1()
                .border_color(theme.border)
                .child(list::pane(view, cx, theme, ladder)),
        )
        .child(
            div()
                .id("agents-side")
                .flex_1()
                .min_w_0()
                .overflow_y_scroll()
                .mr(-space::BLOCK)
                .child(side),
        )
        .into_any_element()
}

pub(crate) fn budget_or_waiting(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    budget::strip(view, cx, theme, ladder)
        .map(|strip| strip.into_any_element())
        .or_else(|| waiting("budget", &view.budget, cx, theme, ladder))
        .unwrap_or_else(|| div().into_any_element())
}

pub(crate) fn render(view: &Agents, cx: &mut Context<Agents>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::POINTER;
    let docked = docked(view);
    let screen = match view.screen {
        _ if docked => split(view, cx, &theme, ladder),
        Screen::List | Screen::Budget => list::render(view, cx, &theme, ladder),
        Screen::Stats => div()
            .flex()
            .flex_col()
            .gap(space::BLOCK)
            .child(back("stats-back", "Agents".to_owned(), cx, &theme, ladder))
            .child(stats::body(view, cx, &theme, ladder))
            .into_any_element(),
        Screen::Create => create::render(view, cx, &theme, ladder),
        Screen::Agent(agent) | Screen::Part(agent, _) => {
            agent::render(view, agent, cx, &theme, ladder)
        }
        Screen::Thread(id) | Screen::Usage(id) => thread::render(view, id, cx, &theme, ladder),
        Screen::Accounts => div()
            .flex()
            .flex_col()
            .gap(space::BLOCK)
            .child(back(
                "accounts-back",
                "Agents".to_owned(),
                cx,
                &theme,
                ladder,
            ))
            .child(accounts::section(view, cx, &theme, ladder))
            .into_any_element(),
    };
    let root = div()
        .id("agents")
        .size_full()
        .when(!docked, |root| root.overflow_y_scroll())
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .p(space::BLOCK)
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(text::BODY)
        .children(
            view.notice
                .clone()
                .map(|notice| panel("agents-notice", theme.warning_soft, &theme).child(notice)),
        )
        .children(view.doing.clone().map(|doing| {
            panel("agents-doing", theme.surface, &theme)
                .child(format!("{doing}…"))
                .child(caption("sent · waiting for the block", &theme))
        }))
        .child(screen)
        .children(crate::policies::sheet(view, cx, ladder, &theme));
    agent::over(view, root.into_any_element(), cx, &theme, ladder)
}

pub(crate) fn waiting<T>(
    name: &str,
    slot: &Loadable<T>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    match slot {
        Loadable::Idle | Loadable::Loading(_) => Some(
            design::quiet("Reading…", theme)
                .id(SharedString::from(format!("{name}-loading")))
                .when(ladder.touch, |quiet| quiet.p(space::BLOCK))
                .into_any_element(),
        ),
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.refresh(cx));
            Some(
                design::refused(name, design::sentence(refusal), ladder, theme, retry)
                    .into_any_element(),
            )
        }
        Loadable::Ready(_) | Loadable::Reloading(..) => None,
    }
}

pub(crate) fn back(
    id: &'static str,
    label: String,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let go = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.back(cx));
    let label = format!("‹ {label}");
    design::button(id, label, ladder, theme, go).kind(design::Kind::Quiet)
}

pub(crate) fn panel(id: &'static str, background: Hsla, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(space::XS)
        .p(space::LG)
        .border_1()
        .border_color(theme.border)
        .bg(background)
}

pub(crate) fn caption(words: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(text::CAPTION)
        .text_color(theme.muted)
        .child(words.into())
}

pub(crate) fn agent_face(
    name: &str,
    picture: Picture,
    side: impl Into<view::design::Face>,
    theme: &Theme,
) -> Div {
    design::agent_avatar(name, picture, side, theme)
}

pub(crate) fn fact(label: &'static str, value: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .min_w(px(96.))
        .child(caption(label, theme))
        .child(div().font_weight(FontWeight::MEDIUM).child(value.into()))
}

pub(crate) fn state_badge(
    id: impl Into<ElementId>,
    state: State,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (label, foreground, background) = match state {
        State::Idle => ("Idle", theme.muted, theme.surface_raised),
        State::Working => ("Working", theme.success, theme.success_soft),
        State::Stuck => ("Stuck", theme.warning, theme.warning_soft),
        State::NoNode => ("No node", theme.danger, theme.danger_soft),
        State::Unconfigured => ("Not configured", theme.danger, theme.danger_soft),
    };
    dotted(id, label, foreground, background, ladder)
}

const DOT: Pixels = px(6.);

fn dotted(
    id: impl Into<ElementId>,
    label: &'static str,
    foreground: Hsla,
    background: Hsla,
    ladder: &Ladder,
) -> Stateful<Div> {
    let tag = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(space::XXS)
        .bg(background)
        .text_color(foreground);
    match ladder.touch {
        true => tag
            .h(px(design::height::touch::BADGE as f32))
            .px(space::XS)
            .text_type(ladder.tiny)
            .font_weight(FontWeight::MEDIUM),
        false => tag.px_1().py_0p5().text_type(ladder.caption),
    }
    .child(div().size(DOT).flex_none().rounded_full().bg(foreground))
    .child(label)
}

pub(crate) fn current_badge(
    id: impl Into<ElementId>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    design::badge(id, "Current", ladder, theme.agent, theme.agent_soft)
}

pub(crate) fn bound_badge(
    id: impl Into<ElementId>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    design::badge(id, "Bound", ladder, theme.agent, theme.agent_soft)
}

pub(crate) const BOUND_WORDS: &str = "Bound to a place: it hears only messages from there";

pub(crate) fn closed_badge(
    id: impl Into<ElementId>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    design::badge(id, "Closed", ladder, theme.muted, theme.surface_raised)
}

pub(crate) fn failing_badge(
    id: impl Into<ElementId>,
    failing: Option<&harness::FinalError>,
    closed: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let failing = failing.filter(|_| !closed)?;
    let badge = design::badge(id, "Failing", ladder, theme.danger, theme.surface_raised)
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite)
        .aria_label("Failing")
        .aria_description(crate::words::failing_words(failing));
    Some(badge)
}

pub(crate) fn agent_gone(agent: u64, theme: &Theme, ladder: &Ladder) -> impl IntoElement + use<> {
    design::empty_state(
        "agent-gone",
        "bot-off",
        "Not run by harness",
        format!(
            "Account {agent} has no script that calls harness: its manager took it back, or never handed it over."
        ),
        ladder,
        theme,
    )
}

pub(crate) fn thread_gone(id: u64, theme: &Theme, ladder: &Ladder) -> impl IntoElement + use<> {
    design::empty_state(
        "thread-gone",
        "message-square",
        "No such conversation",
        format!("Harness holds no conversation {id}."),
        ladder,
        theme,
    )
}

pub(crate) fn meter(
    context: harness::Context,
    window: Option<u64>,
    threshold: Option<u64>,
    width: f32,
    theme: &Theme,
) -> Option<Div> {
    let window = window.filter(|window| *window > 0)?;
    let mark = threshold.filter(|at| *at < window).map(|at| {
        div()
            .absolute()
            .top_0()
            .left(px(width * (at as f32 / window as f32)))
            .w(space::HAIR)
            .h_full()
            .bg(theme.warning)
    });
    let full = match context {
        harness::Context::Measured(tokens) => (tokens as f32 / window as f32).min(1.),
        harness::Context::Overflowed => 1.,
    };
    Some(
        div()
            .flex_none()
            .w(px(width))
            .h(px(4.))
            .relative()
            .bg(theme.border)
            .child(div().w(px(width * full)).h_full().bg(theme.foreground))
            .children(mark),
    )
}

pub(crate) fn thinking_choices() -> Vec<Option<Thinking>> {
    std::iter::once(None)
        .chain(Thinking::ALL.iter().copied().map(Some))
        .collect()
}

pub(crate) fn thinking_picker(
    id: &'static str,
    picked: Option<Thinking>,
    ladder: &Ladder,
    theme: &Theme,
    on_pick: impl Fn(Option<Thinking>, &mut view::Window, &mut App) + 'static,
) -> Stateful<Div> {
    let choices = thinking_choices();
    let at = choices.iter().position(|choice| *choice == picked);
    let labels: Vec<(ElementId, SharedString)> = choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            (
                ElementId::Name(format!("{id}-{index}").into()),
                SharedString::from(match ladder.touch {
                    true => thinking_short(*choice),
                    false => thinking_words(*choice),
                }),
            )
        })
        .collect();
    design::segmented(
        id,
        "Thinking",
        ladder,
        theme,
        at,
        labels,
        move |index, window, app| on_pick(choices[index], window, app),
    )
}

pub(crate) fn no_node(
    id: &'static str,
    services: &str,
    serving: usize,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let shown = panel(id, theme.danger_soft, theme);
    let shown = match serving {
        0 => shown
                .child(div().font_weight(FontWeight::MEDIUM).child(format!(
                    "No node holds a ready {services} account. The model is not asked, and the agent stays silent in chat."
                )))
                .child(caption("What a node's owner does:", theme))
                .child(format!(
                    "1. Places model on the node and writes the {services} accounts into its accounts secret."
                ))
                .child(format!(
                    "2. Says in model which {services} accounts the node holds."
                )),
        _ => return None,
    };
    Some(shown)
}

pub(crate) const REVOKED: &str = "agents-revoked";

pub(crate) struct Groups<'a> {
    pub mine: Vec<&'a Card>,
    pub others: Vec<&'a Card>,
    pub revoked: Vec<&'a Card>,
}

pub(crate) fn agent_row_id(card: &Card) -> String {
    format!("agent-{}", card.setup.agent)
}

pub(crate) fn groups(roster: &Roster, me: Option<u64>) -> Groups<'_> {
    let (revoked, standing): (Vec<&Card>, Vec<&Card>) =
        view::keyed(&roster.agents, |card| agent_row_id(card))
            .map(|(_, card)| card)
            .partition(|card| !identity::view::standing_listed(card.setup.standing));
    let (mine, others) = standing
        .into_iter()
        .partition(|card| Some(card.setup.manager) == me);
    Groups {
        mine,
        others,
        revoked,
    }
}

pub(crate) fn opened(view: &Agents, key: &str, starts_open: bool) -> bool {
    starts_open != view.open.contains(key)
}

pub(crate) fn toggler(
    key: String,
    cx: &mut Context<Agents>,
) -> impl Fn(&ClickEvent, &mut view::Window, &mut App) + 'static {
    cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        if !view.open.remove(&key) {
            view.open.insert(key.clone());
        }
        cx.notify();
    })
}

pub(crate) fn fold(
    key: String,
    open: bool,
    label: impl IntoElement,
    caption: Option<String>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let toggle = toggler(key.clone(), cx);
    div()
        .id(SharedString::from(key))
        .flex()
        .items_center()
        .gap(space::SM)
        .min_h(ladder.hit)
        .cursor_pointer()
        .role(Role::Button)
        .aria_expanded(open)
        .focusable()
        .on_click(toggle)
        .map(|row| design::pressed(row, ladder))
        .child(
            div()
                .flex_none()
                .text_type(ladder.caption)
                .text_color(theme.faint)
                .child(if open { "▾" } else { "▸" }),
        )
        .child(label)
        .children(caption.map(|caption| {
            div()
                .min_w_0()
                .truncate()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(caption)
        }))
}

pub(crate) fn pick(
    id: impl Into<ElementId>,
    picked: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::LG)
        .min_h(ladder.row)
        .px(space::LG)
        .border_1()
        .border_color(match picked {
            true => theme.foreground,
            false => theme.border,
        });
    design::pressed(row, ladder)
        .role(Role::Button)
        .aria_toggled(picked.into())
        .focusable()
}

pub(crate) fn copy_chip(
    id: impl Into<ElementId>,
    words: String,
    copied: String,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let theme = *theme;
    let copy =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.copy(copied.clone(), cx));
    div()
        .id(id)
        .flex_none()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .font_family(fonts::FAMILY_MONO)
        .text_type(ladder.caption)
        .text_color(theme.faint)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |style| style.text_color(theme.muted))
        .role(Role::Button)
        .aria_label(format!("Copy {words}"))
        .focusable()
        .on_click(copy)
        .child(words)
}

pub(crate) fn sessions_toggle(
    detail: &crate::read::Detail,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let agent = detail.agent;
    let choices: [(ElementId, SharedString); 2] = [
        ("agent-sessions-open".into(), "Open".into()),
        ("agent-sessions-closed".into(), "Closed".into()),
    ];
    design::segmented(
        "agent-sessions",
        "Conversations shown",
        ladder,
        theme,
        Some(usize::from(detail.closed)),
        choices,
        cx.processor(move |view: &mut Agents, picked: usize, _, cx| {
            view.show_sessions(agent, picked == 1, cx)
        }),
    )
}

pub(crate) fn sessions_more(
    detail: &crate::read::Detail,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    detail.next.as_ref()?;
    let agent = detail.agent;
    let more =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.read_more(agent, cx));
    let button = design::button("agent-sessions-more", "More", ladder, theme, more)
        .kind(design::Kind::Outline);
    Some(div().py(space::SM).child(button))
}
