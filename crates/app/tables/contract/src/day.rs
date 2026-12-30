//! Days and times of day as a table keeps them, and the ways people write them. Each is what a clock on
//! the wall says, of no zone.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

const A_DAY: u32 = 86_400;
const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const WEEKDAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// Which of two small numbers in a date is the day.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum DayOrder {
    #[default]
    DayFirst = 0,
    MonthFirst = 1,
}

/// A day, counted from 1 January 1970, and the second of it where a time was written too.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct Day {
    pub day: i32,
    pub at: Option<u32>,
}

/// A day by the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn of(day: i32) -> Date {
        let shifted = i64::from(day) + 719_468;
        let era = shifted.div_euclid(146_097);
        let of_era = shifted.rem_euclid(146_097);
        let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let from_march = (5 * of_year + 2) / 153;
        let month = match from_march < 10 {
            true => from_march + 3,
            false => from_march - 9,
        };
        Date {
            year: (year_of_era + era * 400 + i64::from(month <= 2)) as i32,
            month: month as u32,
            day: (of_year - (153 * from_march + 2) / 5 + 1) as u32,
        }
    }

    /// None where the calendar has no such day.
    pub fn count(self) -> Option<i32> {
        let in_the_calendar = [
            (1..=9999).contains(&self.year),
            (1..=12).contains(&self.month),
            self.day >= 1,
        ];
        if in_the_calendar.contains(&false) {
            return None;
        }
        (self.day <= days_in(self.year, self.month)).then(|| self.counted())
    }

    fn counted(self) -> i32 {
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let from_march = i64::from((self.month + 9) % 12);
        let of_year = (153 * from_march + 2) / 5 + i64::from(self.day) - 1;
        let of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + of_year;
        (era * 146_097 + of_era - 719_468) as i32
    }

    /// The same day `months` later, or the last one of that month where it is shorter.
    pub fn months_on(self, months: i64) -> Option<Date> {
        let count = (i64::from(self.year) * 12 + i64::from(self.month) - 1).checked_add(months)?;
        let year = i32::try_from(count.div_euclid(12)).ok()?;
        let month = count.rem_euclid(12) as u32 + 1;
        let day = self.day.min(days_in(year, month));
        (1..=9999)
            .contains(&year)
            .then_some(Date { year, month, day })
    }
}

