use model::{Observation, Observations, OriginOfReading, UsageWindow};

use super::*;

fn face(number: u64, name: &str) -> identity::Face {
    identity::Face::from(identity::Profile {
        number,
        name: name.into(),
        kind: identity::Kind::User,
    })
}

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
    let mut held = Told::of(status(State::Ready), None, None);
    let names = Names::of([face(18, "eddy")]);
    assert_eq!(title(&held), "claude-18-1");
    assert_eq!(key_name(&held), None);
    assert_eq!(added_by(&held, Some(18), &names), "Added by you");
    assert_eq!(added_by(&held, Some(15), &names), "Added by eddy");
    let unread = added_by(&held, Some(15), &Names::empty());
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
        format!("The read at {} failed.", design::moment(NOON, NOON))
    );
    held.account.kind = Kind::Key;
    assert_eq!(
        unread(&held),
        "Usage is read only for subscription sign-ins."
    );
}

#[test]
fn every_item_its_provider_reported_is_a_bar_named_as_the_provider_named_it() {
    let mut held = status(State::Ready);
    held.observations.periods = vec![
        seen("five_hour", 370_000, 3),
        seen("seven_day_opus", 120_000, 3),
        seen("unified/7d_oi", 250_000, 3),
        seen("code_review_rate_limit.seven_day", 10_000, 3),
        seen("extra_usage", 1_200_000, 3),
    ];
    let drawn = bars(&held);
    let labels: Vec<&str> = drawn.iter().map(|bar| bar.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "5 hours",
            "7 days, Opus",
            "unified · 7d_oi",
            "code_review_rate_limit · 7 days",
            "extra_usage"
        ]
    );
    assert_eq!(drawn[0].reading, "37% used");
    assert!(drawn[0].note.starts_with("Resets "), "{}", drawn[0].note);
    assert_eq!(
        (drawn[4].reading.as_str(), drawn[4].share),
        ("120% used", 1.0)
    );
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
    let at = design::moment(NOON - HOUR, NOON);
    assert_eq!(read_at(&held), Some(format!("As of {at}")));
    held.observations.last_use = Some(5);
    assert_eq!(read_at(&held), Some(format!("As of {at} · used since")));
}

#[test]
fn an_account_whose_last_call_was_not_sent_says_when_and_why_unless_it_is_limited() {
    let mut held = status(State::Ready);
    let last = Unreached {
        provider: "anthropic".into(),
        name: "work".into(),
        at: NOON - HOUR,
        why: "the sign-in server did not answer".into(),
    };
    let unsent = standing(&held, None, Some(&last));
    assert_eq!((unsent.word, unsent.tone), ("Not reached", Tone::Warning));
    let at = design::moment(NOON - HOUR, NOON);
    let note = format!("A call at {at} was not sent: the sign-in server did not answer");
    assert_eq!(unsent.note, Some(note));
    held.restricted_until = Some(NOON + HOUR);
    assert_eq!(standing(&held, None, Some(&last)).word, "Limited");
}

#[test]
fn a_standing_is_one_short_word_and_a_limits_end_is_said_once() {
    let words = ["Ready", "Limited", "Waiting", "Signed out", "Not running"];
    let mut held = status(State::Ready);
    let ready = standing(&held, None, None);
    assert_eq!((ready.word, ready.tone), ("Ready", Tone::Good));
    held.restricted_until = Some(NOON + HOUR);
    held.refusal_until = Some(NOON + HOUR);
    let limited = standing(&held, None, None);
    assert_eq!((limited.word, limited.tone), ("Limited", Tone::Warning));
    let until = format!("Until {}", design::moment(NOON + HOUR, NOON));
    assert_eq!(limited.note, Some(until.clone()));
    let hit = Limit {
        item: Some("seven_day".into()),
        said: "the model answered 429, rate_limit_error: limited".into(),
    };
    let named = standing(&held, Some(&hit), None).note;
    assert_eq!(named, Some(format!("7 days limit reached · {until}")));
    held.observations.periods = vec![seen("seven_day", FULL, 3)];
    assert_eq!(standing(&held, None, None).note, None);
    let on_its_bar = standing(&held, Some(&hit), None).note;
    assert_eq!(on_its_bar.as_deref(), Some("7 days limit reached"));
    held.restricted_until = Some(u64::MAX);
    assert_eq!(standing(&held, None, None).word, "Limited");
    assert!(standing(&held, None, None).note.is_some());
    let revoked = "the model answered 401, authentication_error";
    let lapsed = standing(&status(State::Lapsed(revoked.into())), None, None);
    assert_eq!(lapsed.word, "Signed out");
    assert!(!lapsed.note.unwrap_or_default().contains("401"));
    let failed = standing(&status(State::Failed("no slot".into())), None, None);
    let waiting = standing(&status(State::Waiting), None, None);
    for word in [lapsed.word, failed.word, waiting.word, limited.word] {
        assert!(words.contains(&word), "{word}");
    }
}

#[test]
fn a_node_is_called_by_whom_it_belongs_to_with_its_name_beside() {
    let key = [0x0c, 0x6f].repeat(16);
    let theirs = "0c6f0c6f…0c6f".to_owned();
    assert_eq!(
        node(&key, Some("orthory"), false, true),
        (
            "orthory's node".to_owned(),
            Some(format!("{theirs} · this app's node"))
        )
    );
    assert_eq!(
        node(&key, Some("orthory"), true, false),
        ("Your node".to_owned(), Some("4188 29D3".to_owned()))
    );
    assert_eq!(node(&key, None, false, false), (theirs, None));
}
