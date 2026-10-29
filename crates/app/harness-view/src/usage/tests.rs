use super::display::{short, took};
use super::*;

#[test]
fn a_range_splits_into_at_most_a_month_of_columns_on_whole_hours() {
    let day = Interval { from: 0, to: DAY };
    assert_eq!(day.step(), HOUR);
    assert_eq!(
        Interval {
            from: 0,
            to: 7 * DAY
        }
        .step(),
        6 * HOUR
    );
    assert_eq!(
        Interval {
            from: 0,
            to: 30 * DAY
        }
        .step(),
        DAY
    );
    assert_eq!(
        Interval {
            from: 0,
            to: 90 * DAY
        }
        .step(),
        7 * DAY
    );
    assert_eq!(
        Interval {
            from: 7 * DAY,
            to: 14 * DAY
        }
        .before(),
        Interval {
            from: 0,
            to: 7 * DAY
        }
    );
}

#[test]
fn a_span_ends_at_the_hour_after_now() {
    let now = 10 * DAY + HOUR / 2;
    assert_eq!(
        ending(Span::Day, now),
        Some(Interval {
            from: 9 * DAY + HOUR,
            to: 10 * DAY + HOUR
        })
    );
    assert_eq!(ending(Span::Custom, now), None);
    assert_eq!(ending(Span::Day, 0), None, "no head yet, no range");
}

#[test]
fn figures_read_short() {
    assert_eq!(short(9_999), "9,999");
    assert_eq!(short(152_000), "152K");
    assert_eq!(short(3_550_000), "3.55M");
    assert_eq!(took(850), "850 ms");
    assert_eq!(took(39_400), "39.4s");
    assert_eq!(took(29 * 60_000), "29m");
}