fn days_in(year: i32, month: u32) -> u32 {
    let is_a_fourth = year % 4 == 0;
    let is_long = is_a_fourth & ((year % 100 != 0) | (year % 400 == 0));
    match month {
        2 => 28 + u32::from(is_long),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 for a Monday.
pub fn weekday(day: i32) -> u32 {
    (i64::from(day) + 3).rem_euclid(7) as u32
}

impl From<i32> for Day {
    fn from(day: i32) -> Day {
        Day { day, at: None }
    }
}

impl Day {
    /// By a clock that says so many milliseconds since 1970.
    pub fn of_ms(ms: i64) -> Day {
        let seconds = ms.div_euclid(1000);
        Day {
            day: seconds.div_euclid(i64::from(A_DAY)) as i32,
            at: Some(seconds.rem_euclid(i64::from(A_DAY)) as u32),
        }
    }

    /// Reads a date however it is written, with a time after it or without. `order` says which number
    /// is the day where both could be. A date without its year is of the year of `today`, and none
    /// where nobody says which day that is.
    pub fn read(typed: &str, order: DayOrder, today: Option<i32>) -> Option<Day> {
        let typed = typed.trim();
        let whole = date(typed, order, today).map(Day::from);
        if whole.is_some() {
            return whole;
        }
        let cuts = typed
            .char_indices()
            .filter(|(_, c)| [' ', 'T', ','].contains(c));
        for (cut, _) in cuts {
            let (before, after) = (typed[..cut].trim_end_matches(','), &typed[cut + 1..]);
            let Some(at) = time(after.trim_end_matches('Z')) else {
                continue;
            };
            if let Some(day) = date(before, order, today) {
                return Some(Day { day, at: Some(at) });
            }
        }
        None
    }
}

impl std::fmt::Display for Day {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Date { year, month, day } = Date::of(self.day);
        write!(out, "{year:04}-{month:02}-{day:02}")?;
        match self.at {
            Some(at) => write!(out, " {}", clock(at)),
            None => Ok(()),
        }
    }
}

/// `14:30`, and `14:30:05` where it has seconds.
pub fn clock(at: u32) -> String {
    let (hour, minute, second) = (at / 3600, at / 60 % 60, at % 60);
    match second {
        0 => format!("{hour:02}:{minute:02}"),
        _ => format!("{hour:02}:{minute:02}:{second:02}"),
    }
}

/// The second of the day that `14:30`, `2:30 pm` or `9am` says.
pub fn time(typed: &str) -> Option<u32> {
    let typed = typed.trim().to_ascii_lowercase();
    let typed = typed.replace("a.m", "am").replace("p.m", "pm");
    let typed = typed.trim_end_matches('.').replace('.', ":");
    let (rest, half) = match (typed.strip_suffix("am"), typed.strip_suffix("pm")) {
        (Some(rest), _) => (rest.trim_end(), Some(0)),
        (_, Some(rest)) => (rest.trim_end(), Some(12)),
        _ => (typed.as_str(), None),
    };
    let parts: Vec<&str> = rest.split(':').collect();
    let mut numbers = Vec::new();
    for part in &parts {
        let is_plain = part.bytes().all(|byte| byte.is_ascii_digit());
        let is_short = (1..=2).contains(&part.len());
        numbers.push((is_plain & is_short).then(|| part.parse::<u32>().ok())??);
    }
    let (hour, minute, second) = match (numbers.as_slice(), half) {
        ([hour], Some(_)) => (*hour, 0, 0),
        ([hour, minute], _) => (*hour, *minute, 0),
        ([hour, minute, second], _) => (*hour, *minute, *second),
        _ => return None,
    };
    let hour = match half {
        Some(half) if (1..=12).contains(&hour) => hour % 12 + half,
        Some(_) => return None,
        None => hour,
    };
    let is_a_time = (hour < 24) & (minute < 60) & (second < 60);
    is_a_time.then_some(hour * 3600 + minute * 60 + second)
}

fn starts_one_of(names: &[&str], word: &str) -> Option<usize> {
    let word = word.trim_end_matches('.');
    if word.len() < 3 {
        return None;
    }
    names.iter().position(|name| name.starts_with(word))
}

fn date(typed: &str, order: DayOrder, today: Option<i32>) -> Option<i32> {
    let folded = typed.to_lowercase();
    let marked = folded
        .replace(['\u{b144}', '\u{c6d4}'], "/")
        .replace('\u{c77c}', "");
    let is_marked = marked != folded;
    let words: Vec<&str> = marked
        .split(|c: char| c.is_whitespace() | ['/', '-', '.', ','].contains(&c))
        .filter(|word| !word.is_empty())
        .collect();
    let words = match words.split_first() {
        Some((first, rest)) if starts_one_of(&WEEKDAYS, first).is_some() => rest,
        _ => &words[..],
    };
    let this_year = today.map(|today| Date::of(today).year);
    if let Some(at) = words
        .iter()
        .position(|word| starts_one_of(&MONTHS, word).is_some())
    {
        return named(words, at, this_year);
    }
    let numbers: Option<Vec<u32>> = words.iter().map(|word| number(word)).collect();
    let numbers = numbers?;
    let of = |year: i32, month: u32, day: u32| Date { year, month, day }.count();
    let this_year = |month: u32, day: u32| of(this_year?, month, day);
    match (numbers.as_slice(), words) {
        ([year, month, day], [first, ..]) if first.len() == 4 => of(*year as i32, *month, *day),
        ([a, b, year], [_, _, last]) => {
            let year = century(last, *year)?;
            match order {
                DayOrder::DayFirst => of(year, *b, *a).or_else(|| of(year, *a, *b)),
                DayOrder::MonthFirst => of(year, *a, *b).or_else(|| of(year, *b, *a)),
            }
        }
        ([month, day], _) if is_marked => this_year(*month, *day),
        ([a, b], _) => match order {
            DayOrder::DayFirst => this_year(*b, *a),
            DayOrder::MonthFirst => this_year(*a, *b),
        },
        _ => None,
    }
}

fn number(word: &str) -> Option<u32> {
    let is_plain = word.bytes().all(|byte| byte.is_ascii_digit());
    (is_plain & (word.len() <= 4)).then(|| word.parse().ok())?
}

fn century(written: &str, year: u32) -> Option<i32> {
    match written.len() {
        4 => Some(year as i32),
        2 if year < 70 => Some(2000 + year as i32),
        2 => Some(1900 + year as i32),
        _ => None,
    }
}

fn named(words: &[&str], at: usize, this_year: Option<i32>) -> Option<i32> {
    let month = starts_one_of(&MONTHS, words[at])? as u32 + 1;
    let day_of = |word: &str| {
        let bare = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|end| word.strip_suffix(end));
        number(bare.unwrap_or(word))
    };
    let others: Vec<&str> = (words.iter().enumerate())
        .filter(|(place, _)| *place != at)
        .map(|(_, word)| *word)
        .collect();
    let (day, year) = match others.as_slice() {
        [day] => (day_of(day)?, this_year?),
        [year, day] if year.len() == 4 => (day_of(day)?, century(year, number(year)?)?),
        [day, year] => (day_of(day)?, century(year, number(year)?)?),
        _ => return None,
    };
    Date { year, month, day }.count()
}

