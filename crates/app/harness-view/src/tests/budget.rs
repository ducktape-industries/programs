//! The budget strip: one row per account from its freshest read, grouped by provider with its gate's
//! login, each window's bar with its share and when it resets, the account Pick takes next, whether
//! each is offered or near its limit, the calls placed on it, and a re-read on every budget write.
use super::*;
use harness::{AccountBudget, BudgetFact, BudgetReport, ServicePace, WindowOutlook};

use crate::read::{Next, Ranked, offered_rows};
use crate::ui::budget::{
    AccountState, Level, account_state, freshest, grouped, in_order, level, provider_of, stop_of,
};
use crate::words::budget_resets;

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
fn an_account_is_next_when_pick_takes_it_ready_while_offered_and_spent_while_a_window_is_full() {
    let fine = row(
        "zk-claude",
        "zk-dev-1",
        NOW,
        vec![outlook("5h", 100_000, at(60), None)],
    );
    let offer = offered("zk-claude", "zk-dev-1", 0);
    let next = account_state(&fine, Some(&offer), true, NOW);
    assert_eq!(next, AccountState::Next);
    let ready = account_state(&fine, Some(&offer), false, NOW);
    assert_eq!(ready, AccountState::Ready);
    let unoffered = account_state(&fine, None, false, NOW);
    assert_eq!(unoffered, AccountState::Unoffered);
    let mut lapsed = offer.clone();
    lapsed.offer.state = resources::OfferState::Lapsed;
    let lapsed = account_state(&fine, Some(&lapsed), false, NOW);
    assert_eq!(lapsed, AccountState::Unoffered);
    let full = row(
        "zk-claude",
        "zk-dev-1",
        NOW,
        vec![outlook("7d", 1_000_000, at(60), None)],
    );
    let spent = account_state(&full, Some(&offer), false, NOW);
    assert_eq!(spent, AccountState::Spent);
    let renewed = NOW + 61 * MINUTE;
    let back = account_state(&full, Some(&offer), false, renewed);
    assert_eq!(back, AccountState::Ready);
    let mut refused = row("models", "work", NOW, vec![outlook("5h", 0, at(60), None)]);
    refused.status = Some("rejected".into());
    let refused_now = account_state(&refused, None, false, NOW);
    assert_eq!(refused_now, AccountState::Spent);
    let refused_later = account_state(&refused, None, false, renewed);
    assert_eq!(refused_later, AccountState::Unoffered);
}

#[test]
fn the_next_mark_is_the_account_resources_would_pick_and_a_near_limit_account_stands_out() {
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
        row(
            "models",
            "eph",
            NOW,
            vec![outlook("7d", 780_000, at(60), None)],
        ),
    ]);
    let facts = vec![
        fact("zk-claude", "zk-dev-1", Some(ANTHROPIC)),
        fact("zk-claude", "zk-dev-2", Some(ANTHROPIC)),
        fact("zk-claude", "zk-dev-3", Some(ANTHROPIC)),
        fact("models", "eph", Some(ANTHROPIC)),
    ];
    let picked = resources::OfferId {
        provider: 39,
        name: "zk-dev-1".into(),
    };
    let net = Net {
        budget,
        facts,
        offers: vec![
            offered("zk-claude", "zk-dev-1", 0),
            offered("zk-claude", "zk-dev-2", 3),
        ],
        choice: resources::Choice::Takes {
            offer: picked,
            rule: resources::OfferRule::MostRoom,
        },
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
    assert_eq!(count(&folded, "Not offered"), 1, "one fold: {folded:?}");
    assert!(!cx.has_text("zk-dev-3"), "folded: {folded:?}");
    cx.simulate_click("budget-unoffered-zk-dev-3");
    cx.run_until_parked();
    let shown = cx.texts();
    assert_eq!(count(&shown, "Next new"), 1, "{shown:?}");
    assert_eq!(count(&shown, "Ready"), 1, "{shown:?}");
    assert_eq!(
        count(&shown, "Not offered"),
        3,
        "the fold and two badges: {shown:?}"
    );
    assert_eq!(count(&shown, "Near limit"), 1, "{shown:?}");
    let why = "A new conversation's next ask goes to zk-dev-1 · the most free slots, then free the longest";
    assert!(cx.has_text(why), "{shown:?}");
    assert!(cx.has_text(crate::words::BUDGET_STAYS), "{shown:?}");
    let turns = "3 turns in flight: Scout ×2, Atlas";
    assert!(cx.has_text(turns), "{shown:?}");
    let asked = cx.host().requests::<Query<resources::Resources>>();
    let choice = asked.iter().find_map(|query| match query {
        resources::Query::Choice { spec, by } => Some((spec.clone(), *by)),
        _ => None,
    });
    let (spec, by) = choice.expect("the view asks resources what Pick would take");
    assert_eq!(spec, harness::model_spec(ANTHROPIC, None));
    assert!([SCOUT, ATLAS].contains(&by), "{by}");
}

