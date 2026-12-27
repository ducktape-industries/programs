//! A moment as its service wrote it: the clock on the wall there, and the instant where the zone
//! says which one it is. What does not read as a moment stays the words it was.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct Clock {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    /// The hour and the minute, or none for a whole day.
    pub time: Option<(u8, u8)>,
}

/// `zone` is as the service names it, `UTC` or an offset such as `+13:00` among them, and empty
/// where it names none. `ms` is the instant since 1970, known where the zone is. One that `repeats`
/// is at the next date it falls on.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct When {
    pub written: String,
    pub clock: Option<Clock>,
    pub zone: String,
    pub ms: Option<u64>,
    pub repeats: bool,
}

pub const UTC: &str = "UTC";

const DAY_MS: i64 = 86_400_000;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const FOUR_CENTURIES: i64 = 146_097;
const FIRST_OF_1970: i64 = 719_468;

/// Days from 1 January 1970 to a day of the Gregorian calendar.
pub fn days_to(year: u16, month: u8, day: u8) -> i64 {
    let (month, day) = (i64::from(month), i64::from(day));
    let year = i64::from(year) - i64::from(month <= 2);
    let century = year.div_euclid(400);
    let of_the_century = year.rem_euclid(400);
    let from_march = (month + 9) % 12;
    let of_the_year = (153 * from_march + 2) / 5 + day - 1;
    let days = of_the_century * 365 + of_the_century / 4 - of_the_century / 100 + of_the_year;
    century * FOUR_CENTURIES + days - FIRST_OF_1970
}

fn day_of(days: i64) -> (u16, u8, u8) {
    let days = days + FIRST_OF_1970;
    let century = days.div_euclid(FOUR_CENTURIES);
    let left = days.rem_euclid(FOUR_CENTURIES);
    let year = (left - left / 1_460 + left / 36_524 - left / 146_096) / 365;
    let of_the_year = left - (365 * year + year / 4 - year / 100);
    let from_march = (5 * of_the_year + 2) / 153;
    let day = of_the_year - (153 * from_march + 2) / 5 + 1;
    let month = (from_march + 2) % 12 + 1;
    let year = year + century * 400 + i64::from(month <= 2);
    let small = |number: i64| u8::try_from(number).unwrap_or_default();
    (
        u16::try_from(year).unwrap_or_default(),
        small(month),
        small(day),
    )
}

impl Clock {
    pub fn is_real(&self) -> bool {
        let day_there = (1..=12).contains(&self.month) && (1..=31).contains(&self.day);
        let time_there = self
            .time
            .is_none_or(|(hour, minute)| hour < 24 && minute < 60);
        let (year, month, day) = day_of(self.days());
        day_there && time_there && (year, month, day) == (self.year, self.month, self.day)
    }

    pub fn days(&self) -> i64 {
        days_to(self.year, self.month, self.day)
    }

    /// The instant this clock would show in UTC, in ms: what an offset is taken from.
    pub fn as_utc(&self) -> i64 {
        let (hour, minute) = self.time.unwrap_or_default();
        self.days() * DAY_MS + (i64::from(hour) * 60 + i64::from(minute)) * 60_000
    }

    pub fn at(ms: u64) -> Clock {
        let ms = i64::try_from(ms).unwrap_or(i64::MAX);
        let (year, month, day) = day_of(ms.div_euclid(DAY_MS));
        let minutes = ms.rem_euclid(DAY_MS) / 60_000;
        let small = |number: i64| u8::try_from(number).unwrap_or_default();
        Clock {
            year,
            month,
            day,
            time: Some((small(minutes / 60), small(minutes % 60))),
        }
    }

    fn date(&self, this_year: u16) -> String {
        let weekday = WEEKDAYS[(self.days() + 3).rem_euclid(7) as usize];
        let month = MONTHS[usize::from(self.month.clamp(1, 12)) - 1];
        let year = match self.year == this_year {
            true => String::new(),
            false => format!(" {}", self.year),
        };
        format!("{weekday} {} {month}{year}", self.day)
    }
}

impl When {
    pub fn at(ms: u64) -> When {
        When {
            clock: Some(Clock::at(ms)),
            zone: UTC.to_owned(),
            ms: Some(ms),
            ..When::default()
        }
    }

