//! Dates and clocks as the program writes them, `2027-02-04 15:00`, taken apart: a day counted from
//! 1970 and a minute of it. No zone comes into it, since every clock that is read here is one
//! zone's already.

/// Days since the first of January 1970.
pub(crate) type Day = i32;

/// Minutes since the start of a day.
pub(crate) type Minute = i32;

pub(crate) const HOUR: Minute = 60;
pub(crate) const FULL: Minute = 24 * HOUR;
pub(crate) const WEEK: Day = 7;

const BEFORE_1970: i64 = 719_468;
const ERA_DAYS: i64 = 146_097;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Date {
    pub(crate) year: i32,
    pub(crate) month: u32,
    pub(crate) day: u32,
}

/// A clock, or a whole day where it has no minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct At {
    pub(crate) day: Day,
    pub(crate) minute: Option<Minute>,
}

pub(crate) fn date(day: Day) -> Date {
    let shifted = i64::from(day) + BEFORE_1970;
    let era = shifted.div_euclid(ERA_DAYS);
    let of_era = shifted.rem_euclid(ERA_DAYS);
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = (month_from_march + 2) % 12 + 1;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Date {
        year: year as i32,
        month: month as u32,
        day: day as u32,
    }
}

impl Date {
    pub(crate) fn number(self) -> Day {
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let of_era = year.rem_euclid(400);
        let from_march = (i64::from(self.month) + 9) % 12;
        let of_year = (153 * from_march + 2) / 5 + i64::from(self.day) - 1;
        let days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
        (era * ERA_DAYS + days - BEFORE_1970) as Day
    }

    /// The first of a month so many months later.
    pub(crate) fn months_later(self, months: i32) -> Date {
        let of_year = self.month as i32 - 1 + months;
        Date {
            year: self.year + of_year.div_euclid(12),
            month: of_year.rem_euclid(12) as u32 + 1,
            day: 1,
        }
    }
}

/// Which day of the week it is, Monday being 0.
pub(crate) fn weekday(day: Day) -> usize {
    (day + 3).rem_euclid(WEEK) as usize
}

pub(crate) fn is_weekend(day: Day) -> bool {
    weekday(day) >= 5
}

pub(crate) fn monday(day: Day) -> Day {
    day - weekday(day) as Day
}

/// The Monday the grid of a day's month begins with.
pub(crate) fn month_grid(day: Day) -> Day {
    monday(
        Date {
            day: 1,
            ..date(day)
        }
        .number(),
    )
}

