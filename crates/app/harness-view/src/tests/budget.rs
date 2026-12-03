//! The budget strip: one row per account model holds, grouped by its provider with its gate's
//! login, each window its provider last answered with its share and when it resets, when that was
//! read or why not, its answered and limited counts, how model holds it, and a re-read on writes.
use super::*;
use harness::{BudgetFact, BudgetReport, ServicePace};
use model::{AccountUse, Reading, UsageWindow};

use crate::read::{Account, joined};
use crate::ui::budget::{AccountState, Level, account_state, grouped, in_order, level};
use crate::words::{BUDGET_ORDER, budget_provider, budget_resets, budget_window_label};

const MINUTE: u64 = 60_000;

fn window(name: &str, used: u64, reset: u64) -> UsageWindow {
    UsageWindow {
        name: name.into(),
        used,
        reset,
    }
}

fn used(provider: &str, name: &str, windows: Vec<UsageWindow>) -> AccountUse {
    AccountUse {
        provider: provider.into(),
        name: name.into(),
        reading: Some(Reading::Windows(windows)),
        at: NOW - MINUTE,
        answered: 0,
        limited: 0,
    }
}

fn report() -> BudgetReport {
    BudgetReport {
        time: NOW,
        turns: 3,
        services: vec![ServicePace {
            service: "models".into(),
            last_minute: 12,
            this_minute: 2,
        }],
        reads: Vec::new(),
    }
}

fn one(windows: Vec<UsageWindow>) -> Net {
    Net {
        budget: report(),
        models: vec![model_account("models", "work", None)],
        model_usage: vec![used("models", "work", windows)],
        ..Net::default()
    }
}

fn at(minutes: u64) -> u64 {
    NOW + minutes * MINUTE
}

fn fill(cx: &TestAppContext, account: &str, window: &str) -> Option<Hsla> {
    cx.style(&format!("budget-{account}-{window}-fill"))
        .background
        .as_ref()
        .and_then(|fill| fill.color())
        .and_then(|colour| colour.as_solid())
}

fn shows(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().iter().any(|shown| shown.contains(text))
}

fn kept(words: &str) -> String {
    match words.strip_prefix("resets ") {
        Some(at) => format!("resets {}", at.replace(' ', "\u{a0}")),
        None => words.to_owned(),
    }
}

fn account(
    name: &str,
    state: model::State,
    limited: Option<u64>,
    windows: Vec<UsageWindow>,
) -> Account {
    let mut held = model_account("zk-claude", name, limited);
    held.account.state = state;
    let usage = Some(used("zk-claude", name, windows));
    Account { held, usage }
}

#[test]
fn a_window_turns_amber_at_80_and_red_at_95() {
    let read = [
        (0, Level::Calm),
        (799_999, Level::Calm),
        (800_000, Level::Amber),
        (949_999, Level::Amber),
        (950_000, Level::Red),
        (1_200_000, Level::Red),
    ];
    for (used, shown) in read {
        assert_eq!(level(used), shown, "{used}");
    }
}

#[test]
fn a_reset_reads_as_the_readers_clock_with_its_day_when_not_today() {
    let new_year = 1_767_225_600_000;
    let read = [
        (NOW, at(217), "resets 12:35 PM"),
        (NOW, at(15 * 60 + 2), "resets 10 Oct, 12:00 AM"),
        (NOW, at(6_600), "resets 13 Oct, 10:58 PM"),
        (
            new_year - 60 * MINUTE,
            new_year + 180 * MINUTE,
            "resets 1 Jan 2026, 3:00 AM",
        ),
        (NOW, NOW - MINUTE, "reset"),
        (NOW, 0, "reset not read"),
    ];
    for (now, reset, shown) in read {
        let words = budget_resets(&window("five_hour", 0, reset), now);
        assert_eq!(words, kept(shown), "{reset}");
    }
}

#[test]
fn a_window_reads_by_its_providers_name() {
    let read = [
        ("five_hour", "5 hours"),
        ("seven_day", "7 days"),
        ("seven_day_opus", "7 days, Opus"),
        ("seven_day_sonnet", "7 days, Sonnet"),
        ("primary_window", "primary"),
        ("secondary_window", "secondary"),
        ("some_new_window", "some new window"),
    ];
    for (name, shown) in read {
        assert_eq!(budget_window_label(name), shown);
    }
}

