use model::{Observation, Observations, OriginOfReading, UsageWindow};
use view::design;

use super::*;

fn known(number: u64, name: &str) -> identity_role::Known {
    identity_role::Known::from(identity_role::Profile {
        number,
        name: name.into(),
        kind: identity_role::Kind::User,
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
    let names = Names::of([known(18, "eddy")]);
    assert_eq!(title(&held), "claude-18-1");
    assert_eq!(key_name(&held), None);
    assert_eq!(added_by(18, Some(18), &names), "Added by you");
    assert_eq!(added_by(18, Some(15), &names), "Added by eddy");
    let unread = added_by(18, Some(15), &Names::empty());
    assert_eq!(unread, "Added by another account");
    held.label = Some("Eddy's Max".into());
    assert_eq!(title(&held), "Eddy's Max");
    assert_eq!(key_name(&held), Some("claude-18-1"));
}

#[test]
fn usage_nobody_read_is_said_as_unread_and_draws_no_bar() {
    let mut held = status(State::Ready);
    assert_eq!(usage_of(&held), Usage::default());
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
fn every_item_its_provider_reported_is_named_with_how_much_is_left() {
    let mut held = status(State::Ready);
    held.observations.periods = vec![
        seen("five_hour", 370_000, 3),
        seen("seven_day_fable", 120_000, 3),
        seen("seven_day_oauth_apps", 120_000, 3),
        seen("unified/1d", 250_000, 3),
        seen("code_review_rate_limit.seven_day", 10_000, 3),
        seen("extra_usage", 1_200_000, 3),
    ];
    let usage = usage_of(&held);
    let drawn: Vec<_> = usage.first.iter().chain(&usage.others).collect();
    let labels: Vec<&str> = drawn.iter().map(|bar| bar.called.as_str()).collect();
    assert_eq!(
        labels,
        [
            "5 hours",
            "7 days, Fable",
            "7 days, Oauth apps",
            "unified · 1d",
            "code_review_rate_limit · 7 days",
            "extra_usage"
        ]
    );
    let at = moment(NOON + HOUR, NOON);
    assert_eq!(drawn[0].left, 630_000);
    assert_eq!(drawn[0].named(), format!("5 hours · resets {at}"));
    assert_eq!(drawn[0].told(), format!("5 hours · 63% left · resets {at}"));
    assert_eq!(window("10080_minutes"), "7 days");
    assert_eq!(window("1440_minutes"), "1 day");
    assert_eq!(window("90_minutes"), "90 minutes");
}

#[test]
fn an_item_stands_as_of_the_time_its_account_was_told_and_one_model_has_no_reset_of_says_so() {
    let mut held = status(State::Ready);
    held.observations.periods = vec![seen("five_hour", 370_000, 3), seen("seven_day", 10_000, 3)];
    held.observations.periods[1].window.reset = 0;
    assert!(usage_of(&held).past.is_empty());
    held.as_of = NOON + 2 * HOUR;
    let said = usage_of(&held);
    assert_eq!(
        said.first.as_ref().map(OneLimit::named).as_deref(),
        Some("7 days · reset time unknown")
    );
    assert!(said.others.is_empty());
    assert_eq!(said.past.len(), 1, "{:?}", said.past);
}

#[test]
fn what_is_left_is_told_by_the_item_an_account_runs_out_of_first() {
    let mut held = status(State::Ready);
    assert_eq!(Left::of(&held), Left::default());
    held.observations.periods = vec![
        seen("five_hour", 370_000, 3),
        seen("seven_day", 120_000, 3),
        seen("seven_day_fable", FULL, 3),
    ];
    let left = Left::of(&held);
    let whole_minute = |at: u64| at - at % MINUTE;
    assert_eq!(
        left.part,
        Some(630_000),
        "an item of one model is not the account's"
    );
    assert_eq!(
        left.fills.as_ref().map(|at| at.at),
        Some(whole_minute(NOON + HOUR))
    );
    assert_eq!(left.back, None);
    held.restricted_until = Some(NOON + 5 * HOUR);
    let left = Left::of(&held);
    let back = left.back.expect("when it is back");
    assert_eq!(back.at, whole_minute(NOON + 5 * HOUR));
    assert_eq!(left.fills, Some(back));
    held.account.state = State::Lapsed("revoked".into());
    assert_eq!(Left::of(&held).back, None, "no time brings it back");
}

#[test]
fn the_clock_turns_a_word_at_the_soonest_time_still_to_come() {
    let mut held = status(State::Ready);
    assert_eq!(turns_at(&held), None);
    held.observations.periods = vec![seen("five_hour", 370_000, 3), seen("seven_day", 1, 3)];
    held.observations.periods[1].window.reset = 0;
    held.restricted_until = Some(u64::MAX);
    let soonest = turns_at(&held).expect("the reset");
    assert!((NOON + HOUR..NOON + HOUR + MINUTE).contains(&soonest));
    held.as_of = NOON + HOUR;
    assert_eq!(turns_at(&held), None);
}

#[test]
fn a_reading_says_when_it_was_read_and_whether_the_account_was_used_since() {
    let mut held = status(State::Ready);
    held.observations.periods = vec![seen("primary_window", 0, 3), seen("secondary_window", 0, 3)];
    let at = design::moment(NOON - HOUR, NOON);
    assert_eq!(usage_of(&held).read_at, Some(format!("As of {at}")));
    held.observations.last_use = Some(5);
    assert_eq!(
        usage_of(&held).read_at,
        Some(format!("As of {at} · used since"))
    );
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
    assert_eq!(unsent.stand, Stand::NotReached);
    let at = design::moment(NOON - HOUR, NOON);
    let note = format!("A call at {at} was not sent: the sign-in server did not answer");
    assert_eq!(unsent.note, Some(note));
    held.restricted_until = Some(NOON + HOUR);
    let limited = standing(&held, None, Some(&last)).stand;
    assert_eq!(limited, Stand::Limited);
}

#[test]
fn a_standing_is_one_short_word_and_a_limits_end_is_said_once() {
    let mut held = status(State::Ready);
    let ready = standing(&held, None, None);
    assert_eq!(
        (ready.stand.word(), ready.stand.tone()),
        ("Ready", Tone::Good)
    );
    held.restricted_until = Some(NOON + HOUR);
    held.refusal_until = Some(NOON + HOUR);
    let limited = standing(&held, None, None);
    let said = (limited.stand.word(), limited.stand.tone());
    assert_eq!(said, ("Limited", Tone::Warning));
    assert_eq!(limited.note, None);
    assert_eq!(
        Left::of(&held).back.unwrap().said,
        moment(NOON + HOUR, NOON)
    );
    let hit = Limit {
        item: Some("seven_day".into()),
        said: "the model answered 429, rate_limit_error: limited".into(),
    };
    let named = standing(&held, Some(&hit), None).note;
    assert_eq!(named, Some("7 days limit reached".to_owned()));
    held.observations.periods = vec![seen("seven_day", FULL, 3)];
    assert_eq!(standing(&held, None, None).note, None);
    let on_its_bar = standing(&held, Some(&hit), None).note;
    assert_eq!(on_its_bar.as_deref(), Some("7 days limit reached"));
    held.restricted_until = Some(u64::MAX);
    assert_eq!(standing(&held, None, None).stand, Stand::Limited);
    assert!(standing(&held, None, None).note.is_some());
    let revoked = "the model answered 401, authentication_error";
    let lapsed = standing(&status(State::Lapsed(revoked.into())), None, None);
    assert_eq!(lapsed.stand.word(), "Signed out");
    assert!(!lapsed.note.unwrap_or_default().contains("401"));
    let failed = standing(&status(State::Failed("no slot".into())), None, None);
    let waiting = standing(&status(State::Waiting), None, None);
    assert_eq!(failed.stand.word(), "Not running");
    assert_eq!(waiting.stand.word(), "Waiting");
}

#[test]
fn a_node_is_called_by_whom_it_belongs_to_with_its_name_beside() {
    let key = [0x0c, 0x6f].repeat(16);
    let theirs = "0c6f0c6f…0c6f".to_owned();
    assert_eq!(
        node(&key, Some("orthory"), false, true),
        (
            "orthory's computer".to_owned(),
            Some(format!("{theirs} · connected computer"))
        )
    );
    assert_eq!(
        node(&key, Some("orthory"), true, false),
        ("Your computer".to_owned(), Some("4188 29D3".to_owned()))
    );
    assert_eq!(node(&key, None, false, false), (theirs, None));
}

#[test]
fn reset_windows_still_say_when_but_no_longer_limit_the_account() {
    let mut held = status(State::Ready);
    held.observations.periods = vec![seen("five_hour", FULL, 3)];
    held.as_of += 2 * HOUR;
    let usage = usage_of(&held);
    assert!(usage.first.is_none());
    assert!(usage.past[0].ends_with("No reading since."));
    let left = Left::of(&held);
    assert_eq!(left.part, Some(ALL_OF_IT));
    assert_eq!(left.fills, None);
}
