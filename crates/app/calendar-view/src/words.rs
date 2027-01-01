//! What the calendar says of a day, a clock, a rule and somebody's answer, beside the sentences of
//! its `pack/`.
use calendar_contract::{Answer, When};

use crate::days::{At, Date, Day, HOUR, Minute, date, monday, weekday};
use crate::places;

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    name.map_or_else(|| say!(account_number, number), str::to_owned)
}

pub(crate) fn weekday_name(day: Day) -> &'static str {
    match weekday(day) {
        0 => say!(monday),
        1 => say!(tuesday),
        2 => say!(wednesday),
        3 => say!(thursday),
        4 => say!(friday),
        5 => say!(saturday),
        _ => say!(sunday),
    }
}

pub(crate) fn weekday_short(day: Day) -> &'static str {
    match weekday(day) {
        0 => say!(mon),
        1 => say!(tue),
        2 => say!(wed),
        3 => say!(thu),
        4 => say!(fri),
        5 => say!(sat),
        _ => say!(sun),
    }
}

/// One letter for the head of a small grid.
pub(crate) fn weekday_letter(day: Day) -> String {
    weekday_short(day).chars().take(1).collect()
}

pub(crate) fn month(month: u32) -> &'static str {
    match month {
        1 => say!(january),
        2 => say!(february),
        3 => say!(march),
        4 => say!(april),
        5 => say!(may),
        6 => say!(june),
        7 => say!(july),
        8 => say!(august),
        9 => say!(september),
        10 => say!(october),
        11 => say!(november),
        _ => say!(december),
    }
}

pub(crate) fn month_and_year(day: Day) -> String {
    let Date {
        year, month: of, ..
    } = date(day);
    say!(month_year, month = month(of).to_owned(), year)
}

pub(crate) fn short_month_and_year(day: Day) -> String {
    let Date { year, month, .. } = date(day);
    say!(month_year, month = month_short(month).to_owned(), year)
}

/// `Tue 9 Feb`, beside a thing that stands somewhere else.
pub(crate) fn day_beside(day: Day) -> String {
    let Date {
        month: of,
        day: number,
        ..
    } = date(day);
    let month: String = month_short(of).to_owned();
    say!(
        weekday_day_month,
        weekday = weekday_short(day).to_owned(),
        day = number,
        month
    )
}

pub(crate) fn month_short(of: u32) -> &'static str {
    match of {
        1 => say!(jan),
        2 => say!(feb),
        3 => say!(mar),
        4 => say!(apr),
        5 => say!(may),
        6 => say!(jun),
        7 => say!(jul),
        8 => say!(aug),
        9 => say!(sep),
        10 => say!(oct),
        11 => say!(nov),
        _ => say!(dec),
    }
}

/// `Friday 5 February`, with the year where it isn't this one.
pub(crate) fn long_day(day: Day, today: Day) -> String {
    let Date {
        year,
        month: of,
        day: number,
    } = date(day);
    let weekday = weekday_name(day).to_owned();
    let month = month(of).to_owned();
    match year == date(today).year {
        true => say!(long_day, weekday, day = number, month),
        false => say!(long_day_and_year, weekday, day = number, month, year),
    }
}

/// `Today`, `Tomorrow`, `Yesterday`, else the day.
pub(crate) fn day_from(day: Day, today: Day) -> String {
    match day - today {
        0 => say!(today).to_owned(),
        1 => say!(tomorrow).to_owned(),
        -1 => say!(yesterday).to_owned(),
        _ => day_beside(day),
    }
}

/// What the days that are shown are called.
pub(crate) fn days(first: Day, last: Day) -> String {
    let (from, to) = (date(first), date(last));
    let is_one_month = (from.year, from.month) == (to.year, to.month);
    let (month_of, year) = (month(to.month).to_owned(), to.year);
    if first == last {
        return long_day(first, first);
    }
    if is_one_month {
        return say!(
            days_of_month,
            first = from.day,
            last = to.day,
            month = month_of,
            year
        );
    }
    let first = day_and_month(first);
    let last = day_and_month(last);
    if from.year != to.year {
        let from = say!(day_with_year, day = first, year = from.year);
        let until = say!(day_with_year, day = last, year);
        return say!(from_until, from, until);
    }
    say!(days_over_months, first, last, year)
}

pub(crate) fn day_and_month(day: Day) -> String {
    let of = date(day);
    say!(
        day_and_month,
        day = of.day,
        month = month_short(of.month).to_owned()
    )
}

