//! The weeks of a month, which go on before it and after it: which of them are in sight, and so which
//! month that is.
use std::ops::Range;

use view::prelude::*;
use view::{ListAlignment, ListOffset, ListScrollEvent, ListState};

use crate::Calendar;
use crate::days::{Date, Day, WEEK, date, month_grid};
use crate::held::Span;

/// Monday 1 January 1900.
const FIRST: Day = -25_567;
/// To the end of 2199, further than anybody scrolls.
const COUNT: usize = 15_653;

/// How many stand in sight where there is room for them: any month with the days around it.
pub(crate) const IN_SIGHT: usize = 6;
/// How many are asked for in one question.
const TOGETHER: usize = 4;
/// How many past each end of the screen are read before they are scrolled to.
const AHEAD: usize = 2;

pub(crate) struct Weeks {
    pub(crate) list: ListState,
    seen: Range<usize>,
}

impl Default for Weeks {
    fn default() -> Self {
        Weeks {
            list: ListState::new(COUNT, ListAlignment::Top, px(0.)),
            seen: 0..0,
        }
    }
}

fn place_of(day: Day) -> usize {
    let week = (day - FIRST).div_euclid(WEEK).max(0) as usize;
    week.min(COUNT - 1)
}

/// The Monday a week begins with.
pub(crate) fn monday_at(place: usize) -> Day {
    FIRST + place as Day * WEEK
}

fn is_one_month(one: Day, other: Day) -> bool {
    let (one, other) = (date(one), date(other));
    (one.year, one.month) == (other.year, other.month)
}

impl Weeks {
    /// A day of the month in sight, that of the third week from the top: where a month is shown from
    /// its first day on, that week is all its own.
    fn day(&self) -> Day {
        monday_at(self.seen.start) + 2 * WEEK + WEEK / 2
    }

    fn has(&self, day: Day) -> bool {
        self.seen.contains(&place_of(day))
    }

    /// The first and the last of the days in sight.
    pub(crate) fn window(&self) -> (Day, Day) {
        (monday_at(self.seen.start), monday_at(self.seen.end) - 1)
    }

    /// The days in sight and those just past them, by what is asked for in one question.
    pub(crate) fn near(&self) -> Vec<(Day, Day)> {
        let first = self.seen.start.saturating_sub(AHEAD) / TOGETHER;
        let last = (self.seen.end + AHEAD).min(COUNT).div_ceil(TOGETHER);
        let from = |part: usize| monday_at(part * TOGETHER);
        (first..last)
            .map(|part| (from(part), from(part + 1) - 1))
            .collect()
    }

    /// Whether a week is read before it is scrolled to.
    pub(crate) fn is_near(&self, monday: Day) -> bool {
        let near = self.near();
        near.iter()
            .any(|(from, to)| (*from..=*to).contains(&monday))
    }

    /// Has the week of a day in sight, where it isn't.
    pub(crate) fn brings(&self, day: Day) {
        self.list.scroll_to_reveal_item(place_of(day));
    }

    /// Has the month of a day stand from its first week on.
    pub(crate) fn shows(&mut self, day: Day) {
        let top = place_of(month_grid(day));
        self.list.scroll_to(ListOffset {
            item_ix: top,
            offset_in_item: px(0.),
        });
        self.seen = top..(top + IN_SIGHT).min(COUNT);
    }
}

impl Calendar {
    /// A day of the month that is shown, else the one that is looked at.
    pub(crate) fn month_shown(&self) -> Day {
        match self.span() {
            Span::Month => self.weeks.day(),
            Span::Day | Span::Week | Span::Plan => self.day(),
        }
    }

    /// Brings the day that is looked at into sight. Whoever left the weeks for a day of theirs finds
    /// them as they were.
    pub(crate) fn shows_the_month(&mut self) {
        if (self.span() == Span::Month) & !self.weeks.has(self.day()) {
            self.weeks.shows(self.day());
        }
    }

    /// The weeks were scrolled: the month that is in sight now is the one looked at.
    pub(crate) fn weeks_moved(
        &mut self,
        event: &ListScrollEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let seen = event.visible_range.clone();
        if seen.is_empty() | (seen == self.weeks.seen) {
            return;
        }
        self.weeks.seen = seen;
        let shown = self.weeks.day();
        if !is_one_month(shown, self.day()) {
            let first = Date {
                day: 1,
                ..date(shown)
            };
            self.at = Some(first.number()).filter(|_| !is_one_month(shown, self.today));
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
    fn every_month_is_the_one_in_sight_once_it_is_shown() {
        assert_eq!(monday(FIRST), FIRST);
        assert_eq!(written(FIRST), "1900-01-01");
        let mut weeks = Weeks::default();
        let mut first = date(day("2026-01-31"));
        for _ in 0..48 {
            first = first.months_later(1);
            weeks.shows(first.number());
            assert!(is_one_month(weeks.day(), first.number()), "{first:?}");
            assert!(weeks.has(first.number()));
        }
    }

    #[test]
    fn what_is_near_is_asked_for_by_the_same_days_wherever_the_weeks_stand() {
        let mut weeks = Weeks::default();
        weeks.shows(day("2027-02-10"));
        let near = weeks.near();
        let (first, last) = weeks.window();
        assert_eq!(
            (written(first), written(last)),
            ("2027-02-01".into(), "2027-03-14".into())
        );
        assert!(near[0].0 <= first - 2 * WEEK);
        assert!(near[near.len() - 1].1 >= last + 2 * WEEK);
        weeks.seen = weeks.seen.start + 1..weeks.seen.end + 1;
        let shared = weeks.near().iter().filter(|one| near.contains(one)).count();
        assert!(shared >= near.len() - 1);
    }

    #[test]
    fn no_day_is_past_the_first_week_or_the_last() {
        let mut weeks = Weeks::default();
        for far in ["1600-05-01", "2400-05-01"] {
            weeks.shows(day(far));
            assert!(weeks.near().iter().all(|(from, to)| from < to));
        }
    }
}
