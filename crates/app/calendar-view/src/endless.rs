//! Days that go on before those in sight and after them, a week of a month in each row, or the name of
//! one day of a list and what it holds in two: which of them are in sight, which are read, and which
//! month or day that is.
use std::ops::Range;

use view::prelude::*;
use view::{ListAlignment, ListOffset, ListScrollEvent, ListState};

use crate::Calendar;
use crate::days::{Date, Day, WEEK, date, month_grid};
use crate::held::Span;

/// Monday 1 January 1900.
const FIRST: Day = -25_567;
/// Sunday 29 December 2199, further than anybody scrolls.
const LAST: Day = 84_003;

/// How many weeks stand in sight where there is room for them: any month with the days around it.
pub(crate) const IN_SIGHT: usize = 6;
/// How many days are asked for in one question.
const TOGETHER: Day = 4 * WEEK;
/// How many past each end of the screen are read before they are scrolled to.
const AHEAD: Day = 2 * WEEK;

pub(crate) struct Endless {
    pub(crate) list: ListState,
    /// How many days stand together.
    each: Day,
    /// In how many rows they do, the last of which has what they hold.
    rows: usize,
    seen: Range<usize>,
}

/// The weeks of a month and the days of a list, each where it was left.
pub(crate) struct Rows {
    pub(crate) weeks: Endless,
    pub(crate) days: Endless,
}

impl Default for Rows {
    fn default() -> Self {
        Rows {
            weeks: Endless::of(WEEK, 1),
            days: Endless::of(1, 2),
        }
    }
}

impl Endless {
    fn of(each: Day, rows: usize) -> Endless {
        let count = ((LAST - FIRST + 1) / each) as usize * rows;
        Endless {
            list: ListState::new(count, ListAlignment::Top, px(0.)),
            each,
            rows,
            seen: 0..0,
        }
    }

    /// The row that has what a day holds.
    pub(crate) fn place_of(&self, day: Day) -> usize {
        let together = ((day.clamp(FIRST, LAST) - FIRST) / self.each) as usize;
        (together + 1) * self.rows - 1
    }

    /// The first day of those a row is of.
    pub(crate) fn day_at(&self, place: usize) -> Day {
        FIRST + (place / self.rows) as Day * self.each
    }

    /// Whether a row has what its days hold, and not their name.
    pub(crate) fn holds_what_is_on_it(&self, place: usize) -> bool {
        place % self.rows == self.rows - 1
    }

    /// Whether a row is the first in sight.
    pub(crate) fn begins_at(&self, place: usize) -> bool {
        self.seen.start == place
    }

    fn has(&self, day: Day) -> bool {
        self.seen.contains(&self.place_of(day))
    }

    /// The first and the last of the days in sight.
    pub(crate) fn window(&self) -> (Day, Day) {
        let last = self.day_at(self.seen.end.saturating_sub(1));
        (self.day_at(self.seen.start), last + self.each - 1)
    }

    /// The days in sight and those just past them, by what is asked for in one question.
    pub(crate) fn near(&self) -> Vec<(Day, Day)> {
        let (first, last) = self.window();
        let part = |day: Day| (day.clamp(FIRST, LAST) - FIRST) / TOGETHER;
        let from = |part: Day| FIRST + part * TOGETHER;
        (part(first - AHEAD)..=part(last + AHEAD))
            .map(|part| (from(part), from(part + 1) - 1))
            .collect()
    }

    /// Whether a day is read before it is scrolled to.
    pub(crate) fn is_near(&self, day: Day) -> bool {
        let near = self.near();
        near.iter().any(|(from, to)| (*from..=*to).contains(&day))
    }

    /// Has the row of a day in sight, where it isn't.
    pub(crate) fn brings(&self, day: Day) {
        self.list.scroll_to_reveal_item(self.place_of(day));
    }

    /// Has what a day holds first in sight, with so many weeks or days from there on.
    fn begins_with(&mut self, day: Day, many: usize) {
        let top = self.place_of(day);
        self.list.scroll_to(ListOffset {
            item_ix: top,
            offset_in_item: px(0.),
        });
        self.seen = top..(top + many * self.rows).min(self.place_of(LAST) + 1);
    }
}

fn is_one_month(one: Day, other: Day) -> bool {
    let (one, other) = (date(one), date(other));
    (one.year, one.month) == (other.year, other.month)
}

impl Calendar {
    /// The rows that hold the days as they are looked at now, where those have no end.
    pub(crate) fn endless(&self) -> Option<&Endless> {
        match self.span() {
            Span::Month => Some(&self.rows.weeks),
            Span::Day | Span::Week if self.alone => Some(&self.rows.days),
            Span::Day | Span::Week | Span::Plan => None,
        }
    }

    /// The day the screen is of: one of the month in sight, the first of a list, else the one looked
    /// at. Where a month is shown from its first day on, the third week from the top is all its own.
    pub(crate) fn day_in_sight(&self) -> Day {
        match (self.span(), self.endless()) {
            (Span::Month, Some(weeks)) => weeks.window().0 + 2 * WEEK + WEEK / 2,
            (_, Some(days)) => days.window().0,
            (_, None) => self.day(),
        }
    }