    /// Where it stands among other moments, in ms: by its clock alone where its zone is not known.
    pub fn stands_at(&self) -> Option<u64> {
        let by_its_clock = || u64::try_from(self.clock?.as_utc()).ok();
        self.ms.or_else(by_its_clock)
    }

    pub fn is_before(&self, now: u64) -> bool {
        self.stands_at().is_some_and(|at| at < now)
    }

    /// Whether its zone is only an offset from UTC, so the clock is nobody's own and a reader is
    /// shown theirs.
    pub fn is_an_instant(&self) -> bool {
        let offset = self.zone == UTC || self.zone.starts_with(['+', '-']);
        offset && self.ms.is_some()
    }

    fn hour(&self) -> Option<String> {
        let (hour, minute) = self.clock?.time?;
        let zone = match self.is_an_instant() {
            true => format!(" {}", self.zone),
            false => String::new(),
        };
        Some(format!("{hour:02}:{minute:02}{zone}"))
    }

    fn date(&self, this_year: u16) -> Option<String> {
        Some(self.clock?.date(this_year))
    }

    /// The moment in words, its year only where it is not this one.
    pub fn said(&self, this_year: u16) -> String {
        let Some(date) = self.date(this_year) else {
            return self.written.clone();
        };
        let repeats = match self.repeats {
            true => ", repeats",
            false => "",
        };
        match self.hour() {
            Some(hour) => format!("{date}, {hour}{repeats}"),
            None => format!("{date}{repeats}"),
        }
    }

    /// How it moved from `before`, in words that name the day once where only the hour did.
    pub fn moved_from(&self, before: &When, this_year: u16) -> String {
        let same_day = self.date(this_year) == before.date(this_year);
        match (self.date(this_year), self.hour(), before.hour()) {
            (Some(date), Some(now), Some(was)) if same_day => {
                format!("{date}, now {now}. It was {was}.")
            }
            _ => format!(
                "Now {}. It was {}.",
                self.said(this_year),
                before.said(this_year)
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(year: u16, month: u8, day: u8, time: Option<(u8, u8)>) -> Clock {
        Clock {
            year,
            month,
            day,
            time,
        }
    }

    fn in_auckland(day: u8, hour: u8) -> When {
        When {
            clock: Some(clock(2027, 1, day, Some((hour, 0)))),
            zone: "Pacific/Auckland".into(),
            ..When::default()
        }
    }

    #[test]
    fn days_and_clocks_are_each_others_way_back() {
        assert_eq!(days_to(1970, 1, 1), 0);
        assert_eq!(days_to(2000, 2, 29), 11_016);
        for days in [-1, 0, 59, 60, 11_016, 20_813, 47_540] {
            let (year, month, day) = day_of(days);
            assert_eq!(days_to(year, month, day), days);
        }
        let open_day = clock(2027, 1, 7, Some((5, 0)));
        assert_eq!(Clock::at(1_799_298_000_000), open_day);
        assert_eq!(open_day.as_utc(), 1_799_298_000_000);
    }

    #[test]
    fn a_day_no_month_has_is_no_clock() {
        assert!(clock(2024, 2, 29, None).is_real());
        assert!(!clock(2026, 2, 29, None).is_real());
        assert!(!clock(2026, 13, 1, None).is_real());
        assert!(!clock(2026, 1, 1, Some((24, 0))).is_real());
    }

    #[test]
    fn a_moment_says_its_year_only_where_it_is_another() {
        let open_day = in_auckland(7, 18);
        assert_eq!(open_day.said(2027), "Thu 7 Jan, 18:00");
        assert_eq!(open_day.said(2026), "Thu 7 Jan 2027, 18:00");
        let unread = When {
            written: "next week".into(),
            ..When::default()
        };
        assert_eq!(unread.said(2027), "next week");
    }

    #[test]
    fn a_moment_that_moved_names_its_day_once_where_only_the_hour_did() {
        let was = in_auckland(14, 18);
        assert_eq!(
            in_auckland(14, 19).moved_from(&was, 2027),
            "Thu 14 Jan, now 19:00. It was 18:00."
        );
        assert_eq!(
            in_auckland(15, 18).moved_from(&was, 2027),
            "Now Fri 15 Jan, 18:00. It was Thu 14 Jan, 18:00."
        );
    }

    #[test]
    fn an_instant_says_whose_clock_it_is_on() {
        assert_eq!(
            When::at(1_799_298_000_000).said(2027),
            "Thu 7 Jan, 05:00 UTC"
        );
    }
}
