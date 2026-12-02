//! The budget strip: one row per account from its freshest read or as model holds it, grouped by
//! provider with its gate's login, each window's bar with its share and when it resets, how model
//! holds each, or that it does not, the calls placed on it, and a re-read on every write.
use super::*;
use harness::{AccountBudget, BudgetFact, BudgetReport, ServicePace, WindowOutlook};

use crate::read::offered_rows;
use crate::ui::budget::{
    AccountState, Level, account_state, freshest, grouped, in_order, level, provider_of,
};
use crate::words::{BUDGET_ORDER, BUDGET_UNHELD, budget_resets};

const MINUTE: u64 = 60_000;

fn outlook(name: &str, used: u64, reset: u64, runs_out: Option<u64>) -> WindowOutlook {
    WindowOutlook {
        name: name.into(),
        utilization: format!("{}", used as f64 / 1e6),
        used,
        reset,
        status: Some("allowed".into()),
        since: NOW - 600_000,
        runs_out,
    }
}

fn row(service: &str, account: &str, time: u64, windows: Vec<WindowOutlook>) -> AccountBudget {
    AccountBudget {
        service: service.into(),
        account: account.into(),
        label: Some(account.into()),
        organization: None,
        status: Some("allowed".into()),
        fallback: None,
        error: None,
        height: 9000,
        time,
        windows,
    }
}

fn report(accounts: Vec<AccountBudget>) -> BudgetReport {
    BudgetReport {
        time: NOW,
        turns: 3,
        services: vec![ServicePace {
            service: "models".into(),
            last_minute: 12,
            this_minute: 2,
        }],
        accounts,
        reads: Vec::new(),
    }
}

fn one(windows: Vec<WindowOutlook>) -> BudgetReport {
    report(vec![row("models", "work", NOW, windows)])
}

fn at(minutes: u64) -> u64 {
    (NOW + minutes * MINUTE) / 1000
}

fn fill(cx: &TestAppContext, account: &str, window: &str) -> Option<Hsla> {
    cx.style(&format!("budget-{account}-{window}-fill"))
        .background
        .as_ref()
        .and_then(|fill| fill.color())
        .and_then(|colour| colour.as_solid())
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
            (new_year + 180 * MINUTE) / 1000,
            "resets 1 Jan 2026, 3:00 AM",
        ),
        (NOW, NOW / 1000 - 60, "reset"),
    ];
    for (now, reset, shown) in read {
        let words = budget_resets(&outlook("5h", 0, reset, None), now);
        assert_eq!(words, kept(shown), "{reset}");
    }
}

fn kept(words: &str) -> String {
    match words.strip_prefix("resets ") {
        Some(at) => format!("resets {}", at.replace(' ', "\u{a0}")),
        None => words.to_owned(),
    }
}

