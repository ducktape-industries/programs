use super::*;

fn window(name: &str, used: u64, reset: u64) -> UsageWindow {
    UsageWindow {
        name: name.into(),
        used,
        reset,
    }
}

#[test]
fn a_full_window_stops_an_account_until_the_last_active_reset() {
    let windows = [
        window("five_hour", FULL_IN_MILLIONTHS, 10_000),
        window("seven_day", FULL_IN_MILLIONTHS, 20_000),
    ];
    assert_eq!(full_until(&windows, 0), Some(20_000));
    assert_eq!(full_until(&windows, 10_000), Some(20_000));
    assert_eq!(full_until(&windows, 20_000), None);
}

#[test]
fn a_part_of_an_account_is_shown_full_and_does_not_stop_the_rest() {
    let part = window("seven_day_opus", FULL_IN_MILLIONTHS, 0);
    assert!(identified(&part));
    assert_eq!(full_until(&[part], 0), None);
}

#[test]
fn a_node_reports_the_windows_of_a_length_before_any_other() {
    let page = abi::role::halo::MAX_PAGE as usize;
    let mut windows: Vec<UsageWindow> = (0..page)
        .map(|place| window(&format!("family/{place}"), 1, 0))
        .collect();
    assert_eq!(reported(windows.clone()), windows);
    windows.push(window("five_hour", 2, 0));
    let reported = reported(windows);
    assert_eq!(reported.len(), page);
    assert_eq!(reported[0].name, "five_hour");
}

#[test]
fn a_refusal_ends_at_the_account_wide_reset_or_else_at_a_spent_periods_own() {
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

#[test]
fn what_is_left_is_told_by_the_window_an_account_runs_out_of_first() {
    let told = |windows: &[UsageWindow], restricted, now| {
        let left = left(windows.iter(), restricted, now);
        left.map(|left| (left.part, left.fills))
    };
    let opus = window("seven_day_opus", FULL_IN_MILLIONTHS, 90);
    assert_eq!(told(std::slice::from_ref(&opus), None, 0), None);
    let windows = [
        window("five_hour", 370_000, 50),
        window("seven_day", 120_000, 80),
        opus,
    ];
    assert_eq!(told(&windows, None, 0), Some((630_000, Some(50))));
    assert_eq!(told(&windows, None, 50), Some((880_000, Some(80))));
    assert_eq!(told(&windows, None, 80), Some((1_000_000, None)));
    assert_eq!(told(&windows, Some(70), 0), Some((0, Some(70))));
    assert_eq!(told(&windows, Some(u64::MAX), 0), Some((0, None)));
    assert_eq!(told(&[], Some(70), 0), Some((0, Some(70))));
}
