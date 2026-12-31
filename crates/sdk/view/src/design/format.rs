//! Numbers and times as a view reads them out: grouped digits, an
//! avatar's initial, and the reader's dates and clock.

/// `6230` → `6,230`.
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// How long a sound, a film or a part of one lasts: `65_000` → `1:05`, `3_665_000` → `1:01:05`.
pub fn lasted(ms: u64) -> String {
    let seconds = ms / 1_000;
    let (hours, minutes, seconds) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// A measured number, given in hundredths, to one place and whole from a hundred on: `1180` → `11.8`,
/// `6400` → `64.0`, `14820` → `148`.
pub fn measured(hundredths: u64) -> String {
    match hundredths.saturating_add(5) / 10 {
        tenths if tenths < 1_000 => format!("{}.{}", tenths / 10, tenths % 10),
        _ => grouped(hundredths.saturating_add(50) / 100),
    }
}

/// A number somebody set, given in hundredths, as they would write it: `1920` → `19.2`, `6400` → `64`.
pub fn chosen(hundredths: u64) -> String {
    let whole = grouped(hundredths / 100);
    match hundredths % 100 {
        0 => whole,
        part if part % 10 == 0 => format!("{whole}.{}", part / 10),
        part => format!("{whole}.{part:02}"),
    }
}

/// Bytes as hundredths of a gigabyte as memory is counted in, 2^30 bytes, for [`measured`] and
/// [`chosen`].
pub fn gigabytes(bytes: u64) -> u64 {
    const GIGABYTE: u128 = 1 << 30;
    let hundredths = (u128::from(bytes) * 100 + GIGABYTE / 2) / GIGABYTE;
    u64::try_from(hundredths).unwrap_or(u64::MAX)
}

/// An avatar's letter: the first grapheme of `name`, uppercased where
/// that applies (`alice` → `A`, `김민지` → `김`), else `•`.
pub fn initial(name: &str) -> String {
    unicode_segmentation::UnicodeSegmentation::graphemes(name.trim_start(), true)
        .next()
        .map_or_else(|| "•".into(), str::to_uppercase)
}

thread_local! {
    static UTC_OFFSET_MINUTES: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

pub(crate) fn set_utc_offset(minutes: i32) {
    UTC_OFFSET_MINUTES.set(minutes);
}

/// A UTC time in milliseconds shifted into the reader's zone: the instant
/// whose UTC reading is the reader's wall clock. Day arithmetic on it
/// (`local(t) / 86_400_000`) falls on the reader's midnights.
pub fn local(millis: u64) -> u64 {
    let shift = i64::from(UTC_OFFSET_MINUTES.get()) * 60_000;
    millis.saturating_add_signed(shift)
}

fn year_month_day(days_since_1970: u64) -> (i64, i64, i64) {
    let z = days_since_1970 as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// A day as a program reads one, like 2026-12-31.
pub fn date_in_digits(days_since_1970: u64) -> String {
    let (year, month, day) = year_month_day(days_since_1970);
    format!("{year:04}-{month:02}-{day:02}")
}

/// How many days a day of the calendar comes after the first of 1970.
pub fn days_since_1970(year: i64, month: i64, day: i64) -> i64 {
    let (year, month) = match month {
        ..=2 => (year - 1, month + 9),
        _ => (year, month - 3),
    };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * month + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// Both by how many days they come after the first of 1970.
pub fn first_day_of_its_year(day: u64) -> u64 {
    let (year, ..) = year_month_day(day);
    days_since_1970(year, 1, 1) as u64
}

/// A time in milliseconds as the reader's date: `24 Sep 2026, 05:12:07`.
pub fn date(millis: u64) -> String {
    let of_day = local(millis) / 1000 % 86_400;
    let (hour, minute, second) = (of_day / 3_600, of_day % 3_600 / 60, of_day % 60);
    let clock = format!("{hour:02}:{minute:02}:{second:02}");
    let day = day(millis);
    say!(day_clock, day, clock)
}

/// The largest unit an age is a whole count of.
enum Age {
    Seconds(u64),
    Minutes(u64),
    Hours(u64),
    Days(u64),
}

fn age(now: u64, then: u64) -> Age {
    let seconds = now.saturating_sub(then) / 1000;
    match seconds {
        0..60 => Age::Seconds(seconds),
        60..3_600 => Age::Minutes(seconds / 60),
        3_600..86_400 => Age::Hours(seconds / 3_600),
        _ => Age::Days(seconds / 86_400),
    }
}

/// How long before `now` a time in milliseconds was: `2s`, `3m`, `4h`, `5d`.
pub fn ago(now: u64, then: u64) -> String {
    match age(now, then) {
        Age::Seconds(count) => say!(count_s, count),
        Age::Minutes(count) => say!(count_m, count),
        Age::Hours(count) => say!(count_h, count),
        Age::Days(count) => say!(count_d, count),
    }
}

pub fn ago_in_words(now: u64, then: u64) -> String {
    match age(now, then) {
        Age::Seconds(_) => say!(less_than_minute_ago).to_owned(),
        Age::Minutes(count) => say!(minutes_ago, count),
        Age::Hours(count) => say!(hours_ago, count),
        Age::Days(count) => say!(days_ago, count),
    }
}

/// A time in milliseconds as the reader's day: `24 Sep 2026`, `2026년 9월 24일`.
pub fn day(millis: u64) -> String {
    let (year, month, day) = year_month_day(local(millis) / 86_400_000);
    day_of(year, month, day)
}

/// A day of the calendar as the reader writes it: `24 Sep 2026`, `2026년 9월 24일`.
pub fn day_of(year: i64, month: i64, day: i64) -> String {
    match month {
        1 => say!(day_in_january, day, year),
        2 => say!(day_in_february, day, year),
        3 => say!(day_in_march, day, year),
        4 => say!(day_in_april, day, year),
        5 => say!(day_in_may, day, year),
        6 => say!(day_in_june, day, year),
        7 => say!(day_in_july, day, year),
        8 => say!(day_in_august, day, year),
        9 => say!(day_in_september, day, year),
        10 => say!(day_in_october, day, year),
        11 => say!(day_in_november, day, year),
        _ => say!(day_in_december, day, year),
    }
}

pub fn day_and_month(millis: u64) -> String {
    let (_, month, day) = year_month_day(local(millis) / 86_400_000);
    match month {
        1 => say!(january_day, day),
        2 => say!(february_day, day),
        3 => say!(march_day, day),
        4 => say!(april_day, day),
        5 => say!(may_day, day),
        6 => say!(june_day, day),
        7 => say!(july_day, day),
        8 => say!(august_day, day),
        9 => say!(september_day, day),
        10 => say!(october_day, day),
        11 => say!(november_day, day),
        _ => say!(december_day, day),
    }
}

/// A time in milliseconds as the reader's clock time: `3:42 PM`, `오후 3:42`.
pub fn clock(millis: u64) -> String {
    let minutes = local(millis) / 60_000 % 1_440;
    let (hour, minute) = (minutes / 60, minutes % 60);
    let is_morning = hour < 12;
    let half = match is_morning {
        true => say!(am),
        false => say!(pm),
    };
    let hour = (hour + 11) % 12 + 1;
    say!(
        hour_minute_half,
        hour,
        minute = format_args!("{:02}", minute),
        half
    )
}

/// A time in milliseconds as the reader's hour where it is a whole one: `3 PM`, `오후 3시`.
pub fn hour(millis: u64) -> String {
    let minutes = local(millis) / 60_000 % 1_440;
    if !minutes.is_multiple_of(60) {
        return clock(millis);
    }
    let (hour, is_morning) = (minutes / 60, minutes < 720);
    let hour = (hour + 11) % 12 + 1;
    match is_morning {
        true => say!(hour_am, hour),
        false => say!(hour_pm, hour),
    }
}

/// A time in milliseconds as the reader's clock time, with its day where that is not `now`'s.
pub fn moment(millis: u64, now: u64) -> String {
    match day(millis) == day(now) {
        true => clock(millis),
        false => format!("{} {}", day(millis), clock(millis)),
    }
}

/// `1 block`, `1,200 blocks`.
pub fn plural(count: u64, one: &str, many: &str) -> String {
    format!("{} {}", grouped(count), if count == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sentence::Speech;

    #[test]
    fn a_measured_number_keeps_one_place_and_a_chosen_one_what_was_chosen() {
        let measures = [0, 4, 6, 1180, 1500, 9_994, 9_995, 14_820, 123_456];
        assert_eq!(
            measures.map(measured),
            [
                "0.0", "0.0", "0.1", "11.8", "15.0", "99.9", "100", "148", "1,235"
            ]
        );
        let choices = [1900, 1920, 1925, 1905, 100_000];
        assert_eq!(
            choices.map(chosen),
            ["19", "19.2", "19.25", "19.05", "1,000"]
        );
        let bytes = [0, 1 << 30, 64 << 30, (3 << 30) / 2, u64::MAX];
        assert_eq!(bytes.map(gigabytes), [0, 100, 6400, 150, 1_717_986_918_400]);
    }

    #[test]
    fn counts_read_grouped_and_agreed() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(6230), "6,230");
        assert_eq!(grouped(1_048_576), "1,048,576");
        assert_eq!(plural(1, "block", "blocks"), "1 block");
        assert_eq!(plural(1200, "block", "blocks"), "1,200 blocks");
    }

    #[test]
    fn an_age_is_said_in_words_that_stand_for_a_minute_at_least() {
        const HOUR: u64 = 3_600_000;
        assert_eq!(ago_in_words(0, 0), "less than a minute ago");
        assert_eq!(ago_in_words(59_999, 0), "less than a minute ago");
        assert_eq!(ago_in_words(60_000, 0), "1 minute ago");
        assert_eq!(ago_in_words(3 * HOUR, 0), "3 hours ago");
        assert_eq!(ago_in_words(50 * HOUR, 0), "2 days ago");
    }

    #[test]
    fn a_korean_view_says_days_clocks_and_ages_in_korean() {
        let at = 1_790_264_527_000;
        Speech::brought("ko").speak();
        assert_eq!(date(at), "2026년 9월 24일 15:42:07");
        assert_eq!(day(at), "2026년 9월 24일");
        assert_eq!(day_and_month(at), "9월 24일");
        assert_eq!(clock(at), "오후 3:42");
        assert_eq!(clock(0), "오전 12:00");
        assert_eq!(ago(180_000, 0), "3분");
        assert_eq!(ago_in_words(180_000, 0), "3분 전");
        Speech::default().speak();
    }

    #[test]
    fn a_time_reads_as_its_day_and_clock() {
        let at = 1_790_264_527_000;
        assert_eq!(date(at), "24 Sep 2026, 15:42:07");
        assert_eq!(day(at), "24 Sep 2026");
        assert_eq!(day_and_month(at), "24 Sep");
        assert_eq!(clock(at), "3:42 PM");
        assert_eq!(clock(0), "12:00 AM");
        assert_eq!(clock(12 * 3_600_000 + 5 * 60_000), "12:05 PM");
    }

    #[test]
    fn a_year_begins_on_its_first_of_january() {
        const DAY: u64 = 86_400_000;
        for (day, first) in [
            (0, "1 Jan 1970"),
            (364, "1 Jan 1970"),
            (365, "1 Jan 1971"),
            (11_016, "1 Jan 2000"),
            (11_322, "1 Jan 2000"),
            (11_323, "1 Jan 2001"),
            (20_720, "1 Jan 2026"),
        ] {
            assert_eq!(super::day(first_day_of_its_year(day) * DAY), first, "{day}");
        }
    }

    #[test]
    fn a_day_of_the_calendar_is_the_day_it_was_counted_to() {
        for counted in (0..40_000).step_by(17) {
            let (year, month, day) = year_month_day(counted);
            assert_eq!(days_since_1970(year, month, day), counted as i64);
        }
        assert_eq!(
            days_since_1970(2028, 2, 29),
            days_since_1970(2028, 3, 1) - 1
        );
    }

    #[test]
    fn a_utc_instant_reads_in_the_readers_offset() {
        let at = 1_790_264_527_000;
        set_utc_offset(540);
        assert_eq!(date(at), "25 Sep 2026, 00:42:07");
        assert_eq!(day(at), "25 Sep 2026");
        assert_eq!(clock(at), "12:42 AM");
        set_utc_offset(-330);
        assert_eq!(clock(at), "10:12 AM");
        set_utc_offset(-60);
        assert_eq!(clock(0), "12:00 AM");
        set_utc_offset(0);
        assert_eq!(clock(at), "3:42 PM");
    }

    #[test]
    fn an_initial_is_the_first_grapheme() {
        assert_eq!(initial("alice park"), "A");
        assert_eq!(initial("김민지"), "김");
        assert_eq!(initial(" 한글"), "한");
        assert_eq!(initial("e\u{301}va"), "E\u{301}");
        assert_eq!(initial(""), "•");
    }
}
