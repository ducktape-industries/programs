//! Where each task's bar sits on the list's time axis: the axis the shown tasks and the picked
//! period span, a bar's start and end on it as fractions of its width, and as many ticks as the
//! width it is drawn across holds their labels and the minutes or days it spans tell apart.
use serde::{Deserialize, Serialize};

const DAY: u64 = 86_400_000;
const MINUTE: u64 = 60_000;
const MOST_TICKS: u64 = 5;

/// How far back the axis reaches: from the earliest shown task's opening, or a fixed period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Period {
    #[default]
    All,
    Month,
    Week,
    Day,
}

impl Period {
    pub const EVERY: [Period; 4] = [Period::All, Period::Month, Period::Week, Period::Day];

    pub fn word(self) -> &'static str {
        match self {
            Period::All => "All",
            Period::Month => "Month",
            Period::Week => "Week",
            Period::Day => "Day",
        }
    }

    fn reach(self) -> Option<u64> {
        match self {
            Period::All => None,
            Period::Month => Some(30 * DAY),
            Period::Week => Some(7 * DAY),
            Period::Day => Some(DAY),
        }
    }
}

/// The axis: from and to, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    pub from: u64,
    pub to: u64,
}

/// A bar on the axis: its start and end as fractions of the axis, and whether it began before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub start: f32,
    pub end: f32,
    pub cut: bool,
}

pub fn axis(openings: impl IntoIterator<Item = u64>, now: u64, period: Period) -> Axis {
    let from = match period.reach() {
        Some(reach) => now.saturating_sub(reach),
        None => openings.into_iter().min().unwrap_or(now).min(now),
    };
    let to = now.max(from + 1);
    Axis { from, to }
}

impl Axis {
    fn at(&self, time: u64) -> f32 {
        let clamped = time.clamp(self.from, self.to);
        (clamped - self.from) as f32 / (self.to - self.from) as f32
    }

    pub fn bar(&self, opened: u64, ended: Option<u64>) -> Option<Bar> {
        let end = ended.unwrap_or(self.to);
        let before_the_axis = end < self.from;
        if before_the_axis {
            return None;
        }
        Some(Bar {
            start: self.at(opened),
            end: self.at(end),
            cut: opened < self.from,
        })
    }

    pub fn slides(&self, later: u64, across: f32) -> bool {
        let span = (self.to - self.from) as f32;
        later.saturating_sub(self.to) as f32 * across.max(1.) >= span
    }

    pub fn ticks(&self, across: f32, label_w: f32) -> Vec<u64> {
        let fit = (across / label_w) as u64;
        let span = self.to - self.from;
        let unit = match self.within_a_day() {
            true => MINUTE,
            false => DAY,
        };
        let told_apart = span / unit + 1;
        let count = fit.clamp(2, MOST_TICKS).min(told_apart);
        if count < 2 {
            return Vec::new();
        }
        (0..count)
            .map(|step| self.from + span * step / (count - 1))
            .collect()
    }

    pub fn within_a_day(&self) -> bool {
        self.to - self.from <= DAY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 100 * DAY;

    #[test]
    fn all_reaches_back_to_the_earliest_shown_opening_and_a_period_reaches_back_from_now() {
        let openings = [90 * DAY, 60 * DAY, 99 * DAY];
        assert_eq!(
            axis(openings, NOW, Period::All),
            Axis {
                from: 60 * DAY,
                to: NOW
            }
        );
        assert_eq!(axis(openings, NOW, Period::Week).from, 93 * DAY);
        assert_eq!(axis(openings, NOW, Period::Day).from, 99 * DAY);
        assert_eq!(
            axis([], NOW, Period::All),
            Axis {
                from: NOW,
                to: NOW + 1
            }
        );
    }

    #[test]
    fn a_bar_runs_from_its_opening_to_its_finish_or_now_and_is_cut_where_it_began_before() {
        let axis = axis([60 * DAY], NOW, Period::All);
        let open = axis.bar(80 * DAY, None).unwrap();
        assert_eq!((open.start, open.end, open.cut), (0.5, 1.0, false));
        let finished = axis.bar(60 * DAY, Some(70 * DAY)).unwrap();
        assert_eq!((finished.start, finished.end), (0.0, 0.25));
        let week = super::axis([60 * DAY], NOW, Period::Week);
        let long = week.bar(60 * DAY, None).unwrap();
        assert_eq!((long.start, long.end, long.cut), (0.0, 1.0, true));
        assert_eq!(week.bar(60 * DAY, Some(70 * DAY)), None);
    }

    #[test]
    fn ticks_split_the_axis_evenly_from_end_to_end() {
        let axis = axis([96 * DAY], NOW, Period::All);
        let ticks = axis.ticks(1000., 100.);
        assert_eq!(ticks, [96 * DAY, 97 * DAY, 98 * DAY, 99 * DAY, NOW]);
        assert_eq!(axis.ticks(250., 100.), [96 * DAY, NOW]);
        assert!(!axis.within_a_day());
        assert!(super::axis([], NOW, Period::Day).within_a_day());
    }

    #[test]
    fn no_two_ticks_say_the_same_minute_or_day() {
        let reaching = |from: u64| Axis { from, to: NOW }.ticks(1000., 100.);
        assert!(reaching(NOW - 1).is_empty());
        assert_eq!(reaching(NOW - MINUTE), [NOW - MINUTE, NOW]);
        let two = [NOW - 2 * MINUTE, NOW - MINUTE, NOW];
        assert_eq!(reaching(NOW - 2 * MINUTE), two);
        assert_eq!(reaching(NOW - 10 * MINUTE).len(), MOST_TICKS as usize);
        assert_eq!(reaching(NOW - 2 * DAY), [NOW - 2 * DAY, NOW - DAY, NOW]);
    }

    #[test]
    fn the_axis_slides_once_its_end_has_moved_the_time_a_pixel_spans() {
        let day = axis([], NOW, Period::Day);
        let pixel = DAY / 1000;
        assert!(!day.slides(NOW + pixel - 1, 1000.));
        assert!(day.slides(NOW + pixel, 1000.));
    }
}
