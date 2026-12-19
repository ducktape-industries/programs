#[test]
fn a_claude_logins_usage_reads_each_window_in_millionths_with_its_reset() {
    use super::{Source, windows_of};
    let answered = br#"{"five_hour":{"utilization":7.0,"resets_at":"2026-11-28T06:00:00.446826+00:00"},"seven_day":{"utilization":1.0,"resets_at":"2026-12-05T01:00:00Z"},"seven_day_opus":null}"#;
    let windows = windows_of(Source::ClaudeLogin, 200, answered).unwrap();
    let read: Vec<(&str, u64, u64)> = windows
        .iter()
        .map(|window| (window.name.as_str(), window.used, window.reset))
        .collect();
    assert_eq!(
        read,
        [
            ("five_hour", 70_000, 1_795_845_600_446),
            ("seven_day", 10_000, 1_796_432_400_000)
        ]
    );
    let refused = windows_of(Source::ClaudeLogin, 429, b"rate_limited").unwrap_err();
    assert!(refused.contains("answered 429"), "{refused}");
}

#[test]
fn a_chatgpt_logins_usage_reads_its_windows_from_rate_limit() {
    use super::{Source, windows_of};
    let answered = br#"{"plan_type":"plus","rate_limit":{"allowed":true,"primary_window":{"used_percent":42,"limit_window_seconds":604800,"reset_at":1796300000},"secondary_window":{"used_percent":0,"limit_window_seconds":0}}}"#;
    let windows = windows_of(Source::ChatGptLogin, 200, answered).unwrap();
    let read: Vec<(&str, u64, u64)> = windows
        .iter()
        .map(|window| (window.name.as_str(), window.used, window.reset))
        .collect();
    assert_eq!(read, [("seven_day", 420_000, 1_796_300_000_000)]);
    assert!(super::account_wide(&windows[0]));
    let unmeasured = br#"{"rate_limit":{"primary_window":{"used_percent":3,"reset_at":10}}}"#;
    assert!(windows_of(Source::ChatGptLogin, 200, unmeasured).is_err());
    assert!(windows_of(Source::ChatGptLogin, 200, b"{}").is_err());
}

#[test]
fn an_rfc_3339_time_reads_as_unix_milliseconds_whatever_its_offset() {
    use super::unix_ms;
    assert_eq!(unix_ms("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(unix_ms("2026-11-28T06:00:00Z"), Some(1_795_845_600_000));
    assert_eq!(
        unix_ms("2026-11-28T15:00:00+09:00"),
        Some(1_795_845_600_000)
    );
    assert_eq!(
        unix_ms("2000-02-29T12:00:00.5-01:30"),
        Some(951_825_600_500 + 5_400_000)
    );
    assert_eq!(unix_ms("28 Nov 2026"), None);
}

#[test]
fn a_full_window_stops_a_login_until_the_last_active_reset() {
    use super::{Source, full_until, windows_of};
    let body = br#"{"rate_limit":{"primary_window":{"used_percent":100,"limit_window_seconds":18000,"reset_at":10},"secondary_window":{"used_percent":100,"limit_window_seconds":604800,"reset_at":20}}}"#;
    let windows = windows_of(Source::ChatGptLogin, 200, body).unwrap();
    assert_eq!(full_until(&windows, 0), Some(20_000));
    assert_eq!(full_until(&windows, 10_000), Some(20_000));
    assert_eq!(full_until(&windows, 20_000), None);
}

#[test]
fn missing_windows_are_not_evidence_that_a_login_can_answer() {
    use super::{Source, windows_of};
    assert!(windows_of(Source::ClaudeLogin, 200, b"{}").is_err());
    assert!(windows_of(Source::ChatGptLogin, 200, br#"{"rate_limit":{}}"#).is_err());
}

#[test]
fn family_windows_are_shown_but_do_not_limit_the_account() {
    use super::{Source, full_until, windows_of};
    let body = br#"{"seven_day_opus":{"utilization":100},"seven_day_sonnet":{"utilization":12}}"#;
    let windows = windows_of(Source::ClaudeLogin, 200, body).unwrap();
    assert_eq!(windows[0].name, "seven_day_opus");
    assert_eq!(full_until(&windows, 0), None);
}

#[test]
fn a_refusal_ends_at_the_account_wide_reset_or_else_at_a_spent_periods_own() {
    use super::refused_until;
    let window = |name: &str, used: u64, reset: u64| crate::UsageWindow {
        name: name.into(),
        used,
        reset,
    };
    let opus = window("unified/opus", 1_000_000, 50);
    assert_eq!(refused_until(std::slice::from_ref(&opus), 0), Some(50));
    assert_eq!(refused_until(std::slice::from_ref(&opus), 50), None);
    let both = [window("five_hour", 1_000_000, 20), opus];
    assert_eq!(refused_until(&both, 0), Some(20));
    assert_eq!(
        refused_until(&[window("unified/opus", 999_999, 50)], 0),
        None
    );
    assert_eq!(
        refused_until(&[window("unified/opus", 1_000_000, 0)], 0),
        None
    );
}