/// `Feb – Mar`, for some weeks where there is little room.
pub(crate) fn short_months(first: Day, last: Day) -> String {
    let (from, to) = (date(first).month, date(last).month);
    match from == to {
        true => short_month_and_year(first),
        false => say!(
            from_until,
            from = month_short(from).to_owned(),
            until = month_short(to).to_owned()
        ),
    }
}

pub(crate) fn months(first: Day, last: Day) -> String {
    let (from, to) = (date(first), date(last));
    if from.year != to.year {
        let from = short_month_and_year(first);
        let until = short_month_and_year(last);
        return say!(from_until, from, until);
    }
    match from.month == to.month {
        true => month_and_year(first),
        false => say!(
            months_over,
            first = month(from.month).to_owned(),
            last = month(to.month).to_owned(),
            year = to.year
        ),
    }
}

fn half(minute: Minute) -> &'static str {
    match minute < 12 * HOUR {
        true => say!(am),
        false => say!(pm),
    }
}

fn of_twelve(minute: Minute) -> (Minute, String) {
    let hour = (minute / HOUR + 11) % 12 + 1;
    (hour, format!("{:02}", minute % HOUR))
}

/// `10 AM`, `10:30 AM`, `Noon`.
pub(crate) fn clock(minute: Minute) -> String {
    clock_to_second(minute, 0)
}

fn clock_to_second(minute: Minute, second: u64) -> String {
    let (hour, past) = of_twelve(minute);
    let half = half(minute).to_owned();
    let past = if second == 0 {
        past
    } else {
        format!("{past}:{second:02}")
    };
    match (minute % HOUR, second) {
        (0, 0) if minute == 12 * HOUR => say!(noon).to_owned(),
        (0, 0) => say!(hour_half, hour, half),
        _ => say!(hour_minute_half, hour, minute = past, half),
    }
}

/// Unlike an event's own hours, an agent's booking can be to the second.
pub(crate) fn waits_until(day: Day, minute: Minute, second: u64, today: Day) -> String {
    let clock = clock_to_second(minute, second);
    let day = if date(day).year == date(today).year {
        day_from(day, today)
    } else {
        say!(day_with_year, day = day_beside(day), year = date(day).year)
    };
    say!(waits_until, clock, day)
}

/// `10:00 – 11:30 AM`, with the half of the day at each where they differ.
pub(crate) fn clocks(from: Minute, to: Minute) -> String {
    let full = |minute: Minute| {
        let (hour, past) = of_twelve(minute);
        say!(
            hour_minute_half,
            hour,
            minute = past,
            half = half(minute).to_owned()
        )
    };
    if from == to {
        return full(from);
    }
    let to = to % crate::days::FULL;
    let is_one_half = half(from) == half(to);
    let ((hour, past), (last, last_past)) = (of_twelve(from), of_twelve(to));
    match is_one_half {
        true => say!(
            clocks_of_one_half,
            hour,
            minute = past,
            last,
            last_minute = last_past,
            half = half(to).to_owned()
        ),
        false => say!(from_until, from = clock(from), until = clock(to)),
    }
}

/// When something takes place, whole: `Friday 5 February, 10:00 – 11:00 AM`.
pub(crate) fn when(starts: At, ends: At, today: Day) -> String {
    let first = long_day(starts.day, today);
    match (starts.minute, ends.minute) {
        (Some(from), Some(to)) if starts.day == ends.day => {
            say!(day_at_clock, day = first, clock = clocks(from, to))
        }
        (Some(from), Some(to)) => {
            let from = say!(day_at_clock, day = first, clock = clocks(from, from));
            let last = long_day(ends.day, today);
            let until = say!(day_at_clock, day = last, clock = clocks(to, to));
            say!(from_until, from, until)
        }
        _ if starts.day == ends.day => first,
        _ => say!(from_until, from = first, until = long_day(ends.day, today)),
    }
}

/// How often something repeats, by the rules the form can make. None for one it can't, which is
/// shown as it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Repeats {
    Never,
    Daily,
    /// Monday to Friday.
    Workdays,
    Weekly,
    EverySecondWeek,
    /// On the same number of the month.
    Monthly,
    /// On the same weekday of the month, the first Friday.
    MonthlyByWeekday,
    Yearly,
}

