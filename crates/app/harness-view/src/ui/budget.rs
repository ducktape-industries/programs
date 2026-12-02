//! The model budget atop the agents: one row per model account, from its freshest read or as model
//! holds it, grouped by its provider, each with its state (waiting, ready, limited, lapsed, failed
//! or spent), its calls in flight and its windows.
use harness::{AccountBudget, BudgetFact, PlacedTurn, WHOLE_WINDOW, WindowOutlook};
use model::Held;
use view::design::{Ladder, space, text};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::{caption, fold, opened};
use crate::Agents;
use crate::read::Budgeted;
use crate::words::{
    BUDGET_ORDER, BUDGET_UNHELD, budget_calls, budget_name, budget_percent, budget_provider,
    budget_resets, budget_swapped, budget_turns, budget_via, budget_window_label,
};

const PLACE: f32 = 24.;
const NAME: f32 = 200.;
const STATE: f32 = 96.;
const BAR: f32 = 240.;
const BAR_AT_LEAST: f32 = 120.;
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
    Unheld,
}

pub(crate) fn ended(window: &WindowOutlook, now: u64) -> bool {
    window.reset != 0 && now >= window.reset.saturating_mul(1000)
}

pub(crate) fn shown_used(window: &WindowOutlook, now: u64) -> u64 {
    match ended(window, now) {
        true => 0,
        false => window.used,
    }
}

pub(crate) fn freshest(accounts: &[AccountBudget]) -> Vec<&AccountBudget> {
    let mut newest: Vec<&AccountBudget> = accounts.iter().collect();
    newest.sort_by_key(|row| std::cmp::Reverse(row.time));
    let mut kept: Vec<&AccountBudget> = Vec::new();
    for row in newest {
        if !kept.iter().any(|held| held.account == row.account) {
            kept.push(row);
        }
    }
    kept
}

pub(crate) fn spent(row: &AccountBudget, now: u64) -> bool {
    let window_spent = row.windows.iter().any(|window| {
        let refused = window.status.as_deref() == Some("rejected");
        !ended(window, now) && (window.used >= WHOLE_WINDOW || refused)
    });
    let renewed_since = row.windows.iter().any(|window| {
        let reset = window.reset.saturating_mul(1000);
        reset > row.time && reset <= now
    });
    let refused = row.status.as_deref() == Some("rejected");
    window_spent || (refused && !renewed_since)
}

pub(crate) fn held_of<'a>(held: &'a [Held], row: &AccountBudget) -> Option<&'a Held> {
    held.iter().find(|held| {
        let account = &held.account;
        account.provider == row.service && account.name == row.account
    })
}

pub(crate) fn limited(held: Option<&Held>, now: u64) -> bool {
    let until = held.and_then(|held| held.limited);
    until.is_some_and(|until| until > now)
}

fn taken_first(state: AccountState) -> u8 {
    match state {
        AccountState::Ready => 0,
        AccountState::Limited => 1,
        AccountState::Spent => 2,
        AccountState::Waiting => 3,
        AccountState::Lapsed => 4,
        AccountState::Failed => 5,
        AccountState::Unheld => 6,
    }
}

pub(crate) fn in_order(members: &mut [&AccountBudget], held: &[Held], now: u64) {
    members.sort_by_key(|row| {
        let state = account_state(row, held_of(held, row), now);
        (taken_first(state), row.account.clone())
    });
}

pub(crate) fn account_state(row: &AccountBudget, held: Option<&Held>, now: u64) -> AccountState {
    let state = held.map(|held| &held.account.state);
    match (state, limited(held, now), spent(row, now)) {
        (Some(model::State::Waiting), _, _) => AccountState::Waiting,
        (Some(model::State::Lapsed(_)), _, _) => AccountState::Lapsed,
        (Some(model::State::Failed(_)), _, _) => AccountState::Failed,
        (_, true, _) => AccountState::Limited,
        (_, false, true) => AccountState::Spent,
        (Some(model::State::Ready), false, false) => AccountState::Ready,
        (None, false, false) => AccountState::Unheld,
    }
}

pub(crate) fn near_limit(row: &AccountBudget, now: u64) -> bool {
    let near = |window: &WindowOutlook| level(shown_used(window, now)) == Level::Red;
    !spent(row, now) && row.windows.iter().any(near)
}

pub(crate) fn fact<'a>(facts: &'a [BudgetFact], row: &AccountBudget) -> Option<&'a BudgetFact> {
    let mut found = facts.iter();
    found.find(|fact| fact.service == row.service && fact.account == row.account)
}

pub(crate) type Group<'a> = (Option<String>, Vec<&'a AccountBudget>);

pub(crate) fn provider_of(row: &AccountBudget, facts: &[BudgetFact]) -> Option<String> {
    let learned = fact(facts, row).and_then(|fact| fact.provider.clone());
    learned.or_else(|| Some(row.service.clone()))
}

pub(crate) fn grouped<'a>(rows: &[&'a AccountBudget], facts: &[BudgetFact]) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    for row in rows {
        let provider = provider_of(row, facts);
        match groups.iter_mut().find(|(held, _)| *held == provider) {
            Some((_, members)) => members.push(row),
            None => groups.push((provider, vec![row])),
        }
    }
    groups.sort_by_key(|(provider, _)| (provider.is_none(), provider.clone()));
    for (_, members) in &mut groups {
        members.sort_by(|a, b| a.account.cmp(&b.account));
    }
    groups
}

