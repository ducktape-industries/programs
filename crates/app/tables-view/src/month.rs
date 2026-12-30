//! A month as its calendar shows it: whole weeks from a Monday, the days before and after it too.
use std::ops::Range;

use tables_contract::Cell;
use tables_contract::day::{Date, weekday};

use crate::arranged::Arranged;

pub(crate) const A_WEEK: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Month {
    pub(crate) year: i32,
    pub(crate) month: u32,
    /// The Monday it is shown from.
    from: i32,
    pub(crate) weeks: usize,
}

impl Month {
    /// The month a day is in.
    pub(crate) fn of(day: i32) -> Month {
        let date = Date::of(day);
        let first = day - (date.day as i32 - 1);
        let next = Date { day: 1, ..date }.months_on(1).and_then(Date::count);
        let days = next.map_or(31, |next| next - first);
        let before = weekday(first) as i32;
        Month {
            year: date.year,
            month: date.month,
            from: first - before,
            weeks: ((before + days) as usize).div_ceil(A_WEEK),
        }
    }

    pub(crate) fn first(&self) -> i32 {
        let first = Date {
            year: self.year,
            month: self.month,
            day: 1,
        };
        first.count().unwrap_or(self.from)
    }

    /// The first day of the month that is so many further on.
    pub(crate) fn turned(&self, months: i64) -> i32 {
        let to = Date::of(self.first()).months_on(months);
        to.and_then(Date::count).unwrap_or(self.first())
    }

    /// The days it is shown with.
    pub(crate) fn days(&self) -> Range<i32> {
        self.from..self.from + (self.weeks * A_WEEK) as i32
    }

    pub(crate) fn holds(&self, day: i32) -> bool {
        let date = Date::of(day);
        (date.year, date.month) == (self.year, self.month)
    }

    /// The rows of each of its days, by where they stand among all that are found.
    pub(crate) fn rows(&self, arranged: &Arranged) -> Vec<Range<usize>> {
        let days = self.days();
        let mut rows = vec![0..0; days.len()];
        for head in &arranged.heads {
            let Cell::Day(day) = head.is else {
                continue;
            };
            if let Some(at) = days.clone().position(|shown| shown == day.day) {
                rows[at] = head.of.clone();
            }
        }
        rows
    }
}
