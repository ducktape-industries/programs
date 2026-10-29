//! The model budget atop the agents: one row per model account from its freshest read, grouped by
//! its provider, marking the account resources would place a new conversation's next ask on (Pick's
//! own choice) and why, whether each account is offered, the calls placed on it, its windows and limit.
use harness::{
    AccountBudget, BudgetFact, PlacedTurn, ProviderRouteRow, WHOLE_WINDOW, WindowOutlook,
};
use resources::{Choice, OfferState, OfferView, Reach};
use view::design::{Ladder, space, text};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::caption;
use crate::Agents;
use crate::read::{Budgeted, Next};
use crate::words::{
    BUDGET_STAYS, budget_calls, budget_name, budget_next, budget_percent, budget_provider,
    budget_resets, budget_swapped, budget_turns, budget_via, budget_window_label,
};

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
    Next,
    Ready,
    Unoffered,
    Spent,
}

pub(crate) fn ended(window: &WindowOutlook, now: u64) -> bool {
    now >= window.reset.saturating_mul(1000)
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

pub(crate) fn offer_of<'a>(offers: &'a [OfferView], row: &AccountBudget) -> Option<&'a OfferView> {
    offers.iter().find(|view| {
        let offered = &view.offer.offer;
        let reached =
            matches!(&offered.reach, Reach::Egress { service, .. } if *service == row.service);
        reached && offered.name == row.account
    })
}

pub(crate) fn taking(offer: Option<&OfferView>) -> bool {
    offer.is_some_and(|view| view.admitted && view.offer.state == OfferState::Ready)
}

pub(crate) fn picked(next: &[Next], offer: Option<&OfferView>) -> bool {
    let Some(offer) = offer else {
        return false;
    };
    next.iter().any(|next| match &next.choice {
        Some(Choice::Takes { offer: taken, .. }) => {
            taken.provider == offer.offer.provider && taken.name == offer.offer.offer.name
        }
        _ => false,
    })
}

pub(crate) fn account_state(
    row: &AccountBudget,
    offer: Option<&OfferView>,
    next: bool,
    now: u64,
) -> AccountState {
    match (next, spent(row, now), taking(offer)) {
        (true, _, _) => AccountState::Next,
        (false, true, _) => AccountState::Spent,
        (false, false, true) => AccountState::Ready,
        (false, false, false) => AccountState::Unoffered,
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

pub(crate) fn provider_of(
    row: &AccountBudget,
    facts: &[BudgetFact],
    routes: &[ProviderRouteRow],
) -> Option<String> {
    let learned = fact(facts, row).and_then(|fact| fact.provider.clone());
    learned.or_else(|| {
        let routed = routes.iter().find(|route| {
            let mut services = route.services.iter();
            services.any(|named| named.service == row.service)
        });
        routed.map(|route| route.provider.clone())
    })
}

pub(crate) fn grouped<'a>(
    rows: &[&'a AccountBudget],
    facts: &[BudgetFact],
    routes: &[ProviderRouteRow],
) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    for row in rows {
        let provider = provider_of(row, facts, routes);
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
    routes: &[ProviderRouteRow],
) -> Vec<&'a PlacedTurn> {
    let route = routes
        .iter()
        .find(|route| Some(route.provider.as_str()) == provider);
    let Some(route) = route else {
        return Vec::new();
    };
    let routed = |turn: &&PlacedTurn| {
        let on_route = route
            .services
            .iter()
            .any(|named| turn.service.as_ref() == Some(&named.service));
        on_route && turn.account.is_none()
    };
    placed.iter().filter(routed).collect()
}

pub(crate) fn placed_on<'a>(placed: &'a [PlacedTurn], row: &AccountBudget) -> Vec<&'a PlacedTurn> {
    let on = |turn: &&PlacedTurn| {
        let service = turn.service.as_ref() == Some(&row.service);
        service && turn.account.as_ref() == Some(&row.account)
    };
    placed.iter().filter(on).collect()
}