/// The days a word stands for: one day, or a whole week, month or year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub first: i32,
    pub last: i32,
}

impl Span {
    /// Reads `today`, `today-30`, `week`, `month-1`, `year`, `2026-08` and `2026` beside every date.
    /// What leans on `today` reads as nothing where nobody says which day that is.
    pub fn read(typed: &str, order: DayOrder, today: Option<i32>) -> Option<Span> {
        let folded = typed.trim().to_lowercase();
        let relative = ["today", "week", "month", "year"]
            .into_iter()
            .find_map(|unit| Some((unit, folded.strip_prefix(unit)?.trim())));
        if let Some((unit, moved)) = relative {
            let moved = moved.replace(' ', "");
            let by: i64 = match moved.as_str() {
                "" => 0,
                moved => moved.parse().ok()?,
            };
            return Span::moved(unit, by, today?);
        }
        let parts: Vec<&str> = folded.split('-').collect();
        let whole = match parts.as_slice() {
            [year, month] if (year.len(), month.len()) == (4, 2) => {
                Span::month(number(year)? as i32, number(month)?)
            }
            [year] if year.len() == 4 => number(year).and_then(|year| Span::year(year as i32)),
            _ => None,
        };
        let day = || Day::read(typed, order, today).map(|day| Span::day(day.day));
        whole.or_else(day)
    }

    pub fn day(day: i32) -> Span {
        Span {
            first: day,
            last: day,
        }
    }

    pub fn month(year: i32, month: u32) -> Option<Span> {
        let first = Date {
            year,
            month,
            day: 1,
        };
        let last = Date {
            day: days_in(year, month),
            ..first
        };
        Some(Span {
            first: first.count()?,
            last: last.count()?,
        })
    }

    pub fn year(year: i32) -> Option<Span> {
        Some(Span {
            first: Span::month(year, 1)?.first,
            last: Span::month(year, 12)?.last,
        })
    }

    pub fn quarter(year: i32, quarter: u32) -> Option<Span> {
        Some(Span {
            first: Span::month(year, quarter * 3 + 1)?.first,
            last: Span::month(year, quarter * 3 + 3)?.last,
        })
    }

    /// The week a day is in, from its Monday.
    pub fn week(day: i32) -> Span {
        let first = day - weekday(day) as i32;
        Span {
            first,
            last: first + 6,
        }
    }

    pub fn holds(self, day: i32) -> bool {
        (self.first..=self.last).contains(&day)
    }