pub(crate) const REPEATS: [Repeats; 8] = [
    Repeats::Never,
    Repeats::Daily,
    Repeats::Workdays,
    Repeats::Weekly,
    Repeats::EverySecondWeek,
    Repeats::Monthly,
    Repeats::MonthlyByWeekday,
    Repeats::Yearly,
];

const DAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

/// When something that repeats ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Last {
    Day(Day),
    /// After so many times, the one it is told at among them.
    Times(u32),
}

impl Last {
    pub(crate) fn said(self, today: Day) -> String {
        match self {
            Last::Day(day) => say!(until_day, day = long_day(day, today)),
            Last::Times(times) => say!(so_many_times, times = u64::from(times)),
        }
    }
}

/// A rule without its end, and that. None where the end can't be read.
fn parted(rule: &str) -> Option<(Vec<&str>, Option<Last>)> {
    let mut last = None;
    let mut rest = Vec::new();
    for part in rule.split(';') {
        match part.split_once('=') {
            Some(("UNTIL", date)) => last = Some(Last::Day(until_of(date)?)),
            Some(("COUNT", times)) => last = Some(Last::Times(times.parse().ok()?)),
            _ => rest.push(part),
        }
    }
    Some((rest, last))
}

impl Repeats {
    /// The rule by which something takes place again that begins on this day.
    pub(crate) fn rule(self, day: Day, last: Option<Last>) -> Option<String> {
        let Date {
            month, day: number, ..
        } = date(day);
        let rule = match self {
            Repeats::Never => return None,
            Repeats::Daily => "FREQ=DAILY".to_owned(),
            Repeats::Workdays => "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".to_owned(),
            Repeats::Weekly => format!("FREQ=WEEKLY;BYDAY={}", DAYS[weekday(day)]),
            Repeats::EverySecondWeek => {
                format!("FREQ=WEEKLY;INTERVAL=2;BYDAY={}", DAYS[weekday(day)])
            }
            Repeats::Monthly => format!("FREQ=MONTHLY;BYMONTHDAY={number}"),
            Repeats::MonthlyByWeekday => {
                let nth = (number - 1) / 7 + 1;
                // a fifth is the last, since most months have no fifth
                let nth = if nth == 5 {
                    "-1".to_owned()
                } else {
                    nth.to_string()
                };
                format!("FREQ=MONTHLY;BYDAY={nth}{}", DAYS[weekday(day)])
            }
            Repeats::Yearly => format!("FREQ=YEARLY;BYMONTH={month};BYMONTHDAY={number}"),
        };
        let last = last.map(|last| match last {
            Last::Day(day) => format!(";UNTIL={}", crate::days::written(day).replace('-', "")),
            Last::Times(times) => format!(";COUNT={times}"),
        });
        Some(format!("{rule}{}", last.unwrap_or_default()))
    }

    /// Which of these a rule is, and when it ends.
    pub(crate) fn read(rule: Option<&str>, day: Day) -> Option<(Repeats, Option<Last>)> {
        let Some(rule) = rule else {
            return Some((Repeats::Never, None));
        };
        let (rest, last) = parted(rule)?;
        let rest = rest.join(";");
        let of = REPEATS.into_iter().find(|repeats| {
            let whole = repeats.rule(day, None);
            let short = whole.as_deref().and_then(|whole| whole.split(";BY").next());
            whole.as_deref() == Some(rest.as_str())
                || (short == Some(rest.as_str()) && *repeats != Repeats::Workdays)
        });
        Some((of?, last))
    }

    pub(crate) fn said(self, day: Day) -> String {
        let weekday_of = weekday_name(day).to_owned();
        let number = date(day).day;
        match self {
            Repeats::Never => say!(repeats_never).to_owned(),
            Repeats::Daily => say!(repeats_daily).to_owned(),
            Repeats::Workdays => say!(repeats_workdays).to_owned(),
            Repeats::Weekly => say!(repeats_weekly, weekday = weekday_of),
            Repeats::EverySecondWeek => say!(repeats_every_second_week, weekday = weekday_of),
            Repeats::Monthly => say!(repeats_monthly, day = number),
            Repeats::MonthlyByWeekday => match (number - 1) / 7 {
                0 => say!(repeats_first_weekday, weekday = weekday_of),
                1 => say!(repeats_second_weekday, weekday = weekday_of),
                2 => say!(repeats_third_weekday, weekday = weekday_of),
                3 => say!(repeats_fourth_weekday, weekday = weekday_of),
                _ => say!(repeats_last_weekday, weekday = weekday_of),
            },
            Repeats::Yearly => {
                let month = month(date(day).month).to_owned();
                say!(repeats_yearly, day = number, month)
            }
        }
    }
}