pub(crate) fn written(day: Day) -> String {
    let Date { year, month, day } = date(day);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A clock as an op takes it.
pub(crate) fn clock(minute: Minute) -> String {
    format!("{:02}:{:02}", minute / HOUR, minute % HOUR)
}

impl At {
    pub(crate) fn whole(day: Day) -> At {
        At { day, minute: None }
    }

    pub(crate) fn of(day: Day, minute: Minute) -> At {
        At {
            day: day + minute.div_euclid(FULL),
            minute: Some(minute.rem_euclid(FULL)),
        }
    }

    pub(crate) fn read(text: &str) -> Option<At> {
        let (day, clock) = match text.split_once(' ') {
            Some((day, clock)) => (day, Some(clock)),
            None => (text, None),
        };
        let mut parts = day.splitn(3, '-');
        let date = Date {
            year: parts.next()?.parse().ok()?,
            month: parts.next()?.parse().ok()?,
            day: parts.next()?.parse().ok()?,
        };
        let minute = match clock {
            Some(clock) => Some(minute_of(clock)?),
            None => None,
        };
        Some(At {
            day: date.number(),
            minute,
        })
    }

    pub(crate) fn written(self) -> String {
        let day = written(self.day);
        match self.minute {
            Some(minute) => format!("{day} {}", clock(minute)),
            None => day,
        }
    }

    /// So many minutes from the start of 1970 on this clock, a whole day from its beginning.
    pub(crate) fn count(self) -> i64 {
        i64::from(self.day) * i64::from(FULL) + i64::from(self.minute.unwrap_or_default())
    }

    /// The same clock some days later, and some minutes.
    pub(crate) fn later(self, days: Day, minutes: Minute) -> At {
        match self.minute {
            Some(minute) => At::of(self.day + days, minute + minutes),
            None => At::whole(self.day + days),
        }
    }
}

fn minute_of(clock: &str) -> Option<Minute> {
    let (hour, minute) = clock.split_once(':')?;
    let (hour, minute): (Minute, Minute) = (hour.parse().ok()?, minute.parse().ok()?);
    let is_one = (0..24).contains(&hour) & (0..60).contains(&minute);
    is_one.then_some(hour * HOUR + minute)
}

/// A clock as people type it: `9`, `9:30`, `930`, `3 pm`, `3:30pm`, `15.30`, `오후 3:30`, `noon`.
pub(crate) fn typed_clock(text: &str) -> Option<Minute> {
    let text = text.trim().to_lowercase();
    if text == "noon" {
        return Some(12 * HOUR);
    }
    let marked = |marks: &[&str]| marks.iter().any(|mark| text.contains(mark));
    let is_after_noon = marked(&["pm", "p.m", as_is!("오후")]);
    let is_morning = marked(&["am", "a.m", as_is!("오전")]);
    let digits = |part: &str| -> String { part.chars().filter(char::is_ascii_digit).collect() };
    let parted = text
        .split_once([':', '.', '시'])
        .filter(|(hour, _)| !digits(hour).is_empty());
    let (hour, minute) = match parted {
        Some((hour, minute)) => (digits(hour), digits(minute)),
        None => {
            let all = digits(&text);
            let at = all
                .len()
                .checked_sub(2)
                .filter(|_| all.len() > 2)
                .unwrap_or(all.len());
            (all[..at].to_owned(), all[at..].to_owned())
        }
    };
    let hour: Minute = hour.parse().ok()?;
    let minute: Minute = match minute.is_empty() {
        true => 0,
        false => minute.parse().ok()?,
    };
    let hour = match (is_after_noon, is_morning, hour) {
        (true, _, 1..12) => hour + 12,
        (_, true, 12) => 0,
        _ => hour,
    };
    let is_one = (0..24).contains(&hour) & (0..60).contains(&minute);
    is_one.then_some(hour * HOUR + minute)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_the_date_it_was_counted_from() {
        for day in (-200_000..200_000).step_by(97) {
            assert_eq!(date(day).number(), day);
        }
        let leap = Date {
            year: 2028,
            month: 2,
            day: 29,
        };
        assert_eq!(date(leap.number()), leap);
        assert_eq!(
            date(0),
            Date {
                year: 1970,
                month: 1,
                day: 1
            }
        );
    }

    #[test]
    fn a_week_begins_on_monday_and_a_months_grid_with_the_week_of_its_first() {
        let thursday = At::read("2027-02-04").unwrap().day;
        assert_eq!(weekday(thursday), 3);
        assert_eq!(written(monday(thursday)), "2027-02-01");
        assert_eq!(written(month_grid(thursday)), "2027-02-01");
        let in_may = At::read("2027-05-20").unwrap().day;
        assert_eq!(written(month_grid(in_may)), "2027-04-26");
        assert!(is_weekend(thursday + 2) && !is_weekend(thursday + 1));
    }

    #[test]
    fn a_month_later_is_the_first_of_it() {
        let january = Date {
            year: 2027,
            month: 1,
            day: 31,
        };
        assert_eq!(written(january.months_later(1).number()), "2027-02-01");
        assert_eq!(written(january.months_later(-1).number()), "2026-12-01");
        assert_eq!(written(january.months_later(12).number()), "2028-01-01");
    }

    #[test]
    fn a_clock_is_written_as_it_was_read() {
        for text in ["2027-02-04 15:00", "2027-02-04", "2027-12-31 00:05"] {
            assert_eq!(At::read(text).unwrap().written(), text);
        }
        for text in ["", "2027-02", "2027-02-04 25:00", "tomorrow"] {
            assert_eq!(At::read(text), None);
        }
        let late = At::read("2027-02-04 23:30").unwrap();
        assert_eq!(late.later(0, 60).written(), "2027-02-05 00:30");
        assert_eq!(late.later(1, 0).written(), "2027-02-05 23:30");
    }

    #[test]
    fn a_clock_is_read_as_people_type_it() {
        let read = [
            ("9", 540),
            ("9:30", 570),
            ("930", 570),
            ("1530", 930),
            ("3 pm", 900),
            ("3:30PM", 930),
            ("12 am", 0),
            ("12pm", 720),
            ("15.30", 930),
            ("오후 3:30", 930),
            ("오후 3시", 900),
            ("noon", 720),
        ];
        for (typed, minute) in read {
            assert_eq!(typed_clock(typed), Some(minute), "{typed}");
        }
        for typed in ["", "soon", "25", "9:75"] {
            assert_eq!(typed_clock(typed), None, "{typed}");
        }
    }
}
