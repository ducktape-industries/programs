//! The model budget atop the agents: one row per account model holds, grouped by its provider, with
//! its state, its calls in flight, the usage windows its provider last answered, when that was read
//! and how many calls it answered and was limited on.
use harness::{BudgetFact, PlacedTurn};
use model::UsageWindow;
use view::design::{Ladder, space, text};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::caption;
use crate::Agents;
use crate::read::{Account, Budgeted};
use crate::words::{
    BUDGET_ORDER, budget_calls, budget_counts, budget_percent, budget_provider, budget_read,
    budget_resets, budget_swapped, budget_turns, budget_via, budget_window_label,
};

const PLACE: f32 = 24.;
const NAME: f32 = 200.;
const STATE: f32 = 96.;
const BAR: f32 = 240.;
const BAR_AT_LEAST: f32 = 120.;
const WHOLE: u64 = 1_000_000;
pub(crate) const SESSION_WEEKLY_SCOPED: f32 = 3.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Calm,
    Amber,
    Red,
}

pub(crate) fn level(used: u64) -> Level {
    match used {
        950_000.. => Level::Red,
        800_000.. => Level::Amber,
        _ => Level::Calm,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccountState {
    Ready,
    Limited,
    Spent,
    Waiting,
    Lapsed,
    Failed,
}

pub(crate) fn ended(window: &UsageWindow, now: u64) -> bool {
    window.reset != 0 && now >= window.reset
}

pub(crate) fn shown_used(window: &UsageWindow, now: u64) -> u64 {
    match ended(window, now) {
        true => 0,
        false => window.used,
    }
}

pub(crate) fn spent(row: &Account, now: u64) -> bool {
    let full = |window: &UsageWindow| !ended(window, now) && window.used >= WHOLE;
    row.windows().iter().any(full)
}

pub(crate) fn limited(row: &Account, now: u64) -> bool {
    row.held.limited.is_some_and(|until| until > now)
}

fn taken_first(state: AccountState) -> u8 {
    match state {
        AccountState::Ready => 0,
        AccountState::Limited => 1,
        AccountState::Spent => 2,
        AccountState::Waiting => 3,
        AccountState::Lapsed => 4,
        AccountState::Failed => 5,
    }
}

pub(crate) fn in_order(members: &mut [&Account], now: u64) {
    members.sort_by_key(|row| (taken_first(account_state(row, now)), row.name().to_owned()));
}

pub(crate) fn account_state(row: &Account, now: u64) -> AccountState {
    match (&row.held.account.state, limited(row, now), spent(row, now)) {
        (model::State::Waiting, _, _) => AccountState::Waiting,
        (model::State::Lapsed(_), _, _) => AccountState::Lapsed,
        (model::State::Failed(_), _, _) => AccountState::Failed,
        (_, true, _) => AccountState::Limited,
        (_, false, true) => AccountState::Spent,
        (model::State::Ready, false, false) => AccountState::Ready,
    }
}

pub(crate) fn near_limit(row: &Account, now: u64) -> bool {
    let near = |window: &UsageWindow| level(shown_used(window, now)) == Level::Red;
    !spent(row, now) && row.windows().iter().any(near)
}

pub(crate) fn fact<'a>(facts: &'a [BudgetFact], row: &Account) -> Option<&'a BudgetFact> {
    let mut found = facts.iter();
    found.find(|fact| fact.service == row.service() && fact.account == row.name())
}

pub(crate) type Group<'a> = (String, Vec<&'a Account>);

pub(crate) fn grouped(rows: &[Account]) -> Vec<Group<'_>> {
    let mut groups: Vec<Group> = Vec::new();
    for row in rows {
        match groups.iter_mut().find(|(held, _)| held == row.service()) {
            Some((_, members)) => members.push(row),
            None => groups.push((row.service().to_owned(), vec![row])),
        }
    }
    groups.sort_by(|a, b| a.0.cmp(&b.0));
    groups
}

pub(crate) fn unpinned<'a>(placed: &'a [PlacedTurn], provider: &str) -> Vec<&'a PlacedTurn> {
    let floating =
        |turn: &&PlacedTurn| turn.service.as_deref() == Some(provider) && turn.account.is_none();
    placed.iter().filter(floating).collect()
}

pub(crate) fn placed_on<'a>(placed: &'a [PlacedTurn], row: &Account) -> Vec<&'a PlacedTurn> {
    let on = |turn: &&PlacedTurn| {
        let service = turn.service.as_deref() == Some(row.service());
        service && turn.account.as_deref() == Some(row.name())
    };
    placed.iter().filter(on).collect()
}

pub(crate) fn strip(view: &Agents, theme: &Theme, ladder: &Ladder) -> Option<Stateful<Div>> {
    let read = view.budget.ready()?;
    let report = &read.report.budget;
    let roster = view.roster.ready();
    let now = roster.map_or(report.time, |roster| roster.now.max(report.time));
    let rows = &read.accounts;
    let strip = div()
        .id("budget")
        .flex()
        .flex_col()
        .gap(space::SM)
        .when(ladder.touch, |strip| strip.p(space::BLOCK))
        .child(caption(budget_calls(report, rows.len()), theme));
    let none = "Model holds no account yet.";
    Some(match rows.is_empty() {
        true => strip.child(caption(none, theme)),
        false => strip.children(groups(rows, read, now, view, theme, ladder)),
    })
}

fn across(bar: f32, windows: f32, rem: f32) -> Pixels {
    let gap = space::LG.to_pixels(px(rem));
    let bars = px(bar) * windows + gap * (windows - 1.);
    px(PLACE + NAME + STATE) + gap * 3. + bars
}

pub(crate) fn full(windows: f32, rem: f32) -> Pixels {
    across(BAR, windows, rem)
}