#[test]
fn each_window_shows_its_share_and_when_it_resets() {
    let (cx, _) = seated(
        one(vec![
            window("five_hour", 530_000, at(217)),
            window("seven_day", 850_000, at(6_600)),
            window("seven_day_opus", 960_000, at(60)),
            window("primary_window", 990_000, NOW - MINUTE),
        ]),
        EDDY,
    );
    let calls = "Model budget · 1 account · 12 calls in the last minute · 3 turns in flight";
    for text in [
        calls,
        "work",
        "via models",
        "5 hours",
        "53%",
        "resets 12:35 PM",
        "7 days",
        "85%",
        "resets 13 Oct, 10:58 PM",
        "7 days, Opus",
        "96%",
        "resets 9:58 AM",
        "primary",
        "0%",
        "reset",
    ] {
        assert!(cx.has_text(&kept(text)), "{text}: {:?}", cx.texts());
    }
    let theme = view::Theme::default();
    assert_eq!(fill(&cx, "work", "five_hour"), Some(theme.foreground));
    assert_eq!(fill(&cx, "work", "seven_day"), Some(theme.warning));
    assert_eq!(fill(&cx, "work", "seven_day_opus"), Some(theme.danger));
    assert_eq!(
        fill(&cx, "work", "primary_window"),
        Some(theme.foreground),
        "reset since: empty"
    );
}

