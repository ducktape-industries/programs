use model::{Account, Observations, UsageWindow};

use super::*;

const NOON: u64 = 1_790_000_000_000;
const HOUR: u64 = 3_600_000;

fn status(state: State) -> AccountStatus {
    AccountStatus {
        account: Account {
            provider: "anthropic".into(),
            name: "claude-18-1".into(),
            node: vec![0x0c, 0x6f, 0x44],
            base: "https://api.anthropic.com".into(),
            kind: Kind::Grant,
            owner: 18,
            state,
        },
        registration: Some(4),
        label: None,
        as_of: NOON,
        restricted_until: None,
        refusal_until: None,
        observations: Observations::default(),
        last_check: None,
        checking: false,
        answered: 0,
        limited: 0,
    }
}

fn seen(name: &str, used: u64, revision: u64) -> Observation {
    Observation {
        window: UsageWindow {
            name: name.into(),
            used,
            reset: NOON + HOUR,
        },
        source: OriginOfReading::ProviderReply,
        at: NOON - HOUR,
        revision,
        disputed: false,
        restricts: false,
    }
}

#[test]
fn an_account_is_called_what_its_registrant_named_it_and_keeps_its_key_beside() {
    let mut held = status(State::Ready);
    assert_eq!(title(&held), "claude-18-1");
    assert_eq!(caption(&held, Some(18)), "Added by you · node 0c6f");
    held.label = Some("Eddy's Max".into());
    assert_eq!(title(&held), "Eddy's Max");
    assert_eq!(
        caption(&held, Some(15)),
        "Added by account 18 · node 0c6f · claude-18-1"
    );
}

#[test]
fn usage_nobody_read_is_said_as_unread_and_draws_no_bar() {
    let mut held = status(State::Ready);
    assert!(bars(&held).is_empty());
    assert_eq!(unread(&held), "Not read yet.");
    held.checking = true;
    assert_eq!(unread(&held), "Reading it now.");
    held.checking = false;
    held.last_check = Some((NOON, Reading::Unread("its provider answered 500".into())));
    assert!(unread(&held).ends_with("failed: its provider answered 500"));
    held.account.kind = Kind::Key;
    assert_eq!(
        unread(&held),
        "Only a subscription sign-in's usage is read."
    );
}

#[test]
fn an_account_wide_window_is_a_bar_and_a_narrower_one_a_line() {
    let mut held = status(State::Ready);
    held.observations.periods = vec![
        seen("five_hour", 370_000, 3),
        seen("seven_day_opus", 120_000, 3),
    ];
    let drawn = bars(&held);
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].label, "5 hours");
    assert_eq!(drawn[0].reading, "37% used");
    assert!(drawn[0].note.starts_with("Resets "), "{}", drawn[0].note);
    let lines = narrower(&held);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("7 days, Opus: 12% used."), "{lines:?}");
}

#[test]
fn a_reading_says_where_it_came_from_and_what_happened_since() {
    let mut held = status(State::Ready);
    held.observations.periods = vec![seen("primary_window", 0, 3), seen("secondary_window", 0, 3)];
    let said = readings(&held);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("Usage read "), "{said:?}");
    assert!(
        said[0].ends_with("from a call's reply · no use since"),
        "{said:?}"
    );
    held.observations.last_use = Some(5);
    held.observations.periods[1].revision = 6;
    let said = readings(&held);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].starts_with("Primary read "), "{said:?}");
    assert!(said[0].ends_with("used since"), "{said:?}");
    assert!(said[1].ends_with("no use since"), "{said:?}");
}

#[test]
fn a_limit_says_when_it_ends_or_that_nobody_said() {
    let mut held = status(State::Ready);
    assert_eq!(standing(&held).word, "Ready");
    assert_eq!(standing(&held).tone, Tone::Good);
    held.restricted_until = Some(NOON + HOUR);
    let limited = standing(&held);
    assert!(
        limited.word.starts_with("Limited until "),
        "{}",
        limited.word
    );
    assert_eq!(limited.tone, Tone::Warning);
    held.restricted_until = Some(u64::MAX);
    let limited = standing(&held);
    assert_eq!(limited.word, "Limited");
    assert!(limited.note.is_some());
    let lapsed = standing(&status(State::Lapsed("the token URL answered 400".into())));
    assert_eq!(lapsed.word, "Sign-in lapsed");
    assert_eq!(lapsed.note.as_deref(), Some("the token URL answered 400"));
}