    /// Has a day stand first, or its month from the first week on.
    pub(crate) fn begins_with(&mut self, day: Day) {
        match self.span() {
            Span::Month => self.rows.weeks.begins_with(month_grid(day), IN_SIGHT),
            _ => self.rows.days.begins_with(day, WEEK as usize),
        }
    }

    /// Brings the day that is looked at into sight. Whoever left the rows for a day of theirs finds
    /// them as they were.
    pub(crate) fn finds_its_place(&mut self) {
        let day = self.day();
        if self.endless().is_some_and(|rows| !rows.has(day)) {
            self.begins_with(day);
        }
    }

    pub(crate) fn hears_the_rows(&mut self, cx: &mut Context<Self>) {
        let weeks = cx.listener(|view: &mut Calendar, event: &ListScrollEvent, _, cx| {
            view.rows_moved(|view| &mut view.rows.weeks, event, cx);
        });
        self.rows.weeks.list.set_scroll_handler(weeks);
        let days = cx.listener(|view: &mut Calendar, event: &ListScrollEvent, _, cx| {
            view.rows_moved(|view| &mut view.rows.days, event, cx);
        });
        self.rows.days.list.set_scroll_handler(days);
    }

    /// The rows were scrolled: the month that is in sight now is the one looked at, or the day a list
    /// begins with.
    fn rows_moved(
        &mut self,
        rows: fn(&mut Calendar) -> &mut Endless,
        event: &ListScrollEvent,
        cx: &mut Context<Self>,
    ) {
        let seen = event.visible_range.clone();
        let rows = rows(self);
        if seen.is_empty() | (seen == rows.seen) {
            return;
        }
        rows.seen = seen;
        let shown = self.day_in_sight();
        let looked_at = match self.span() {
            Span::Month if is_one_month(shown, self.day()) => self.day(),
            Span::Month if is_one_month(shown, self.today) => self.today,
            Span::Month => {
                let first = Date {
                    day: 1,
                    ..date(shown)
                };
                first.number()
            }
            _ => shown,
        };
        if looked_at != self.day() {
            self.at = Some(looked_at).filter(|day| *day != self.today);
            self.visits.settle(self.where_it_stands(), cx);
        }
        self.read_days(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::days::{At, monday, written};

    fn day(text: &str) -> Day {
        At::read(text).unwrap().day
    }

    #[test]
    fn the_rows_go_from_a_monday_to_a_sunday() {
        assert_eq!(
            (monday(FIRST), written(FIRST)),
            (FIRST, "1900-01-01".into())
        );
        assert_eq!(monday(LAST + 1), LAST + 1);
        let weeks = Endless::of(WEEK, 1);
        assert_eq!(weeks.day_at(weeks.place_of(LAST)), LAST + 1 - WEEK);
    }

    #[test]
    fn the_name_of_a_day_is_the_row_before_what_it_holds() {
        let (days, monday) = (Endless::of(1, 2), day("2027-02-01"));
        let place = days.place_of(monday);
        let row = |place: usize| (days.day_at(place), days.holds_what_is_on_it(place));
        assert_eq!(row(place - 2), (monday - 1, true));
        assert_eq!(row(place - 1), (monday, false));
        assert_eq!(row(place), (monday, true));
    }

    #[test]
    fn every_month_has_its_third_week_to_itself_where_it_begins_the_rows() {
        let mut weeks = Endless::of(WEEK, 1);
        let mut first = date(day("2026-01-31"));
        for _ in 0..48 {
            first = first.months_later(1);
            weeks.begins_with(month_grid(first.number()), IN_SIGHT);
            let third = weeks.window().0 + 2 * WEEK + WEEK / 2;
            assert!(is_one_month(third, first.number()), "{first:?}");
            assert!(weeks.has(first.number()));
        }
    }

    #[test]
    fn what_is_near_is_asked_for_by_the_same_days_wherever_the_rows_stand() {
        for mut rows in [Endless::of(WEEK, 1), Endless::of(1, 2)] {
            rows.begins_with(day("2027-02-01"), 6);
            let near = rows.near();
            let (first, last) = rows.window();
            assert_eq!(written(first), "2027-02-01");
            assert!(near[0].0 <= first - AHEAD);
            assert!(near[near.len() - 1].1 >= last + AHEAD);
            rows.seen = rows.seen.start + 1..rows.seen.end + 1;
            let shared = rows.near().iter().filter(|one| near.contains(one)).count();
            assert!(shared >= near.len() - 1);
        }
    }

    #[test]
    fn no_day_is_past_the_first_row_or_the_last() {
        for mut rows in [Endless::of(WEEK, 1), Endless::of(1, 2)] {
            for far in ["1600-05-01", "2400-05-01"] {
                rows.begins_with(day(far), 6);
                assert!(rows.near().iter().all(|(from, to)| from < to));
            }
        }
    }
}
