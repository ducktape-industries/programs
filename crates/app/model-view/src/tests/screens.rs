//! The page drawn from its own code, for a person's eye: every kind of account on a desktop and on a
//! phone, one of them at work, sifted, sorted and with each menu open.
use view::testing::{Screen, export_screens};

use super::*;

const DAY: u64 = 24 * HOUR;

fn read(mut account: AccountStatus, window: &str, used: u64, reset: u64) -> AccountStatus {
    let mut seen = seen(window, used);
    seen.window.reset = reset;
    account.observations.periods.push(seen);
    account
}

fn full(name: &str, label: &str, until: u64) -> AccountStatus {
    let mut full = held(name, Some(label), State::Ready);
    full.restricted_until = Some(until);
    read(full, "seven_day", 1_000_000, until)
}

fn ready(name: &str, label: &str, used: u64) -> AccountStatus {
    let account = held(name, Some(label), State::Ready);
    read(account, "seven_day", used, NOON + 6 * DAY)
}

fn owned(mut account: AccountStatus, owner: u64) -> AccountStatus {
    account.account.owner = owner;
    account
}

fn every_kind() -> Vec<AccountStatus> {
    let half = read(
        ready("claude-15-1", "work", 20_000),
        "seven_day_fable",
        1_000_000,
        NOON - DAY,
    );
    let two = read(
        ready("claude-18-3", "eddy@agent", 610_000),
        "five_hour",
        830_000,
        NOON + HOUR,
    );
    let revoked = State::Lapsed("revoked".into());
    let signed_out = held("claude-18-4", Some("eddy@hong"), revoked.clone());
    let mut openai = held("chatgpt-18-1", Some("eddy@openai"), State::Ready);
    openai.account.provider = "openai".into();
    let openai = read(openai, "10080_minutes", 250_000, NOON + 4 * DAY);
    vec![
        ready("claude-18-5", "eddy@robin", 40_000),
        owned(half, 15),
        two,
        full("claude-18-2", "eddy@duck", NOON + 2 * DAY),
        owned(full("claude-15-2", "spare", NOON + DAY), 15),
        read(signed_out, "seven_day", 1_000_000, NOON + DAY),
        owned(held("claude-15-4", None, revoked), 15),
        read(openai, "codex-spark/primary", 0, 0),
    ]
}

fn drawn(state: &str) -> TestAppContext {
    let (touch, state) = match state.strip_prefix("phone-") {
        Some(state) => (true, state),
        None => (false, state),
    };
    let accounts = match state {
        "empty" => Vec::new(),
        _ => every_kind(),
    };
    let (mut cx, _) = seated(accounts.clone());
    cx.host().handle::<Query<identity_role::Contract>>(|query| {
        let names = [
            (15, "orthory"),
            (17, "chief"),
            (18, "eddy"),
            (21, "tech"),
            (56, "reviewer"),
        ];
        let name = |number: u64| {
            let mut named = names.iter().filter(|(one, _)| *one == number);
            named.next().map_or("grace", |(_, name)| name).to_owned()
        };
        identity_role::mock::people(name, &query).ok_or_else(|| panic!("unexpected {query:?}"))
    });
    cx.host().stand::<identity_role::Contract>().moved();
    cx.simulate_touch(touch);
    cx.simulate_resize(if touch { 390. } else { 960. }, 844.);
    in_the_owners_group(&cx, true);
    cx.host().stand::<ownership_role::Contract>().moved();
    let calls: Vec<_> = [21, 56, 66, 17, 39, 21, 21, 56]
        .map(|asker| ("claude-18-5", asker))
        .into();
    answering(&cx, accounts, &calls);
    cx.host().stand::<model::Model>().moved();
    cx.run_until_parked();
    match state {
        "all" | "empty" => {}
        "limited" => tap(&mut cx, "accounts-tab-limited"),
        "left" => choose(&mut cx, "accounts-sort", "left"),
        "sorting" => drop(opens(&mut cx, "accounts-sort", "left")),
        "adders" => drop(opens(&mut cx, "accounts-adder", "anyone")),
        "menu" => drop(opens(&mut cx, "account-more-anthropic-claude-18-3", "up")),
        "none" => {
            tap(&mut cx, "accounts-tab-signed_out");
            holding(&cx, vec![ready("claude-18-5", "eddy@robin", 40_000)]);
            cx.host().stand::<model::Model>().moved();
            cx.run_until_parked();
        }
        other => panic!("no screen {other}"),
    }
    cx
}

const fn screen(name: &'static str, touch: bool, height: u32) -> Screen {
    Screen {
        name,
        state: name,
        width: if touch { 390 } else { 960 },
        height,
        touch,
    }
}

const fn all_in_a_pane(name: &'static str, width: u32) -> Screen {
    Screen {
        name,
        state: "all",
        width,
        height: 800,
        touch: false,
    }
}

const SCREENS: [Screen; 22] = [
    screen("all", false, 1100),
    all_in_a_pane("all-828", 828),
    all_in_a_pane("all-1008", 1008),
    all_in_a_pane("all-1168", 1168),
    all_in_a_pane("all-1388", 1388),
    all_in_a_pane("all-1648", 1648),
    all_in_a_pane("all-2288", 2288),
    screen("limited", false, 560),
    screen("left", false, 1100),
    screen("sorting", false, 560),
    screen("adders", false, 560),
    screen("menu", false, 780),
    screen("none", false, 420),
    screen("empty", false, 420),
    screen("phone-all", true, 1500),
    screen("phone-limited", true, 844),
    screen("phone-left", true, 1500),
    screen("phone-sorting", true, 844),
    screen("phone-adders", true, 844),
    screen("phone-menu", true, 844),
    screen("phone-none", true, 844),
    screen("phone-empty", true, 844),
];

#[test]
fn export_model_screens() {
    export_screens(
        "MODEL_SCREEN_EXPORT",
        "model-screens",
        &SCREENS,
        drawn,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}

#[test]
fn every_screen_opens() {
    for screen in SCREENS {
        assert!(!drawn(screen.state).texts().is_empty(), "{}", screen.name);
    }
}