fn until_of(date: &str) -> Option<Day> {
    let digits = date.get(..8)?;
    let written = format!(
        "{}-{}-{}",
        digits.get(..4)?,
        digits.get(4..6)?,
        digits.get(6..)?
    );
    Some(At::read(&written)?.day)
}

/// How often an event repeats, as it is told beside its next time.
pub(crate) fn repeats(when: &When, today: Day) -> Option<String> {
    let rule = when.repeats.as_deref()?;
    Some(often(rule, At::read(&when.starts)?.day, today))
}

/// A rule in words, of something that takes place by it on this day.
pub(crate) fn often(rule: &str, day: Day, today: Day) -> String {
    let Some((rest, last)) = parted(rule) else {
        return say!(repeats_by_its_own).to_owned();
    };
    let often = match Repeats::read(Some(rule), day) {
        Some((repeats, _)) => repeats.said(day),
        None => by_its_own(&rest, day),
    };
    match last {
        None => often,
        Some(Last::Day(until)) => say!(repeats_until, often, until = long_day(until, today)),
        Some(Last::Times(1)) => say!(repeats_no_more).to_owned(),
        Some(times) => say!(repeats_so_often, often, times = times.said(today)),
    }
}

/// A rule the form has no choice for: so many days or weeks apart, on several days of the week, else only
/// that it has one.
fn by_its_own(rule: &[&str], day: Day) -> String {
    let (mut often, mut apart, mut on) = ("", 1, Some(Vec::new()));
    for part in rule {
        match part.split_once('=') {
            Some(("FREQ", said)) => often = said,
            Some(("INTERVAL", said)) => apart = said.parse::<u64>().unwrap_or_default(),
            Some(("BYDAY", said)) => {
                let place = |said: &str| DAYS.iter().position(|day| *day == said);
                on = said.split(',').map(place).collect();
            }
            Some(("WKST", _)) => {}
            _ => return say!(repeats_by_its_own).to_owned(),
        }
    }
    let first = monday(day);
    let weekdays = on.map(|on: Vec<usize>| {
        let names = on
            .into_iter()
            .map(|place| weekday_name(first + place as Day));
        together(names.map(str::to_owned).collect(), 0)
    });
    match (often, apart, weekdays) {
        ("DAILY", days @ 2.., Some(on)) if on.is_empty() => say!(repeats_every_days, days),
        ("WEEKLY", weeks @ 1.., Some(on)) => {
            let weekdays = match on.is_empty() {
                true => weekday_name(day).to_owned(),
                false => on,
            };
            match weeks {
                1 => say!(repeats_weekly, weekday = weekdays),
                weeks => say!(repeats_every_weeks, weeks, weekdays),
            }
        }
        _ => say!(repeats_by_its_own).to_owned(),
    }
}

/// A place by its zone's name, in the reader's language: `Asia/Seoul` is Seoul. One that no table here
/// knows is called by what the zone calls it.
pub(crate) fn place(zone: &str) -> String {
    places::name(zone).map_or_else(
        || {
            let place = zone.rsplit('/').next().unwrap_or(zone);
            place.replace('_', " ")
        },
        str::to_owned,
    )
}

/// `Tue 9 Feb, 10 AM`, beside a thing that stands somewhere else, or `Tomorrow, 9 AM`.
pub(crate) fn at(at: At, today: Day) -> String {
    let day = day_from(at.day, today);
    match at.minute {
        Some(minute) => say!(day_at_clock, day, clock = clock(minute)),
        None => day,
    }
}

/// `Kiri, Jun and 2 others`.
pub(crate) fn together(mut names: Vec<String>, others: usize) -> String {
    if others > 0 {
        return say!(
            names_and_others,
            names = names.join(", "),
            others = others as u64
        );
    }
    let last = names.pop().unwrap_or_default();
    match names.is_empty() {
        true => last,
        false => say!(names_and_last, names = names.join(", "), last),
    }
}

