//! A month, and those before it and after it under one hand.
use super::made::shown;
use super::*;
use crate::days::{At, Day, WEEK};
use crate::weeks::monday_at;

fn day(text: &str) -> Day {
    At::read(text).expect("a day").day
}

/// The weeks are scrolled until the one that begins on this Monday is the first in sight.
fn scrolls_to(cx: &mut TestAppContext, monday: &str) {
    let place = ((day(monday) - monday_at(0)) / WEEK) as usize;
    cx.simulate_range("calendar-weeks", place..place + 6);
    cx.run_until_parked();
}

fn asked(cx: &TestAppContext) -> Vec<(Day, Day)> {
    let asked = cx.host().requests::<Asked<Contract>>().into_iter();
    let days = asked.filter_map(|asked| match asked {
        Query::Days { from, to, .. } => Some((day(&from), day(&to))),
        _ => None,
    });
    days.collect()
}

fn stocktaking() -> Net {
    let item = shown("Stocktaking", "2027-06-16 09:00", "2027-06-16 10:00");
    Net::of(vec![item])
}

#[test]
fn a_month_goes_on_into_the_months_after_it_and_before_it() {
    let mut cx = month_of(stocktaking());
    says(&cx, "February 2027");
    says_no(&cx, "Stocktaking");
    scrolls_to(&mut cx, "2027-06-07");
    says(&cx, "June 2027");
    says(&cx, "Stocktaking");
    says(&cx, "1 Jul");
    press(&mut cx, "calendar-ahead");
    says(&cx, "July 2027");
    scrolls_to(&mut cx, "2026-11-30");
    says(&cx, "December 2026");
    press(&mut cx, "calendar-today");
    says(&cx, "February 2027");
}

#[test]
fn a_month_reads_the_weeks_near_the_screen_and_none_of_them_twice() {
    let mut cx = month_of(stocktaking());
    for monday in ["2027-02-08", "2027-02-15", "2027-02-22", "2027-03-01"] {
        scrolls_to(&mut cx, monday);
    }
    // what a week showed before the month came is asked for by its own days
    let of_weeks = asked(&cx).into_iter().filter(|(from, to)| to - from > WEEK);
    let mut of_weeks: Vec<(Day, Day)> = of_weeks.collect();
    let count = of_weeks.len();
    of_weeks.sort_unstable();
    of_weeks.dedup();
    assert_eq!(of_weeks.len(), count);
    let last = of_weeks.last().expect("the weeks were read").1;
    assert!(last < day("2027-06-01"), "{of_weeks:?}");
}

#[test]
fn a_week_that_is_not_read_yet_does_not_look_free() {
    let mut cx = month_of(stocktaking());
    cx.host().never::<Asked<Contract>>();
    scrolls_to(&mut cx, "2027-06-07");
    says(&cx, "June 2027");
    let comes = format!("calendar-week-{}-coming", day("2027-06-14"));
    assert!(cx.find(&comes).is_some());
    says_no(&cx, "Stocktaking");
}

#[test]
fn a_day_of_a_month_and_the_way_back_leave_the_weeks_where_they_stood() {
    let mut cx = month_of(stocktaking());
    scrolls_to(&mut cx, "2027-05-24");
    says(&cx, "June 2027");
    press(&mut cx, &format!("calendar-day-{}", day("2027-06-16")));
    says(&cx, "Wednesday 16 June");
    press(&mut cx, "calendar-by-month");
    says(&cx, "June 2027");
    assert!(
        cx.find(&format!("calendar-week-{}", day("2027-05-24")))
            .is_some()
    );
}
