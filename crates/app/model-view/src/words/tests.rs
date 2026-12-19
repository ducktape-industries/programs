use model::{Account, Observation, Observations, OriginOfReading, UsageWindow};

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
fn an_account_is_called_what_its_registrant_named_it_and_says_who_added_it_by_name() {
    let mut held = status(State::Ready);
    let names = BTreeMap::from([(18, "eddy".to_owned())]);
    assert_eq!(title(&held), "claude-18-1");
    assert_eq!(key_name(&held), None);
    assert_eq!(added_by(&held, Some(18), &names), "Added by you");
    assert_eq!(added_by(&held, Some(15), &names), "Added by eddy");
    let unread = added_by(&held, Some(15), &BTreeMap::new());
    assert_eq!(unread, "Added by another account");
    held.label = Some("Eddy's Max".into());
    assert_eq!(title(&held), "Eddy's Max");
    assert_eq!(key_name(&held), Some("claude-18-1"));
}

#[test]
fn usage_nobody_read_is_said_as_unread_and_draws_no_bar() {
    let mut held = status(State::Ready);
    assert!(bars(&held).is_empty());
    assert_eq!(read_at(&held), None);
    assert_eq!(unread(&held), "Not read yet.");
    held.checking = true;
    assert_eq!(unread(&held), "Reading it now.");
    held.checking = false;
    held.last_check = Some((NOON, Reading::Unread("its provider answered 500".into())));
    assert_eq!(
        unread(&held),
        format!("The read at {} failed.", when(NOON, NOON))
    );
    held.account.kind = Kind::Key;
    assert_eq!(
        unread(&held),
        "Usage is read only for subscription sign-ins."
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
    assert_eq!(window("10080_minutes"), "7 days");
    assert_eq!(window("1440_minutes"), "1 day");
    assert_eq!(window("90_minutes"), "90 minutes");
    held.as_of = NOON + 2 * HOUR;
    assert!(bars(&held)[0].note.ends_with(", not read since"));
}

#[test]
fn a_reading_says_when_it_was_read_and_whether_the_account_was_used_since() {
    let mut held = status(State::Ready);
    held.observations.periods = vec![seen("primary_window", 0, 3), seen("secondary_window", 0, 3)];
    let at = when(NOON - HOUR, NOON);
    assert_eq!(read_at(&held), Some(format!("As of {at}")));
    held.observations.last_use = Some(5);
    assert_eq!(read_at(&held), Some(format!("As of {at} · used since")));
}

#[test]
fn a_standing_is_one_short_word_and_a_limits_end_is_said_once() {
    let words = ["Ready", "Limited", "Waiting", "Signed out", "Not running"];
    let mut held = status(State::Ready);
    assert_eq!(
        (standing(&held).word, standing(&held).tone),
        ("Ready", Tone::Good)
    );
    held.restricted_until = Some(NOON + HOUR);
    held.refusal_until = Some(NOON + HOUR);
    let limited = standing(&held);
    assert_eq!((limited.word, limited.tone), ("Limited", Tone::Warning));
    let until = format!("Until {}", when(NOON + HOUR, NOON));
    assert_eq!(limited.note, Some(until));
    held.observations.periods = vec![seen("seven_day", FULL, 3)];
    assert_eq!(standing(&held).note, None);
    held.restricted_until = Some(u64::MAX);
    assert_eq!(standing(&held).word, "Limited");
    assert!(standing(&held).note.is_some());
    let revoked = "the model answered 401, authentication_error";
    let lapsed = standing(&status(State::Lapsed(revoked.into())));
    assert_eq!(lapsed.word, "Signed out");
    assert!(!lapsed.note.unwrap_or_default().contains("401"));
    let failed = standing(&status(State::Failed("no slot".into())));
    let waiting = standing(&status(State::Waiting));
    for word in [lapsed.word, failed.word, waiting.word, limited.word] {
        assert!(words.contains(&word), "{word}");
    }
}