#[test]
fn with_no_account_offered_the_next_ask_goes_unpinned() {
    let net = Net {
        budget: one(vec![outlook("5h", 100_000, at(60), None)]),
        facts: vec![fact("models", "work", Some(ANTHROPIC))],
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let unpinned = "A new conversation's next ask goes unpinned: no account is offered, so its service picks one";
    assert!(cx.has_text(unpinned), "{:?}", cx.texts());
    assert!(cx.has_text("Not offered"), "{:?}", cx.texts());
}

#[test]
fn a_network_that_runs_no_resources_reads_the_budget_with_nothing_offered() {
    let net = Net {
        budget: one(vec![outlook("5h", 100_000, at(60), None)]),
        facts: vec![fact("models", "work", Some(ANTHROPIC))],
        routes: vec![routed(ANTHROPIC, &["models"])],
        runs_no_resources: true,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    assert!(cx.has_text("10%"), "{:?}", cx.texts());
    assert!(cx.has_text("Not offered"), "{:?}", cx.texts());
    let refused = "This network runs no program called ducktape-industries/resources.";
    assert!(!cx.has_text(refused), "{:?}", cx.texts());
}

#[test]
fn a_budget_write_reads_the_budget_again_on_the_phone_too() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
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
    let found = grouped(&kept, &facts, &[route_row()]);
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
            (None, vec!["old"]),
        ]
    );
    let net = Net {
        budget,
        facts,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    for text in ["Anthropic", "OpenAI", "Other"] {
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

fn routed(provider: &str, services: &[&str]) -> ProviderRouteRow {
    ProviderRouteRow {
        provider: provider.into(),
        owner: ownership::Party::Account(ADA),
        services: services
            .iter()
            .map(|service| RouteService {
                service: (*service).into(),
                wire: Wire::Harness,
            })
            .collect(),
    }
}

#[test]
fn a_row_groups_by_the_provider_it_learned_and_by_its_services_route_until_it_learns_one() {
    let budget = report(vec![
        row(
            "models",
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
    let routes = vec![routed("anthropic", &["models", "zk-claude"])];
    let provider = |account: &str| {
        let found = budget.accounts.iter().find(|row| row.account == account);
        provider_of(found.unwrap(), &facts, &routes)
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
        "its own, though its service is on anthropic's route"
    );
    assert_eq!(
        provider("gpt").as_deref(),
        Some("openai"),
        "no route names it"
    );
    assert_eq!(provider("old"), None);
    let net = Net {
        budget,
        facts,
        routes,
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    for text in ["Anthropic", "OpenAI", "Other"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn a_route_write_reads_the_budget_again_and_regroups_it() {
    let budget = report(vec![row(
        "models",
        "quiet",
        NOW,
        vec![outlook("7d", 100_000, at(60), None)],
    )]);
    let net = Net {
        budget,
        routes: Vec::new(),
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    assert!(cx.has_text("Other"), "{:?}", cx.texts());
    shared.borrow_mut().routes = vec![routed("anthropic", &["models"])];
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    changes.send(Some(Change {
        height: 10,
        keys: vec![Written::Route.key()],
    }));
    cx.run_until_parked();
    assert!(cx.has_text("Anthropic"), "{:?}", cx.texts());
    assert!(!cx.has_text("Other"), "{:?}", cx.texts());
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

fn beaten(mut view: resources::OfferView, readings: &[(&str, u64)]) -> resources::OfferView {
    view.beat = Some(resources::BeatRow {
        free: 1,
        height: 9000,
        readings: readings
            .iter()
            .map(|(name, value)| ((*name).to_owned(), *value))
            .collect(),
    });
    view
}

fn of_models(name: &str, state: resources::OfferState) -> resources::OfferView {
    let mut view = offered("models", name, 0);
    view.offer.provider = 133;
    view.offer.state = state;
    view
}

#[test]
fn accounts_read_in_their_tier_order_with_the_providers_stop_and_a_withdrawn_one_rests() {
    let home = beaten(
        of_models("home", resources::OfferState::Ready),
        &[("weekly", 20), ("stop", 90)],
    );
    let away = of_models("away", resources::OfferState::Gone);
    let mut backup = offered("zk-claude", "zk-dev-1", 0);
    backup.offer.state = resources::OfferState::Draining;
    let mut outsider = offered("zk-claude", "outsider", 0);
    outsider.admitted = false;
    outsider.offer.provider = 77;
    let offers = [home.clone(), away.clone(), backup.clone(), outsider];
    let tiers = [
        Ranked {
            kind: "model.anthropic".into(),
            provider: 39,
            tier: 1,
        },
        Ranked {
            kind: "model.anthropic".into(),
            provider: 133,
            tier: 0,
        },
    ];
    let window = || vec![outlook("7d", 100_000, at(60), None)];
    let rows = [
        row("zk-claude", "zk-dev-1", NOW, window()),
        row("models", "stray", NOW, window()),
        row("models", "home", NOW, window()),
        row("models", "away", NOW, window()),
        row("zk-claude", "outsider", NOW, window()),
        row("models", "aside", NOW, window()),
    ];
    let mut members: Vec<&AccountBudget> = rows.iter().collect();
    in_order(&mut members, &offers, &tiers, &[], NOW);
    let names: Vec<&str> = members.iter().map(|row| row.account.as_str()).collect();
    let ranked = ["home", "away", "aside", "stray", "zk-dev-1", "outsider"];
    assert_eq!(
        names, ranked,
        "an unoffered account takes its service's tier; an unadmitted offer has none"
    );
    let aside = of_models("aside", resources::OfferState::Ready);
    let offers = [home.clone(), away.clone(), backup.clone(), aside];
    let picked_aside = [Next {
        provider: ANTHROPIC.into(),
        choice: Some(resources::Choice::Takes {
            offer: resources::OfferId {
                provider: 133,
                name: "aside".into(),
            },
            rule: resources::OfferRule::MostRoom,
        }),
    }];
    let mut members: Vec<&AccountBudget> = rows.iter().collect();
    in_order(&mut members, &offers, &tiers, &picked_aside, NOW);
    let names: Vec<&str> = members.iter().map(|row| row.account.as_str()).collect();
    let next_first = ["aside", "home", "away", "stray", "zk-dev-1", "outsider"];
    assert_eq!(names, next_first, "the account Pick takes leads its tier");
    assert_eq!(stop_of(&offers, &away), Some(90), "the provider's stop");
    assert_eq!(stop_of(&offers, &backup), None, "another provider's");
    let resting = account_state(&rows[3], Some(&away), false, NOW);
    assert_eq!(resting, AccountState::Resting);
    let draining = account_state(&rows[0], Some(&backup), false, NOW);
    assert_eq!(draining, AccountState::Resting);
    let picked = account_state(&rows[2], Some(&home), true, NOW);
    assert_eq!(picked, AccountState::Next);
}

#[test]
fn the_strip_numbers_each_account_marks_its_stop_and_names_the_backup() {
    let window = |used| vec![outlook("7d", used, at(60), None)];
    let budget = report(vec![
        row("zk-claude", "zk-dev-1", NOW, window(400_000)),
        row("models", "home", NOW, window(200_000)),
        row("models", "away", NOW, window(910_000)),
    ]);
    let facts = vec![
        fact("zk-claude", "zk-dev-1", Some(ANTHROPIC)),
        fact("models", "home", Some(ANTHROPIC)),
        fact("models", "away", Some(ANTHROPIC)),
    ];
    let net = Net {
        budget,
        facts,
        offers: vec![
            beaten(
                of_models("home", resources::OfferState::Ready),
                &[("weekly", 20), ("stop", 90)],
            ),
            of_models("away", resources::OfferState::Gone),
            offered("zk-claude", "zk-dev-1", 0),
        ],
        ranks: vec![(39, 1)],
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let shown = cx.texts();
    let count = |word: &str| shown.iter().filter(|text| *text == word).count();
    assert!(cx.has_text(crate::words::BUDGET_ORDER), "{shown:?}");
    assert_eq!(count("Resting"), 1, "{shown:?}");
    assert_eq!(count("weekly · stop 90%"), 2, "{shown:?}");
    assert_eq!(count("weekly"), 1, "{shown:?}");
    assert_eq!(count(crate::words::BUDGET_BACKUP), 1, "{shown:?}");
    let at = |name: &str| shown.iter().position(|text| text == name);
    let order = [at("home"), at("away"), at("zk-dev-1")];
    assert!(order.iter().all(Option::is_some), "{shown:?}");
    assert!(order.is_sorted(), "ranked order: {shown:?}");
    let asked = cx.host().requests::<Query<resources::Resources>>();
    let tiers_read = asked
        .iter()
        .filter(|query| matches!(query, resources::Query::Admission { .. }))
        .count();
    assert_eq!(tiers_read, 2, "one Admission per provider offering");
}

#[test]
fn an_offered_account_harness_never_read_shows_as_a_resting_backup_below_every_main_account() {
    let week = |used| vec![outlook("7d", used, at(60), None)];
    let budget = report(vec![
        row("models", "home", NOW, week(200_000)),
        row("models", "anthropic1-eph", NOW, week(990_000)),
    ]);
    let resting = |name: &str| {
        let mut view = offered("zk-claude", name, 0);
        view.offer.state = resources::OfferState::Gone;
        view
    };
    let net = Net {
        budget,
        facts: vec![
            fact("models", "home", Some(ANTHROPIC)),
            fact("models", "anthropic1-eph", Some(ANTHROPIC)),
        ],
        offers: vec![
            of_models("home", resources::OfferState::Ready),
            resting("zk-dev-2"),
            resting("zk-dev-1"),
        ],
        ranks: vec![(39, 1)],
        routes: vec![routed(ANTHROPIC, &["models", "zk-claude"])],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    assert!(!cx.has_text("anthropic1-eph"), "{:?}", cx.texts());
    cx.simulate_click("budget-unoffered-anthropic1-eph");
    cx.run_until_parked();
    let shown = cx.texts();
    let count = |word: &str| shown.iter().filter(|text| *text == word).count();
    assert_eq!(count("Resting"), 2, "{shown:?}");
    assert_eq!(count(crate::words::BUDGET_BACKUP), 2, "{shown:?}");
    assert!(cx.has_text("via zk-claude"), "{shown:?}");
    let at = |name: &str| shown.iter().position(|text| text == name);
    let order = [
        at("home"),
        at("anthropic1-eph"),
        at("zk-dev-1"),
        at("zk-dev-2"),
    ];
    assert!(order.iter().all(Option::is_some), "{shown:?}");
    assert!(order.is_sorted(), "backups last: {shown:?}");
}

#[test]
fn an_account_offered_on_two_services_shows_once() {
    let budget = report(vec![row(
        "zk-codex",
        "zk-dev-codex",
        NOW,
        vec![outlook("7d", 520_000, at(60), None)],
    )]);
    let lapsed = |service: &str, name: &str| {
        let mut view = offered(service, name, 0);
        view.offer.provider = 88;
        view.offer.state = resources::OfferState::Lapsed;
        view
    };
    let offers = vec![
        lapsed("codex", "zk-dev-codex"),
        offered("zk-codex", "zk-dev-codex", 0),
        lapsed("codex", "zk-dev-codex-2"),
        offered("zk-codex", "zk-dev-codex-2", 0),
    ];
    let added = offered_rows(&budget.accounts, &offers);
    let kept: Vec<(&str, &str)> = added
        .iter()
        .map(|row| (row.account.as_str(), row.service.as_str()))
        .collect();
    assert_eq!(
        kept,
        [("zk-dev-codex-2", "zk-codex")],
        "one row per account, from the offer that is taking"
    );
    let net = Net {
        budget,
        offers,
        routes: vec![routed(ANTHROPIC, &["codex", "zk-codex"])],
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let shown = cx.texts();
    let count = |word: &str| shown.iter().filter(|text| *text == word).count();
    assert_eq!(count("zk-dev-codex"), 1, "{shown:?}");
    assert_eq!(count("zk-dev-codex-2"), 1, "{shown:?}");
    assert!(!cx.has_text("via codex"), "{shown:?}");
}

#[test]
fn an_account_no_call_reaches_shows_its_offers_newest_readings() {
    let week = |used| vec![outlook("7d", used, at(60), None)];
    let budget = report(vec![
        row("models", "home", NOW, week(200_000)),
        row("zk-codex", "zk-dev-codex", NOW, week(520_000)),
    ]);
    let reset = at(60);
    let beaten = |mut view: resources::OfferView, readings: &[(&str, u64)]| {
        view.beat = Some(resources::BeatRow {
            free: 0,
            height: 9500,
            readings: readings
                .iter()
                .map(|(name, value)| ((*name).to_owned(), *value))
                .collect(),
        });
        view
    };
    let mut resting = offered("zk-claude", "zk-dev-1", 0);
    resting.offer.state = resources::OfferState::Gone;
    let claude = [
        ("five_hour", 37),
        ("five_hour_resets", reset),
        ("weekly", 98),
        ("weekly_resets", reset),
        ("stop", 90),
    ];
    let codex = [("weekly", 61), ("weekly_resets", reset)];
    let offers = vec![
        of_models("home", resources::OfferState::Ready),
        beaten(resting, &claude),
        beaten(offered("zk-codex", "zk-dev-codex", 0), &codex),
        beaten(offered("zk-claude", "zk-dev-4", 0), &[("five_hour", 7)]),
    ];
    let added = offered_rows(&budget.accounts, &offers);
    let used: Vec<(&str, Vec<u64>)> = added
        .iter()
        .map(|row| {
            let used = row.windows.iter().map(|window| window.used).collect();
            (row.account.as_str(), used)
        })
        .collect();
    let expected = [
        ("zk-dev-codex", vec![610_000]),
        ("zk-dev-4", vec![70_000]),
        ("zk-dev-1", vec![370_000, 980_000]),
    ];
    assert_eq!(
        used, expected,
        "a newer beat stands for the read, and no read at all"
    );
    let net_budget = budget.accounts.clone();
    let net = Net {
        budget,
        facts: vec![fact("models", "home", Some(ANTHROPIC))],
        offers,
        ranks: vec![(39, 1)],
        routes: vec![routed(ANTHROPIC, &["models", "zk-claude"])],
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let shown = cx.texts();
    assert!(cx.has_text("37%"), "{shown:?}");
    assert!(cx.has_text("61%"), "{shown:?}");
    assert!(
        cx.has_text("7%"),
        "a window ccs names no reset for: {shown:?}"
    );
    assert!(cx.has_text("reset not read"), "{shown:?}");
    let no_resets = beaten(offered("zk-codex", "zk-dev-codex", 0), &[("weekly", 61)]);
    let kept = offered_rows(&net_budget, &[no_resets]);
    assert!(
        kept.is_empty(),
        "a beat with no resets leaves harness's read standing"
    );
    assert!(!cx.has_text("52%"), "the older read gives way: {shown:?}");
    assert!(cx.has_text("Resting"), "{shown:?}");
}
