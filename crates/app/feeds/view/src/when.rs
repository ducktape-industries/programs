//! When something takes place, in the reader's words: by the reader's clock where the moment is known, and
//! else by the clock its source writes, beside the name of its zone.
use feeds_contract::When;
use view::design;

const UTC: &str = "UTC";
const MINUTE: u64 = 60_000;
const DAY: u64 = 1_440 * MINUTE;

/// A clock as the contract and the rules of calendars write it: `2027-01-07 18:00`, `20270107T180000Z`,
/// or a day alone.
struct Clock {
    year: i64,
    month: i64,
    day: i64,
    /// How far into the day it is (ms). None for a day alone.
    of_day: Option<u64>,
}

impl Clock {
    fn read(said: &str) -> Option<Self> {
        let is_a_clock = |letter: char| matches!(letter, '0'..='9' | '-' | ':' | ' ' | 'T' | 'Z');
        if !said.chars().all(is_a_clock) {
            return None;
        }
        let digits: String = said.chars().filter(char::is_ascii_digit).collect();
        let number = |from: usize, to: usize| digits.get(from..to)?.parse::<u8>().ok();
        let year: u16 = digits.get(0..4)?.parse().ok()?;
        let (month, day) = (number(4, 6)?, number(6, 8)?);
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let of_day = number(8, 10).zip(number(10, 12));
        let minutes = of_day.map(|(hour, minute)| u64::from(hour) * 60 + u64::from(minute));
        Some(Self {
            year: year.into(),
            month: month.into(),
            day: day.into(),
            of_day: minutes.map(|minutes| minutes * MINUTE),
        })
    }

    fn in_words(&self) -> String {
        design::day_of(self.year, self.month, self.day)
    }

    /// The first moment of its day, were that a day of UTC.
    fn begins(&self) -> u64 {
        let days = design::days_since_1970(self.year, self.month, self.day);
        u64::try_from(days).unwrap_or_default() * DAY
    }
}

/// The moment at which the reader's clock says what UTC's says at this one.
fn read_here_as(utc: u64) -> u64 {
    let ahead = design::local(DAY).cast_signed() - DAY.cast_signed();
    utc.saturating_add_signed(-ahead)
}

pub(crate) fn takes_place(when: &When, now: u64) -> String {
    let Some(clock) = Clock::read(&when.clock) else {
        return when.clock.clone();
    };
    let at = match (clock.of_day, when.zone.as_str()) {
        (None, _) => clock.in_words(),
        (Some(of_day), UTC) => design::moment(clock.begins() + of_day, now),
        (Some(of_day), zone) => {
            let at = design::clock(read_here_as(DAY + of_day));
            let there = format!("{} {at}", clock.in_words());
            match zone {
                "" => there,
                zone => format!("{there} {zone}"),
            }
        }
    };
    match again(&when.repeats) {
        Some(again) => format!("{at}, {again}"),
        None => at,
    }
}

/// How often it takes place again, and until when, by the rule a calendar writes.
fn again(rule: &str) -> Option<String> {
    if rule.is_empty() {
        return None;
    }
    let part = |named: &str| rule.split(';').find_map(|part| part.strip_prefix(named));
    let every = part("INTERVAL=").and_then(|every| every.parse::<u32>().ok());
    let every = every.unwrap_or(1);
    let again = match part("FREQ=") {
        Some("DAILY") => say!(again_every_days, days = every),
        Some("WEEKLY") => say!(again_every_weeks, weeks = every),
        Some("MONTHLY") => say!(again_every_months, months = every),
        Some("YEARLY") => say!(again_every_years, years = every),
        _ => say!(it_takes_place_again).to_owned(),
    };
    let until = part("UNTIL=").and_then(Clock::read);
    Some(match until {
        Some(until) => say!(again_until, again, day = until.in_words()),
        None => again,
    })
}

/// The days still to come on which, against its rule, it does not take place.
pub(crate) fn not_on(when: &When, now: u64) -> Option<String> {
    let left_out = when.left_out.iter().filter_map(|clock| Clock::read(clock));
    let ahead = left_out.filter(|clock| clock.begins() + DAY > design::local(now));
    let days: Vec<String> = ahead.map(|clock| clock.in_words()).collect();
    (!days.is_empty()).then(|| say!(not_on_days, days = days.join(", ")))
}