pub(crate) fn ordered(row: &AccountBudget) -> Vec<&WindowOutlook> {
    let mut windows: Vec<&WindowOutlook> = row.windows.iter().collect();
    windows.sort_by_key(|window| match window.name.as_str() {
        "5h" => 0,
        "7d" => 1,
        _ => 2,
    });
    windows
}

pub(crate) fn unpinned<'a>(
    placed: &'a [PlacedTurn],
    provider: Option<&str>,
) -> Vec<&'a PlacedTurn> {
    let floating = |turn: &&PlacedTurn| {
        provider.is_some() && turn.service.as_deref() == provider && turn.account.is_none()
    };
    placed.iter().filter(floating).collect()
}

pub(crate) fn placed_on<'a>(placed: &'a [PlacedTurn], row: &AccountBudget) -> Vec<&'a PlacedTurn> {
    let on = |turn: &&PlacedTurn| {
        let service = turn.service.as_ref() == Some(&row.service);
        service && turn.account.as_ref() == Some(&row.account)
    };
    placed.iter().filter(on).collect()
}

pub(crate) fn strip(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let read = view.budget.ready()?;
    let report = &read.report.budget;
    let roster = view.roster.ready();
    let now = roster.map_or(report.time, |roster| roster.now.max(report.time));
    let by_offer =
        |row: &&AccountBudget| read.offered.iter().any(|from| from.account == row.account);
    let mut rows: Vec<&AccountBudget> = freshest(&report.accounts);
    rows.retain(|row| !by_offer(row));
    rows.extend(&read.offered);
    let strip = div()
        .id("budget")
        .flex()
        .flex_col()
        .gap(space::SM)
        .when(ladder.touch, |strip| strip.p(space::BLOCK))
        .child(caption(budget_calls(report, rows.len()), theme));
    let none = "No model answer has named its usage windows yet.";
    Some(match rows.is_empty() {
        true => strip.child(caption(none, theme)),
        false => strip.children(groups(&rows, read, now, view, cx, theme, ladder)),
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

fn widest(rows: &[&AccountBudget], rem: f32) -> Pixels {
    let windows = rows.iter().map(|row| row.windows.len()).max().unwrap_or(1);
    full(windows.max(1) as f32, rem)
}

type Line<'a> = (usize, &'a AccountBudget, AccountState);

fn unheld(line: &Line) -> bool {
    line.2 == AccountState::Unheld
}

fn groups(
    rows: &[&AccountBudget],
    read: &Budgeted,
    now: u64,
    view: &Agents,
    cx: &mut Context<Agents>,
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
    let found = grouped(rows, facts);
    let shown = found.into_iter().map(|(provider, mut members)| {
        in_order(&mut members, &read.held, now);
        let ranked = members.iter().any(|row| held_of(&read.held, row).is_some());
        let order = ranked.then(|| caption(BUDGET_ORDER, theme));
        let named = provider.as_deref().unwrap_or("other");
        let floating = unpinned(&read.placed, provider.as_deref());
        let head = div()
            .id(SharedString::from(format!("budget-provider-{named}")))
            .flex()
            .items_baseline()
            .gap(space::SM)
            .pt(space::XS)
            .role(Role::Heading)
            .aria_level(3)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(budget_provider(provider.as_deref())),
            )
            .child(caption(members.len().to_string(), theme));
        let away = budget_turns(&floating, "unpinned", name).map(|words| caption(words, theme));
        let lines: Vec<Line> = members
            .into_iter()
            .enumerate()
            .map(|(above, row)| {
                let state = account_state(row, held_of(&read.held, row), now);
                (above + 1, row, state)
            })
            .collect();
        let line = |(place, row, state): Line| {
            let turns = budget_turns(&placed_on(&read.placed, row), "in flight", name);
            let shown = Shown {
                fact: fact(facts, row),
                state,
                near: near_limit(row, now),
                turns,
                place,
            };
            account(row, shown, now, theme, ladder)
        };
        let mut rows = Vec::new();
        for run in lines.chunk_by(|a, b| unheld(a) == unheld(b)) {
            let folded = ranked && unheld(&run[0]);
            let key = format!("budget-unheld-{}", run[0].1.account);
            let open = !folded || opened(view, &key, false);
            if folded {
                let count = Some(run.len().to_string());
                let label = caption(BUDGET_UNHELD, theme);
                let head = fold(key, open, label, count, cx, theme, ladder);
                rows.push(head.border_b_1().border_color(theme.border));
            }
            if open {
                rows.extend(run.iter().copied().map(&line));
            }
        }
        let group = div()
            .flex()
            .flex_col()
            .when(!ladder.touch, |group| group.w_full().max_w(widest));
        group.child(head).children(order).children(away).child(
            div()
                .mt(space::XS)
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(theme.border)
                .children(rows),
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

fn account(
    row: &AccountBudget,
    shown: Shown,
    now: u64,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let key = format!("budget-{}", row.account);
    let who = div()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(budget_name(row)),
        )
        .child(caption(budget_via(row, shown.fact), theme).truncate())
        .children(
            shown
                .fact
                .and_then(|fact| budget_swapped(fact, now))
                .map(|words| caption(words, theme).text_color(theme.warning).truncate()),
        )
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
        ordered(row)
            .into_iter()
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
        AccountState::Unheld => ("Not held", theme.muted, theme.surface_raised),
    };
    design::badge(
        SharedString::from(format!("{key}-state")),
        label,
        ladder,
        foreground,
        background,
    )
}

fn bar(key: &str, window: &WindowOutlook, now: u64, ladder: &Ladder, theme: &Theme) -> Div {
    let used = shown_used(window, now);
    let full = used.min(WHOLE_WINDOW) as f32 / WHOLE_WINDOW as f32;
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