pub(crate) fn strip(view: &Agents, theme: &Theme, ladder: &Ladder) -> Option<Stateful<Div>> {
    let read = view.budget.ready()?;
    let report = &read.report.budget;
    let roster = view.roster.ready();
    let now = roster.map_or(report.time, |roster| roster.now.max(report.time));
    let rows = freshest(&report.accounts);
    let name = |agent: u64| match roster {
        Some(roster) => roster.name(agent),
        None => format!("account {agent}"),
    };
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
        false => strip.children(groups(&rows, read, &name, now, view.rem, theme, ladder)),
    })
}

fn across(bar: f32, windows: f32, rem: f32) -> Pixels {
    let gap = space::LG.to_pixels(px(rem));
    let bars = px(bar) * windows + gap * (windows - 1.);
    px(NAME + STATE) + gap * 2. + bars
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

fn groups(
    rows: &[&AccountBudget],
    read: &Budgeted,
    name: &dyn Fn(u64) -> String,
    now: u64,
    rem: f32,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<Div> {
    let facts = &read.report.facts;
    let widest = widest(rows, rem);
    let found = grouped(rows, facts, &read.routes);
    let shown = found.into_iter().map(|(provider, members)| {
        let named = provider.as_deref().unwrap_or("other");
        let next = read
            .next
            .iter()
            .find(|next| Some(next.provider.as_str()) == provider.as_deref());
        let floating = unpinned(&read.placed, provider.as_deref(), &read.routes);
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
        let why = budget_next(next).map(|words| {
            div()
                .id(SharedString::from(format!("budget-next-{named}")))
                .text_size(text::CAPTION)
                .font_weight(FontWeight::MEDIUM)
                .child(words)
        });
        let stays = why.is_some().then(|| caption(BUDGET_STAYS, theme));
        let away = budget_turns(&floating, "unpinned", name).map(|words| caption(words, theme));
        let rows = members.into_iter().map(|row| {
            let offer = offer_of(&read.offers, row);
            let state = account_state(row, offer, picked(&read.next, offer), now);
            let turns = budget_turns(&placed_on(&read.placed, row), "in flight", name);
            let shown = Shown {
                fact: fact(facts, row),
                state,
                near: near_limit(row, now),
                turns,
            };
            account(row, shown, now, theme, ladder)
        });
        let group = div()
            .flex()
            .flex_col()
            .when(!ladder.touch, |group| group.w_full().max_w(widest));
        group
            .child(head)
            .children(why)
            .children(stays)
            .children(away)
            .child(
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
    let windows = div().flex_1().min_w_0().flex().gap(space::LG).children(
        ordered(row)
            .into_iter()
            .map(|window| bar(&key, window, now, theme)),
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
                    .child(who.flex_1())
                    .child(marks),
            )
            .child(windows),
    }
}

fn badge(key: &str, state: AccountState, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let (label, foreground, background) = match state {
        AccountState::Next => ("Next new", theme.primary_foreground, theme.primary),
        AccountState::Ready => ("Ready", theme.success, theme.success_soft),
        AccountState::Unoffered => ("Not offered", theme.muted, theme.surface_raised),
        AccountState::Spent => ("Spent", theme.danger, theme.danger_soft),
    };
    design::badge(
        SharedString::from(format!("{key}-state")),
        label,
        ladder,
        foreground,
        background,
    )
}

fn grown(part: Div, share: f32) -> Div {
    let mut part = part;
    part.style().flex_grow = Some(share);
    part
}

fn bar(key: &str, window: &WindowOutlook, now: u64, theme: &Theme) -> Div {
    let used = shown_used(window, now);
    let colour = match level(used) {
        Level::Calm => theme.accent,
        Level::Amber => theme.warning,
        Level::Red => theme.danger,
    };
    let full = used.min(WHOLE_WINDOW) as f32 / WHOLE_WINDOW as f32;
    let fill = grown(div().h_full().rounded_full().bg(colour), full)
        .id(SharedString::from(format!("{key}-{}-fill", window.name)));
    let track = div()
        .w_full()
        .h(px(4.))
        .flex()
        .rounded_full()
        .bg(theme.border)
        .child(fill)
        .child(grown(div(), 1. - full));
    let named = div()
        .flex()
        .justify_between()
        .gap(space::XS)
        .text_size(text::CAPTION)
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(budget_window_label(&window.name)),
        )
        .child(div().flex_none().child(budget_percent(window, now)));
    let below = caption(budget_resets(window, now), theme);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(named)
        .child(track)
        .child(below)
}