#[test]
fn each_row_says_when_its_usage_was_read_or_why_not_and_its_counts() {
    let read = AccountUse {
        answered: 12,
        limited: 3,
        ..used("models", "work", vec![window("five_hour", 100_000, at(60))])
    };
    let unread = AccountUse {
        reading: Some(Reading::Unread("the provider answered 401".into())),
        answered: 1,
        limited: 1,
        ..used("models", "home", Vec::new())
    };
    let net = Net {
        budget: report(),
        models: vec![
            model_account("models", "work", None),
            model_account("models", "home", None),
            model_account("models", "new", None),
        ],
        model_usage: vec![read, unread],
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    for text in [
        "usage read ",
        "12 calls answered · limited 3 times",
        "usage unread: the provider answered 401",
        "1 call answered · limited 1 time",
        "usage not read yet",
    ] {
        assert!(shows(&cx, text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn opening_the_view_asks_model_to_read_usage_and_a_model_write_reads_it_again() {
    let (mut cx, shared) = seated(one(vec![window("five_hour", 100_000, at(60))]), EDDY);
    let asked = cx.host().requests::<Submit<model::Model>>();
    assert!(
        matches!(asked.as_slice(), [model::Op::AskUsage]),
        "{asked:?}"
    );
    assert!(cx.has_text("10%"), "{:?}", cx.texts());
    let full = vec![window("five_hour", 970_000, at(60))];
    shared.borrow_mut().model_usage = vec![used("models", "work", full)];
    let changes = cx.host().stream::<Changes<model::Model>>();
    changes.send(Some(Change {
        height: 10,
        keys: Vec::new(),
    }));
    cx.run_until_parked();
    assert!(cx.has_text("97%"), "{:?}", cx.texts());
    let theme = view::Theme::default();
    assert_eq!(fill(&cx, "work", "five_hour"), Some(theme.danger));
}

#[test]
fn a_network_holding_no_account_says_so_on_the_phone_too() {
    let net = Net {
        models: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    let none = "Model holds no account yet.";
    assert!(cx.has_text(none), "{:?}", cx.texts());
    cx.simulate_touch(true);
    cx.run_until_parked();
    cx.simulate_click("agents-tab-budget");
    cx.run_until_parked();
    assert!(cx.has_text(none), "{:?}", cx.texts());
}

#[test]
fn a_network_that_runs_no_model_reads_the_budget_with_nothing_held() {
    let net = Net {
        runs_no_model: true,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    assert!(
        cx.has_text("Model holds no account yet."),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn each_held_account_takes_its_own_usage_row_and_none_of_another() {
    let held = vec![
        model_account("models", "a", None),
        model_account("zk-claude", "a", None),
    ];
    let usage = vec![used("zk-claude", "a", vec![window("five_hour", 10, 0)])];
    let rows = joined(held, usage);
    assert_eq!(rows[0].usage, None);
    assert_eq!(rows[1].windows().len(), 1);
}

#[test]
fn rows_group_by_the_provider_model_holds_them_under() {
    let held = vec![
        model_account("zk-claude", "b", None),
        model_account("models", "a", None),
        model_account("zk-claude", "a", None),
    ];
    let rows = joined(held, Vec::new());
    let groups: Vec<(String, Vec<&str>)> = grouped(&rows)
        .into_iter()
        .map(|(provider, members)| (provider, members.iter().map(|row| row.name()).collect()))
        .collect();
    let models = ("models".to_owned(), vec!["a"]);
    let zk = ("zk-claude".to_owned(), vec!["b", "a"]);
    assert_eq!(groups, [models, zk]);
}

#[test]
fn a_provider_reads_in_its_own_spelling_and_any_other_as_given() {
    assert_eq!(budget_provider("anthropic"), "Anthropic");
    assert_eq!(budget_provider("openai"), "OpenAI");
    assert_eq!(budget_provider("zk-claude"), "zk-claude");
}

#[test]
fn the_login_a_gate_names_shows_under_its_account_and_a_swap_says_what_it_was() {
    let mut net = one(Vec::new());
    net.facts = vec![BudgetFact {
        service: "models".into(),
        account: "work".into(),
        provider: Some("anthropic".into()),
        identity: Some("login-2".into()),
        previous: Some("login-1".into()),
        changed: Some(NOW - 40 * MINUTE),
    }];
    let (cx, _) = seated(net, EDDY);
    assert!(shows(&cx, "login-2 · via models"), "{:?}", cx.texts());
    assert!(shows(&cx, "was login-1 until "), "{:?}", cx.texts());
}

#[test]
fn an_account_is_ready_limited_until_its_reset_and_spent_while_a_window_is_full() {
    let ready = model::State::Ready;
    let room = || vec![window("five_hour", 100_000, at(60))];
    let full = vec![window("five_hour", 1_000_000, at(60))];
    let past = vec![window("five_hour", 1_000_000, NOW - MINUTE)];
    let read = [
        (
            account("a", ready.clone(), None, room()),
            AccountState::Ready,
        ),
        (
            account("a", ready.clone(), Some(NOW + MINUTE), room()),
            AccountState::Limited,
        ),
        (
            account("a", ready.clone(), Some(NOW - MINUTE), room()),
            AccountState::Ready,
        ),
        (account("a", ready.clone(), None, full), AccountState::Spent),
        (account("a", ready, None, past), AccountState::Ready),
    ];
    for (row, shown) in read {
        assert_eq!(account_state(&row, NOW), shown, "{row:?}");
    }
}

#[test]
fn an_account_model_holds_waiting_lapsed_or_failed_reads_so_whatever_its_windows_say() {
    let held = [
        (model::State::Waiting, AccountState::Waiting),
        (
            model::State::Lapsed("the model answered 403".into()),
            AccountState::Lapsed,
        ),
        (
            model::State::Failed("the sealed value does not open".into()),
            AccountState::Failed,
        ),
    ];
    for (state, shown) in held {
        let room = vec![window("five_hour", 100_000, at(60))];
        let row = account("a", state, Some(NOW + MINUTE), room);
        assert_eq!(account_state(&row, NOW), shown);
    }
}

#[test]
fn accounts_read_ready_then_limited_then_spent_then_waiting_lapsed_and_failed() {
    let room = || vec![window("five_hour", 100_000, at(60))];
    let rows = [
        account("f", model::State::Failed("x".into()), None, room()),
        account("w", model::State::Waiting, None, room()),
        account(
            "s",
            model::State::Ready,
            None,
            vec![window("five_hour", 1_000_000, at(60))],
        ),
        account("l", model::State::Ready, Some(NOW + MINUTE), room()),
        account("r", model::State::Ready, None, room()),
        account("p", model::State::Lapsed("x".into()), None, room()),
    ];
    let mut members: Vec<&Account> = rows.iter().collect();
    in_order(&mut members, NOW);
    let named: Vec<&str> = members.iter().map(|row| row.name()).collect();
    assert_eq!(named, ["r", "l", "s", "w", "p", "f"]);
}

#[test]
fn the_strip_badges_each_account_as_model_holds_it_and_says_how_it_picks() {
    let mut failed = model_account("models", "gone", None);
    failed.account.state = model::State::Failed("the sealed value does not open".into());
    let net = Net {
        budget: report(),
        models: vec![model_account("models", "work", None), failed],
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    for text in ["Ready", "Failed", BUDGET_ORDER] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}