pub(crate) fn answer(answer: Answer) -> &'static str {
    match answer {
        Answer::Yes => say!(yes),
        Answer::Maybe => say!(maybe),
        _ => say!(no),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        At::read(text).unwrap().day
    }

    #[test]
    fn a_clock_reads_as_people_say_it() {
        let said = [
            (0, "12 AM"),
            (540, "9 AM"),
            (570, "9:30 AM"),
            (720, "Noon"),
            (930, "3:30 PM"),
        ];
        for (minute, words) in said {
            assert_eq!(clock(minute), words);
        }
        assert_eq!(clocks(600, 690), "10:00 – 11:30 AM");
        assert_eq!(clocks(690, 750), "11:30 AM – 12:30 PM");
        assert_eq!(clocks(540, 540), "9:00 AM");
    }

    #[test]
    fn across_new_year_each_end_names_its_own_year() {
        let first = day("2026-12-28");
        assert_eq!(days(first, first + 6), "28 Dec 2026 – 3 Jan 2027");
        assert_eq!(months(first, first + 41), "Dec 2026 – Feb 2027");
    }

    #[test]
    fn days_are_told_by_as_little_as_says_them() {
        let today = day("2027-02-03");
        assert_eq!(long_day(day("2027-02-05"), today), "Friday 5 February");
        assert_eq!(
            long_day(day("2028-02-05"), today),
            "Saturday 5 February 2028"
        );
        assert_eq!(
            days(day("2027-02-01"), day("2027-02-07")),
            "1 – 7 February 2027"
        );
        assert_eq!(
            days(day("2027-02-22"), day("2027-03-07")),
            "22 Feb – 7 Mar 2027"
        );
        assert_eq!(
            months(day("2027-02-01"), day("2027-03-14")),
            "February – March 2027"
        );
        let whole = when(
            At::whole(day("2027-02-10")),
            At::whole(day("2027-02-12")),
            today,
        );
        assert_eq!(whole, "Wednesday 10 February – Friday 12 February");
    }

    #[test]
    fn a_rule_the_form_makes_is_read_as_the_choice_that_made_it() {
        let friday = day("2027-02-05");
        for repeats in REPEATS {
            let june = Last::Day(day("2027-06-01"));
            for last in [None, Some(june), Some(Last::Times(8))] {
                let rule = repeats.rule(friday, last);
                let read = Repeats::read(rule.as_deref(), friday);
                let last = last.filter(|_| repeats != Repeats::Never);
                assert_eq!(read, Some((repeats, last)), "{rule:?}");
            }
        }
        assert_eq!(
            Repeats::read(Some("FREQ=WEEKLY"), friday),
            Some((Repeats::Weekly, None))
        );
        assert_eq!(Repeats::read(Some("FREQ=WEEKLY;INTERVAL=3"), friday), None);
        let last = day("2027-01-29");
        let rule = Repeats::MonthlyByWeekday.rule(last, None);
        assert_eq!(rule.as_deref(), Some("FREQ=MONTHLY;BYDAY=-1FR"));
    }

    #[test]
    fn a_rule_is_told_in_words_and_never_as_it_is_written() {
        let monday = day("2027-02-01");
        for (rule, words) in [
            ("FREQ=WEEKLY;BYDAY=MO", "Every Monday"),
            (
                "FREQ=WEEKLY;COUNT=5",
                "Every Monday, 5 times from this one on",
            ),
            ("FREQ=WEEKLY;COUNT=1", "This is the last time"),
            (
                "FREQ=DAILY;UNTIL=20270205T235959Z",
                "Every day, until Friday 5 February",
            ),
            ("FREQ=WEEKLY;BYDAY=MO,WE", "Every Monday and Wednesday"),
            (
                "FREQ=WEEKLY;INTERVAL=3;WKST=SU;BYDAY=MO,WE,FR",
                "Every 3 weeks on Monday, Wednesday and Friday",
            ),
            ("FREQ=DAILY;INTERVAL=10", "Every 10 days"),
            ("FREQ=MONTHLY;BYDAY=MO;BYSETPOS=-2", "By a rule of its own"),
            ("FREQ=DAILY;BYMONTH=1", "By a rule of its own"),
        ] {
            assert_eq!(often(rule, monday, monday), words, "{rule}");
        }
    }

    #[test]
    fn a_zone_is_called_by_its_place() {
        assert_eq!(place("America/Argentina/Buenos_Aires"), "Buenos Aires");
        assert_eq!(place("UTC"), "UTC");
        assert_eq!(place("America/Nowhere_Yet"), "Nowhere Yet");
    }
}