pub(crate) fn narrowest(windows: f32, rem: f32) -> Pixels {
    across(BAR_AT_LEAST, windows, rem)
}

fn widest(rows: &[Account], rem: f32) -> Pixels {
    let windows = rows.iter().map(|row| row.windows().len()).max();
    full(windows.unwrap_or(1).max(1) as f32, rem)
}

fn groups(
    rows: &[Account],
    read: &Budgeted,
    now: u64,
    view: &Agents,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<Div> {
    let roster = view.roster.ready();
    let naming = |agent: u64| match roster {
        Some(roster) => roster.name(agent),
        None => format!("account {agent}"),
    };
    let name: &dyn Fn(u64) -> String = &naming;
    let facts = &read.report.facts;
    let widest = widest(rows, view.rem);
    let shown = grouped(rows).into_iter().map(|(provider, mut members)| {
        in_order(&mut members, now);
        let floating = unpinned(&read.placed, &provider);
        let head = div()
            .id(SharedString::from(format!("budget-provider-{provider}")))
            .flex()
            .items_baseline()
            .gap(space::SM)
            .pt(space::XS)
            .role(Role::Heading)
            .aria_level(3)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(budget_provider(&provider)),
            )
            .child(caption(members.len().to_string(), theme));
        let away = budget_turns(&floating, "unpinned", name).map(|words| caption(words, theme));
        let lines = members.into_iter().enumerate().map(|(above, row)| {
            let shown = Shown {
                fact: fact(facts, row),
                state: account_state(row, now),
                near: near_limit(row, now),
                turns: budget_turns(&placed_on(&read.placed, row), "in flight", name),
                place: above + 1,
            };
            account(row, shown, now, theme, ladder)
        });
        let group = div()
            .flex()
            .flex_col()
            .when(!ladder.touch, |group| group.w_full().max_w(widest));
        group
            .child(head)
            .child(caption(BUDGET_ORDER, theme))
            .children(away)
            .child(
                div()
                    .mt(space::XS)
                    .flex()
                    .flex_col()
                    .border_t_1()
                    .border_color(theme.border)
                    .children(lines),
            )
    });
    shown.collect()
}

struct Shown<'a> {
    fact: Option<&'a BudgetFact>,
    state: AccountState,
    near: bool,
    turns: Option<String>,
    place: usize,
}

fn account(row: &Account, shown: Shown, now: u64, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let key = format!("budget-{}", row.name());
    let who = div()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(row.name().to_owned()),
        )
        .child(caption(budget_via(row, shown.fact), theme).truncate())
        .children(
            shown
                .fact
                .and_then(|fact| budget_swapped(fact, now))
                .map(|words| caption(words, theme).text_color(theme.warning).truncate()),
        )
        .child(caption(budget_read(row, now), theme).truncate())
        .child(caption(budget_counts(row), theme).truncate())
        .children(
            shown
                .turns
                .map(|words| caption(words, theme).text_color(theme.foreground)),
        );
    let place = div()
        .id(SharedString::from(format!("{key}-place")))
        .flex_none()
        .w(px(PLACE))
        .text_size(text::CAPTION)
        .text_color(theme.muted)
        .child(shown.place.to_string());
    let windows = div().flex_1().min_w_0().flex().gap(space::LG).children(
        row.windows()
            .iter()
            .map(|window| bar(&key, window, now, ladder, theme)),
    );
    let marks = div()
        .flex()
        .flex_col()
        .items_end()
        .gap(space::XS)
        .child(badge(&key, shown.state, theme, ladder))
        .when(shown.near, |marks| {
            marks.child(design::badge(
                SharedString::from(format!("{key}-near")),
                "Near limit",
                ladder,
                theme.danger,
                theme.danger_soft,
            ))
        });
    let line = div()
        .id(SharedString::from(key))
        .py(space::SM)
        .border_b_1()
        .border_color(theme.border);
    match ladder.touch {
        false => line
            .flex()
            .items_center()
            .gap(space::LG)
            .child(place)
            .child(who.flex_none().w(px(NAME)))
            .child(windows)
            .child(
                div()
                    .flex_none()
                    .w(px(STATE))
                    .flex()
                    .justify_end()
                    .child(marks),
            ),
        true => line
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(space::SM)
                    .child(place)
                    .child(who.flex_1())
                    .child(marks),
            )
            .child(windows),
    }
}

fn badge(key: &str, state: AccountState, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let (label, foreground, background) = match state {
        AccountState::Ready => ("Ready", theme.success, theme.success_soft),
        AccountState::Limited => ("Limited", theme.warning, theme.warning_soft),
        AccountState::Spent => ("Spent", theme.danger, theme.danger_soft),
        AccountState::Waiting => ("Waiting", theme.muted, theme.surface_raised),
        AccountState::Lapsed => ("Lapsed", theme.warning, theme.warning_soft),
        AccountState::Failed => ("Failed", theme.danger, theme.danger_soft),
    };
    design::badge(
        SharedString::from(format!("{key}-state")),
        label,
        ladder,
        foreground,
        background,
    )
}

fn bar(key: &str, window: &UsageWindow, now: u64, ladder: &Ladder, theme: &Theme) -> Div {
    let used = shown_used(window, now);
    let full = used.min(WHOLE) as f32 / WHOLE as f32;
    let meter = design::meter(
        format!("{key}-{}", window.name),
        budget_window_label(&window.name),
        budget_percent(window, now),
        full,
        ladder,
        theme,
    )
    .note(budget_resets(window, now));
    let meter = match level(used) {
        Level::Calm => meter.tone(design::Tone::Good),
        Level::Amber => meter.tone(design::Tone::Warning),
        Level::Red => meter.tone(design::Tone::Danger),
    };
    div().flex_1().min_w_0().child(meter)
}