    fn moved(unit: &str, by: i64, today: i32) -> Option<Span> {
        let date = Date::of(today);
        let days_on = |days: i64| i32::try_from(i64::from(today).checked_add(days)?).ok();
        match unit {
            "today" => days_on(by).map(Span::day),
            "week" => days_on(by.checked_mul(7)?).map(Span::week),
            "month" => {
                let moved = date.months_on(by)?;
                Span::month(moved.year, moved.month)
            }
            _ => Span::year(date.year.checked_add(i32::try_from(by).ok()?)?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> i32 {
        let day = Date {
            year: 2026,
            month: 12,
            day: 30,
        };
        day.count().unwrap()
    }

    fn read(typed: &str) -> Option<String> {
        Day::read(typed, DayOrder::DayFirst, Some(today())).map(|day| day.to_string())
    }

    #[test]
    fn a_day_and_its_count_are_the_same_day_through_every_month_and_long_year() {
        assert_eq!(Date::of(0).count(), Some(0));
        for day in (-141_000..141_000).step_by(17) {
            assert_eq!(Date::of(day).count(), Some(day));
        }
        let gone = Date {
            year: 2026,
            month: 2,
            day: 29,
        };
        assert_eq!(gone.count(), None);
        assert_eq!(weekday(0), 3);
        assert_eq!(weekday(today()), 2);
    }

    #[test]
    fn dates_read_however_people_write_them() {
        for typed in [
            "2026-08-28",
            "2026/8/28",
            "28/08/2026",
            "28/8/26",
            "28.8.2026",
            "28 Aug 2026",
            "28 aug",
            "Aug 28, 2026",
            "August 28th",
            "Fri 28 August 2026",
            "28-Aug-26",
            "2026\u{b144} 8\u{c6d4} 28\u{c77c}",
            "8\u{c6d4} 28\u{c77c}",
            "28/8",
            "28/08",
            "08/28/2026",
        ] {
            assert_eq!(read(typed).as_deref(), Some("2026-08-28"), "{typed}");
        }
        for typed in ["31/02/2026", "soon", "12", "2026", "1/2/345", "", "Mayor"] {
            assert_eq!(read(typed), None, "{typed}");
        }
    }

    #[test]
    fn which_number_is_the_day_is_the_columns_to_say() {
        let read = |order| Day::read("3/4/2026", order, None).map(|day| day.to_string());
        assert_eq!(read(DayOrder::DayFirst).as_deref(), Some("2026-04-03"));
        assert_eq!(read(DayOrder::MonthFirst).as_deref(), Some("2026-03-04"));
    }

    #[test]
    fn a_time_after_the_date_is_kept_and_comes_back_as_it_was() {
        for (typed, says) in [
            ("2026-08-28 14:30", "2026-08-28 14:30"),
            ("2026-08-28T14:30:05Z", "2026-08-28 14:30:05"),
            ("28/08/2026, 2:30 pm", "2026-08-28 14:30"),
            ("28 Aug 2026 9am", "2026-08-28 09:00"),
        ] {
            assert_eq!(read(typed).as_deref(), Some(says), "{typed}");
            assert_eq!(read(says).as_deref(), Some(says));
        }
        assert_eq!(read("2026-08-28 25:00"), None);
    }

    #[test]
    fn times_of_day_read_and_are_written_by_the_whole_day() {
        for (typed, says) in [
            ("7:30", "07:30"),
            ("7.30 p.m.", "19:30"),
            ("12am", "00:00"),
            ("12 pm", "12:00"),
            ("23:59:59", "23:59:59"),
        ] {
            assert_eq!(time(typed).map(clock).as_deref(), Some(says), "{typed}");
        }
        for typed in ["7", "24:00", "13 pm", "7:5:3:1", "seven", ""] {
            assert_eq!(time(typed), None, "{typed}");
        }
    }

    #[test]
    fn a_word_for_a_span_moves_with_today() {
        let span = |typed: &str| {
            let span = Span::read(typed, DayOrder::DayFirst, Some(today())).unwrap();
            (
                Day::from(span.first).to_string(),
                Day::from(span.last).to_string(),
            )
        };
        let both = |first: &str, last: &str| (first.to_owned(), last.to_owned());
        assert_eq!(span("today"), both("2026-12-30", "2026-12-30"));
        assert_eq!(span("today - 30"), both("2026-11-30", "2026-11-30"));
        assert_eq!(span("today+2"), both("2027-01-01", "2027-01-01"));
        assert_eq!(span("week"), both("2026-12-28", "2027-01-03"));
        assert_eq!(span("month-10"), both("2026-02-01", "2026-02-28"));
        assert_eq!(span("year+1"), both("2027-01-01", "2027-12-31"));
        assert_eq!(span("2024-02"), both("2024-02-01", "2024-02-29"));
        assert_eq!(span("2024"), both("2024-01-01", "2024-12-31"));
        assert_eq!(span("28/08/2026"), both("2026-08-28", "2026-08-28"));
        let todays = Span::read("todays", DayOrder::DayFirst, Some(today()));
        assert_eq!(todays, None);
    }

    #[test]
    fn what_leans_on_today_reads_as_nothing_where_nobody_says_which_day_it_is() {
        for typed in [
            "today",
            "today-30",
            "month",
            "28 Aug",
            "28/8",
            "8\u{c6d4} 28\u{c77c}",
        ] {
            assert_eq!(Span::read(typed, DayOrder::DayFirst, None), None, "{typed}");
        }
        for typed in ["2026-08-28", "28 Aug 2026", "2026-08", "2026"] {
            let whole = Span::read(typed, DayOrder::DayFirst, None);
            assert!(whole.is_some(), "{typed}");
        }
    }
}