#[test]
fn each_window_shows_its_share_and_when_it_resets_and_never_a_run_out() {
    let net = Net {
        budget: one(vec![
            outlook("5h", 530_000, at(217), Some(NOW + 30 * MINUTE)),
            outlook("7d", 850_000, at(6_600), Some(NOW + 9_000 * MINUTE)),
            outlook("Fable weekly_scoped", 960_000, at(60), None),
            outlook("2d", 990_000, NOW / 1000 - 60, None),
        ]),
        models: Vec::new(),
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let calls = "Model budget · 1 account · 12 calls in the last minute · 3 turns in flight";
    for text in [
        calls,
        "work",
        "via models",
        "session",
        "53%",
        "resets 12:35 PM",
        "weekly",
        "85%",
        "resets 13 Oct, 10:58 PM",
        "Fable",
        "96%",
        "resets 9:58 AM",
        "2d",
        "0%",
        "reset",
    ] {
        assert!(cx.has_text(&kept(text)), "{text}: {:?}", cx.texts());
    }
    let run_out = cx.texts().iter().filter(|t| t.starts_with("out ")).count();
    assert_eq!(
        run_out,
        0,
        "harness's run-out estimate stays unshown: {:?}",
        cx.texts()
    );
    let theme = view::Theme::default();
    assert_eq!(fill(&cx, "work", "5h"), Some(theme.foreground));
    assert_eq!(fill(&cx, "work", "7d"), Some(theme.warning));
    assert_eq!(fill(&cx, "work", "Fable weekly_scoped"), Some(theme.danger));
    assert_eq!(
        fill(&cx, "work", "2d"),
        Some(theme.foreground),
        "reset since: empty"
    );
}

#[test]
fn an_account_several_services_report_shows_once_from_its_freshest_read() {
    let stale = row(
        "anthropic",
        "work",
        NOW - 600 * MINUTE,
        vec![outlook("5h", 270_000, at(100), None)],
    );
    let fresh = row(
        "models",
        "work",
        NOW - MINUTE,
        vec![outlook("5h", 640_000, at(100), None)],
    );
    let other = row(
        "anthropic",
        "home",
        NOW - 600 * MINUTE,
        vec![outlook("5h", 110_000, at(100), None)],
    );
    let budget = report(vec![stale, other, fresh]);
    let kept: Vec<(&str, &str)> = freshest(&budget.accounts)
        .iter()
        .map(|row| (row.account.as_str(), row.service.as_str()))
        .collect();
    assert_eq!(kept, [("work", "models"), ("home", "anthropic")]);
    let net = Net {
        budget,
        models: Vec::new(),
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    for text in ["64%", "11%", "via models", "via anthropic", "2 accounts"] {
        let shown = cx.texts().iter().any(|t| t.contains(text));
        assert!(shown, "{text}: {:?}", cx.texts());
    }
    assert!(
        !cx.has_text("27%"),
        "the stale read is left out: {:?}",
        cx.texts()
    );
}

fn placed_turn(thread: u64, agent: u64, account: &str) -> harness::PlacedTurn {
    harness::PlacedTurn {
        thread,
        agent,
        place: "chat/general".into(),
        service: Some("zk-claude".into()),
        account: Some(account.into()),
    }
}

#[test]
fn a_budget_write_reads_the_budget_again_on_the_phone_too() {
    let unread = Net {
        models: Vec::new(),
        ..Net::default()
    };
    let (mut cx, shared) = seated(unread, EDDY);
    let none = "No model answer has named its usage windows yet.";
    assert!(cx.has_text(none), "{:?}", cx.texts());
    cx.simulate_touch(true);
    cx.run_until_parked();
    cx.simulate_click("agents-tab-budget");
    cx.run_until_parked();
    assert!(cx.has_text(none), "{:?}", cx.texts());
    shared.borrow_mut().budget = one(vec![outlook("5h", 970_000, at(60), None)]);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    changes.send(Some(Change {
        height: 10,
        keys: vec![Written::Budget.key()],
    }));
    cx.run_until_parked();
    assert!(cx.has_text("97%"), "{:?}", cx.texts());
    assert_eq!(fill(&cx, "work", "5h"), Some(view::Theme::default().danger));
}

#[test]
fn the_strip_names_no_service_error_and_asks_its_service_for_nothing() {
    let mut budget = one(Vec::new());
    budget.accounts[0].fallback = Some("available".into());
    budget.accounts[0].error = Some("signed_out".into());
    let net = Net {
        budget,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    cx.host()
        .handle::<Submit<harness::Harness>>(|_| Ok(applied(Vec::new())));
    let shown = cx.texts();
    assert!(cx.has_text("work"), "{shown:?}");
    let named_the_error = shown.iter().any(|text| text.contains("signed out"));
    assert!(!named_the_error, "{shown:?}");
    assert!(!cx.has_text("Refresh"), "{shown:?}");
    assert!(cx.host().requests::<Submit<harness::Harness>>().is_empty());
}

fn fact(service: &str, account: &str, provider: Option<&str>) -> BudgetFact {
    BudgetFact {
        service: service.into(),
        account: account.into(),
        provider: provider.map(str::to_owned),
        identity: None,
        previous: None,
        changed: None,
    }
}

#[test]
fn rows_group_by_the_provider_their_calls_were_for_and_the_rest_under_other() {
    let budget = report(vec![
        row(
            "models",
            "work",
            NOW,
            vec![outlook("5h", 100_000, at(60), None)],
        ),
        row(
            "codex",
            "gpt",
            NOW,
            vec![outlook("7d", 100_000, at(60), None)],
        ),
        row(
            "zk-claude",
            "old",
            NOW,
            vec![outlook("7d", 100_000, at(60), None)],
        ),
        row(
            "models",
            "home",
            NOW,
            vec![outlook("5h", 100_000, at(60), None)],
        ),
    ]);
    let facts = vec![
        fact("models", "work", Some("anthropic")),
        fact("models", "home", Some("anthropic")),
        fact("codex", "gpt", Some("openai")),
        fact("zk-claude", "old", None),
    ];
    let kept = freshest(&budget.accounts);
    let found = grouped(&kept, &facts);
    let groups: Vec<(Option<&str>, Vec<&str>)> = found
        .iter()
        .map(|(provider, rows)| {
            let named = rows.iter().map(|row| row.account.as_str()).collect();
            (provider.as_deref(), named)
        })
        .collect();
    assert_eq!(
        groups,
        [
            (Some("anthropic"), vec!["home", "work"]),
            (Some("openai"), vec!["gpt"]),
            (Some("zk-claude"), vec!["old"]),
        ]
    );
    let net = Net {
        budget,
        facts,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    for text in ["Anthropic", "OpenAI", "zk-claude"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn the_login_a_gate_names_shows_under_its_account_and_a_swap_says_what_it_was() {
    let budget = report(vec![
        row(
            "models",
            "work",
            NOW,
            vec![outlook("5h", 100_000, at(60), None)],
        ),
        row(
            "models",
            "home",
            NOW,
            vec![outlook("5h", 100_000, at(60), None)],
        ),
    ]);
    let swapped = BudgetFact {
        identity: Some("acct-7f3a".into()),
        previous: Some("acct-12c9".into()),
        changed: Some(NOW - 40 * MINUTE),
        ..fact("models", "work", Some("anthropic"))
    };
    let net = Net {
        budget,
        facts: vec![swapped, fact("models", "home", Some("anthropic"))],
        models: Vec::new(),
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let shown = cx.texts();
    assert!(cx.has_text("acct-7f3a · via models"), "{shown:?}");
    assert!(cx.has_text("via models"), "no login named: {shown:?}");
    let was = shown
        .iter()
        .filter(|text| text.starts_with("was acct-12c9 until "));
    assert_eq!(was.count(), 1, "{shown:?}");
}

#[test]
fn a_row_groups_by_the_provider_it_learned_and_by_the_provider_it_was_asked_on_until_it_learns_one()
{
    let budget = report(vec![
        row(
            "anthropic",
            "quiet",
            NOW,
            vec![outlook("7d", 100_000, at(60), None)],
        ),
        row(
            "zk-claude",
            "zk-dev-codex",
            NOW,
            vec![outlook("7d", 100_000, at(60), None)],
        ),
        row(
            "codex",
            "gpt",
            NOW,
            vec![outlook("7d", 100_000, at(60), None)],
        ),
        row(
            "gone",
            "old",
            NOW,
            vec![outlook("7d", 100_000, at(60), None)],
        ),
    ]);
    let facts = vec![
        fact("zk-claude", "zk-dev-codex", Some("openai")),
        fact("codex", "gpt", Some("openai")),
    ];
    let provider = |account: &str| {
        let found = budget.accounts.iter().find(|row| row.account == account);
        provider_of(found.unwrap(), &facts)
    };
    assert_eq!(
        provider("quiet").as_deref(),
        Some("anthropic"),
        "no fact yet"
    );
    let codex = provider("zk-dev-codex");
    assert_eq!(
        codex.as_deref(),
        Some("openai"),
        "its own, though it was asked on another service"
    );
    assert_eq!(provider("gpt").as_deref(), Some("openai"));
    assert_eq!(provider("old").as_deref(), Some("gone"));
    let net = Net {
        budget,
        facts,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    for text in ["Anthropic", "OpenAI", "gone"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn a_provider_reads_in_its_own_spelling_and_any_other_as_given() {
    let read = [
        (Some("anthropic"), "Anthropic"),
        (Some("openai"), "OpenAI"),
        (Some("mistral"), "mistral"),
        (None, "Other"),
    ];
    for (provider, shown) in read {
        assert_eq!(
            crate::words::budget_provider(provider),
            shown,
            "{provider:?}"
        );
    }
}

#[test]
fn the_model_budget_control_restores_the_account_windows() {
    let net = Net {
        budget: one(vec![outlook("5h", 530_000, at(217), None)]),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_resize(2400., 900.);
    cx.run_until_parked();
    assert!(cx.has_text("53%"), "{:?}", cx.texts());
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(!cx.has_text("53%"), "{:?}", cx.texts());
    cx.simulate_click("agents-budget");
    cx.run_until_parked();
    for text in ["work", "53%", "resets 12:35 PM"] {
        assert!(cx.has_text(&kept(text)), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn an_account_is_ready_while_model_holds_it_limited_until_reset_and_spent_while_a_window_is_full() {
    let fine = row(
        "zk-claude",
        "zk-dev-1",
        NOW,
        vec![outlook("5h", 100_000, at(60), None)],
    );
    let ready = model_account("zk-claude", "zk-dev-1", None);
    assert_eq!(account_state(&fine, Some(&ready), NOW), AccountState::Ready);
    assert_eq!(account_state(&fine, None, NOW), AccountState::Unheld);
    let until = NOW + 30 * MINUTE;
    let limited = model_account("zk-claude", "zk-dev-1", Some(until));
    assert_eq!(
        account_state(&fine, Some(&limited), NOW),
        AccountState::Limited
    );
    assert_eq!(
        account_state(&fine, Some(&limited), until),
        AccountState::Ready,
        "its reset passed"
    );
    let full = row(
        "zk-claude",
        "zk-dev-1",
        NOW,
        vec![outlook("7d", 1_000_000, at(60), None)],
    );
    assert_eq!(account_state(&full, Some(&ready), NOW), AccountState::Spent);
    let renewed = NOW + 61 * MINUTE;
    assert_eq!(
        account_state(&full, Some(&ready), renewed),
        AccountState::Ready
    );
    let mut refused = row("models", "work", NOW, vec![outlook("5h", 0, at(60), None)]);
    refused.status = Some("rejected".into());
    assert_eq!(account_state(&refused, None, NOW), AccountState::Spent);
    assert_eq!(account_state(&refused, None, renewed), AccountState::Unheld);
}

#[test]
fn an_account_model_holds_waiting_lapsed_or_failed_reads_so_whatever_its_windows_say() {
    let fine = row(
        "zk-claude",
        "zk-dev-1",
        NOW,
        vec![outlook("5h", 100_000, at(60), None)],
    );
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
        let mut kept = model_account("zk-claude", "zk-dev-1", Some(NOW + MINUTE));
        kept.account.state = state;
        assert_eq!(account_state(&fine, Some(&kept), NOW), shown);
    }
}

#[test]
fn accounts_read_ready_then_limited_then_spent_then_not_held() {
    let fine = |name: &str| {
        row(
            "zk-claude",
            name,
            NOW,
            vec![outlook("5h", 100_000, at(60), None)],
        )
    };
    let (ready, limited, unheld) = (fine("d-ready"), fine("a-limited"), fine("b-unheld"));
    let spent = row(
        "zk-claude",
        "c-spent",
        NOW,
        vec![outlook("7d", 1_000_000, at(60), None)],
    );
    let holds = [
        model_account("zk-claude", "d-ready", None),
        model_account("zk-claude", "a-limited", Some(NOW + MINUTE)),
        model_account("zk-claude", "c-spent", None),
    ];
    let mut members = vec![&unheld, &limited, &spent, &ready];
    in_order(&mut members, &holds, NOW);
    let names: Vec<&str> = members.iter().map(|row| row.account.as_str()).collect();
    assert_eq!(names, ["d-ready", "a-limited", "c-spent", "b-unheld"]);
}

#[test]
fn the_strip_badges_each_account_as_model_holds_it_and_folds_the_ones_it_does_not() {
    let budget = report(vec![
        row(
            "zk-claude",
            "zk-dev-1",
            NOW,
            vec![outlook("7d", 670_000, at(60), None)],
        ),
        row(
            "zk-claude",
            "zk-dev-2",
            NOW,
            vec![outlook("7d", 490_000, at(60), None)],
        ),
        row(
            "zk-claude",
            "zk-dev-3",
            NOW,
            vec![outlook("7d", 990_000, at(600), None)],
        ),
    ]);
    let facts = ["zk-dev-1", "zk-dev-2", "zk-dev-3"]
        .map(|name| fact("zk-claude", name, Some(ANTHROPIC)))
        .into();
    let net = Net {
        budget,
        facts,
        models: vec![
            model_account("zk-claude", "zk-dev-1", None),
            model_account("zk-claude", "zk-dev-2", Some(NOW + 30 * MINUTE)),
        ],
        placed: vec![
            placed_turn(7, SCOUT, "zk-dev-2"),
            placed_turn(9, ATLAS, "zk-dev-2"),
            placed_turn(11, SCOUT, "zk-dev-2"),
        ],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    let folded = cx.texts();
    let count = |shown: &[String], word: &str| shown.iter().filter(|text| *text == word).count();
    assert_eq!(count(&folded, BUDGET_UNHELD), 1, "one fold: {folded:?}");
    assert!(!cx.has_text("zk-dev-3"), "folded: {folded:?}");
    cx.simulate_click("budget-unheld-zk-dev-3");
    cx.run_until_parked();
    let shown = cx.texts();
    assert_eq!(count(&shown, "Ready"), 1, "{shown:?}");
    assert_eq!(count(&shown, "Limited"), 1, "{shown:?}");
    assert_eq!(count(&shown, "Not held"), 1, "{shown:?}");
    assert_eq!(count(&shown, "Near limit"), 1, "{shown:?}");
    assert!(cx.has_text(BUDGET_ORDER), "{shown:?}");
    let turns = "3 turns in flight: Scout ×2, Atlas";
    assert!(cx.has_text(turns), "{shown:?}");
}

#[test]
fn a_network_that_runs_no_model_reads_the_budget_with_nothing_held() {
    let net = Net {
        budget: one(vec![outlook("5h", 100_000, at(60), None)]),
        facts: vec![fact("models", "work", Some(ANTHROPIC))],
        runs_no_model: true,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    assert!(cx.has_text("10%"), "{:?}", cx.texts());
    assert!(cx.has_text("Not held"), "{:?}", cx.texts());
    let refused = "This network runs no program called model.";
    assert!(!cx.has_text(refused), "{:?}", cx.texts());
}

#[test]
fn an_account_model_holds_that_harness_never_read_shows_ready_with_no_windows() {
    let budget = report(vec![row(
        "zk-claude",
        "zk-dev-1",
        NOW,
        vec![outlook("5h", 100_000, at(60), None)],
    )]);
    let holds = vec![
        model_account("zk-claude", "zk-dev-1", None),
        model_account("zk-claude", "zk-dev-9", None),
        model_account("zk-codex", "codex-1", None),
    ];
    let added = offered_rows(&budget.accounts, &holds);
    let named: Vec<(&str, &str)> = added
        .iter()
        .map(|row| (row.service.as_str(), row.account.as_str()))
        .collect();
    assert_eq!(named, [("zk-claude", "zk-dev-9"), ("zk-codex", "codex-1")]);
    assert!(added.iter().all(|row| row.windows.is_empty()));
    let net = Net {
        budget,
        models: holds,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let shown = cx.texts();
    assert!(cx.has_text("zk-dev-9"), "{shown:?}");
    assert!(
        cx.has_text("codex-1"),
        "every account of the pool shows: {shown:?}"
    );
    let ready = shown.iter().filter(|text| *text == "Ready").count();
    assert_eq!(ready, 3, "{shown:?}");
}

#[test]
fn an_account_model_holds_lapsed_or_failed_shows_so_and_never_ready() {
    let budget = report(vec![row(
        "zk-claude",
        "zk-dev-1",
        NOW,
        vec![outlook("5h", 100_000, at(60), None)],
    )]);
    let mut lapsed = model_account("zk-claude", "zk-dev-2", None);
    lapsed.account.state = model::State::Lapsed("the model answered 403".into());
    let mut failed = model_account("zk-claude", "zk-dev-3", None);
    failed.account.state = model::State::Failed("the sealed value does not open".into());
    let net = Net {
        budget,
        models: vec![model_account("zk-claude", "zk-dev-1", None), lapsed, failed],
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let shown = cx.texts();
    let count = |word: &str| shown.iter().filter(|text| *text == word).count();
    assert_eq!(count("Ready"), 1, "{shown:?}");
    assert_eq!(count("Lapsed"), 1, "{shown:?}");
    assert_eq!(count("Failed"), 1, "{shown:?}");
}
