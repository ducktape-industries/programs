use super::*;

const AUCKLAND: &str = "Pacific/Auckland";
const HOUR: i64 = 3_600_000;
/// 2027-01-01 00:00 in UTC.
const NEW_YEAR: i64 = 1_798_761_600_000;

fn once_a(starts: &str, repeats: &str) -> Series {
    Series::read(starts, "", AUCKLAND, repeats).unwrap()
}

/// The days of the first times, as `02-04`.
fn days(series: &Series, how_many: usize) -> Vec<String> {
    let times = series.since(i64::MIN).take(how_many);
    let days = times.map(|(_, time)| time.starts.day().strftime("%m-%d").to_string());
    days.collect()
}

fn refusal(repeats: &str) -> String {
    let read = Series::read("2027-02-01 09:00", "", AUCKLAND, repeats);
    read.unwrap_err().to_string()
}

#[test]
fn a_clock_reads_back_as_it_is_written_and_names_no_zone_itself() {
    for said in ["2027-02-04 15:00", "2027-02-04"] {
        assert_eq!(Clock::read(said).unwrap().to_string(), said);
    }
    let short = Clock::read("20270204T150000").unwrap();
    assert_eq!(short.to_string(), "2027-02-04 15:00");
    for said in ["soon", "", "2027-02-04T15:00Z", "2027-02-30"] {
        assert!(Clock::read(said).is_err(), "{said}");
    }
}

#[test]
fn a_weekly_time_stays_on_its_clock_when_summer_time_ends() {
    let mondays = once_a("2027-03-29 09:00", "FREQ=WEEKLY");
    let first = mondays.nth(0).unwrap();
    let second = mondays.nth(1).unwrap();
    assert_eq!(second.starts.to_string(), "2027-04-05 09:00");
    assert_eq!(second.from - first.from, 7 * 24 * HOUR + HOUR);
}

#[test]
fn a_clock_shown_twice_is_the_first_and_a_skipped_one_comes_after_the_gap() {
    let zone = Zone::named(AUCKLAND).unwrap();
    let shown = |said: &str| {
        let at = zone.moment(Clock::read(said).unwrap().from());
        Clock::At(zone.clock(at)).to_string()
    };
    assert_eq!(shown("2027-04-04 02:30"), "2027-04-04 02:30");
    assert_eq!(shown("2027-09-26 02:30"), "2027-09-26 03:30");
    let twice = zone.moment(Clock::read("2027-04-04 02:30").unwrap().from());
    assert_eq!(zone.ahead(twice), 13 * 60);
}

#[test]
fn each_rule_comes_to_its_days() {
    let cases = [
        (
            "2027-02-01 09:00",
            "FREQ=DAILY;INTERVAL=3",
            ["02-01", "02-04", "02-07", "02-10"],
        ),
        (
            "2027-02-05 09:00",
            "FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR",
            ["02-05", "02-08", "02-09", "02-10"],
        ),
        (
            "2027-02-04 09:00",
            "FREQ=WEEKLY",
            ["02-04", "02-11", "02-18", "02-25"],
        ),
        (
            "2027-02-03 09:00",
            "FREQ=WEEKLY;BYDAY=TH,MO",
            ["02-04", "02-08", "02-11", "02-15"],
        ),
        (
            "2027-02-07 09:00",
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,MO",
            ["02-07", "02-15", "02-21", "03-01"],
        ),
        (
            "2027-02-07 09:00",
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,MO;WKST=SU",
            ["02-07", "02-08", "02-21", "02-22"],
        ),
        (
            "2027-01-31 09:00",
            "FREQ=MONTHLY",
            ["01-31", "03-31", "05-31", "07-31"],
        ),
        (
            "2027-01-31 09:00",
            "FREQ=MONTHLY;BYMONTHDAY=-1",
            ["01-31", "02-28", "03-31", "04-30"],
        ),
        (
            "2027-02-01 09:00",
            "FREQ=MONTHLY;BYDAY=1FR",
            ["02-05", "03-05", "04-02", "05-07"],
        ),
        (
            "2027-02-01 09:00",
            "FREQ=MONTHLY;BYDAY=-1MO",
            ["02-22", "03-29", "04-26", "05-31"],
        ),
        (
            "2027-02-01 09:00",
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
            ["02-26", "03-31", "04-30", "05-31"],
        ),
        (
            "2027-02-01 09:00",
            "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13",
            ["08-13", "10-13", "04-13", "07-13"],
        ),
        (
            "2027-02-06",
            "FREQ=YEARLY",
            ["02-06", "02-06", "02-06", "02-06"],
        ),
        (
            "2027-02-01 09:00",
            "FREQ=YEARLY;BYMONTH=6;BYDAY=1MO",
            ["06-07", "06-05", "06-04", "06-03"],
        ),
    ];
    for (starts, repeats, wanted) in cases {
        assert_eq!(
            days(&once_a(starts, repeats), 4),
            wanted,
            "{starts} {repeats}"
        );
    }
}

#[test]
fn a_time_years_on_has_the_number_it_has_counted_from_the_start() {
    for repeats in [
        "FREQ=DAILY;INTERVAL=2",
        "FREQ=WEEKLY;BYDAY=MO,WE,FR",
        "FREQ=WEEKLY;INTERVAL=3;BYDAY=TU",
        "FREQ=WEEKLY;BYDAY=MO;BYMONTH=2,3",
        "FREQ=MONTHLY;BYDAY=2TU",
    ] {
        let series = once_a("2027-02-04 09:00", repeats);
        let all: Vec<(u32, Span)> = series.since(i64::MIN).take(400).collect();
        let numbers = all.iter().map(|(n, _)| *n);
        assert!(numbers.eq(0..400), "{repeats}");
        for (n, time) in [all[0], all[1], all[7], all[399]] {
            assert_eq!(series.nth(n), Some(time), "{repeats}");
            assert_eq!(series.since(time.from).next(), Some((n, time)), "{repeats}");
        }
    }
}

#[test]
fn what_ends_ends_by_its_count_or_its_date() {
    let ends = |repeats: &str| {
        let series = once_a("2027-02-01 09:00", repeats);
        let last = series.since(i64::MIN).last().unwrap();
        assert!(series.over_by().unwrap() >= last.1.to, "{repeats}");
        assert_eq!(series.nth(last.0 + 1), None, "{repeats}");
        last.1.starts.to_string()
    };
    assert_eq!(ends("FREQ=WEEKLY;COUNT=3"), "2027-02-15 09:00");
    assert_eq!(ends("FREQ=WEEKLY;UNTIL=20270215"), "2027-02-15 09:00");
    assert_eq!(
        ends("FREQ=WEEKLY;UNTIL=20270215T080000"),
        "2027-02-08 09:00"
    );
    // nine in the morning on the 15th in Auckland is eight in the evening of the 14th in UTC
    assert_eq!(
        ends("FREQ=WEEKLY;UNTIL=20270214T200000Z"),
        "2027-02-15 09:00"
    );
    assert_eq!(
        ends("FREQ=WEEKLY;UNTIL=20270214T195900Z"),
        "2027-02-08 09:00"
    );
    assert_eq!(ends(""), "2027-02-01 09:00");
    assert_eq!(once_a("2027-02-01 09:00", "FREQ=WEEKLY").over_by(), None);
}

#[test]
fn whole_days_end_with_the_last_of_them_and_a_night_ends_the_day_after() {
    let away = Series::read("2027-02-04", "2027-02-06", AUCKLAND, "").unwrap();
    let time = away.nth(0).unwrap();
    assert_eq!(time.to - time.from, 3 * 24 * HOUR);
    let on_the_last_day = Zone::named(AUCKLAND).unwrap();
    let evening = on_the_last_day.moment(Clock::read("2027-02-06 20:00").unwrap().from());
    assert_eq!(away.since(evening).count(), 1);
    assert_eq!(away.since(time.to + 1).count(), 0);

    let night = Series::read(
        "2027-02-04 22:00",
        "2027-02-05 01:00",
        AUCKLAND,
        "FREQ=DAILY",
    );
    let second = night.unwrap().nth(1).unwrap();
    assert_eq!(second.ends.to_string(), "2027-02-06 01:00");
    assert_eq!(second.to - second.from, 3 * HOUR);
}

#[test]
fn what_can_t_be_read_is_refused_by_its_name() {
    for (repeats, named) in [
        ("FREQ=HOURLY", "FREQ=HOURLY"),
        ("BYDAY=MO", "BYDAY=MO"),
        ("FREQ=WEEKLY;BYWEEKNO=3", "BYWEEKNO=3"),
        ("FREQ=WEEKLY;BYDAY=1MO", "1MO"),
        ("FREQ=WEEKLY;BYDAY=XX", "BYDAY=XX"),
        ("FREQ=DAILY;INTERVAL=0", "INTERVAL=0"),
        ("FREQ=DAILY;COUNT=3;UNTIL=20270601", "COUNT=3"),
        ("every monday", "every monday"),
        ("FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30", "names no day"),
    ] {
        assert!(
            refusal(repeats).contains(named),
            "{repeats}: {}",
            refusal(repeats)
        );
    }
    let read = |starts: &str, ends: &str, zone: &str| Series::read(starts, ends, zone, "");
    assert!(read("2027-02-04 15:00", "2027-02-04 14:00", AUCKLAND).is_err());
    assert!(read("2027-02-04 15:00", "2027-02-05", AUCKLAND).is_err());
    assert!(read("2027-02-04 15:00", "", "Auckland").is_err());
    assert!(read("2027-02-04 15:00", "", "|").is_err());
}

#[test]
fn a_rule_keeps_pace_only_with_one_that_has_as_many_times_in_every_period() {
    let keeps = |from: (&str, &str), n: u32, to: (&str, &str)| {
        once_a(from.0, from.1).keeps_pace_with(n, &once_a(to.0, to.1))
    };
    let monday = ("2027-02-01 09:00", "FREQ=WEEKLY;BYDAY=MO");
    assert!(keeps(
        monday,
        0,
        ("2027-02-02 14:00", "FREQ=WEEKLY;BYDAY=TU")
    ));
    assert!(keeps(monday, 3, ("2027-02-23 14:00", "FREQ=WEEKLY")));
    assert!(!keeps(
        monday,
        0,
        ("2027-02-02 14:00", "FREQ=WEEKLY;BYDAY=TU,TH")
    ));
    assert!(!keeps(
        monday,
        0,
        ("2027-02-02 14:00", "FREQ=WEEKLY;INTERVAL=2")
    ));
    assert!(!keeps(monday, 0, ("2027-02-02 14:00", "")));

    let twice = ("2027-02-01 09:00", "FREQ=WEEKLY;BYDAY=MO,TH");
    let twice_later = "FREQ=WEEKLY;BYDAY=TU,FR";
    assert!(keeps(twice, 2, ("2027-02-09 09:00", twice_later)));
    assert!(keeps(twice, 1, ("2027-02-05 09:00", twice_later)));
    assert!(!keeps(twice, 1, ("2027-02-02 09:00", twice_later)));

    let first_monday = ("2027-02-01 09:00", "FREQ=MONTHLY;BYDAY=1MO");
    let last_friday = ("2027-02-26 09:00", "FREQ=MONTHLY;BYDAY=-1FR");
    let on_the_1st = ("2027-02-01 09:00", "FREQ=MONTHLY;BYMONTHDAY=1");
    assert!(keeps(first_monday, 0, last_friday));
    assert!(keeps(first_monday, 0, on_the_1st));
    assert!(keeps(on_the_1st, 0, ("2027-02-10 09:00", "FREQ=MONTHLY")));
    let every_monday = ("2027-02-01 09:00", "FREQ=MONTHLY;BYDAY=MO");
    assert!(!keeps(first_monday, 0, every_monday));
    assert!(!keeps(
        every_monday,
        0,
        ("2027-02-02 09:00", "FREQ=MONTHLY;BYDAY=TU")
    ));
    assert!(keeps(
        every_monday,
        0,
        ("2027-02-01 15:00", "FREQ=MONTHLY;BYDAY=MO")
    ));
    let on_the_31st = ("2027-01-31 09:00", "FREQ=MONTHLY;BYMONTHDAY=31");
    assert!(!keeps(on_the_31st, 0, on_the_1st));
    assert!(!keeps(on_the_31st, 0, ("2027-01-30 09:00", "FREQ=MONTHLY")));

    let birthday = ("2027-02-27", "FREQ=YEARLY");
    assert!(keeps(birthday, 0, ("2027-03-01", "FREQ=YEARLY")));
    assert!(!keeps(birthday, 0, ("2028-02-29", "FREQ=YEARLY")));
}

#[test]
fn the_last_time_is_the_one_its_count_or_its_end_leaves() {
    let last = |starts: &str, repeats: &str| {
        let last = once_a(starts, repeats).last()?;
        Some((last.0, last.1.starts.to_string()))
    };
    let at = |n: u32, day: &str| Some((n, day.to_owned()));
    assert_eq!(last("2027-02-01", ""), at(0, "2027-02-01"));
    assert_eq!(
        last("2027-02-01", "FREQ=DAILY;COUNT=5"),
        at(4, "2027-02-05")
    );
    assert_eq!(
        last("2027-02-01", "FREQ=WEEKLY;UNTIL=20270220"),
        at(2, "2027-02-15")
    );
    assert_eq!(
        last("2024-02-29", "FREQ=YEARLY;UNTIL=20310101"),
        at(1, "2028-02-29")
    );
    assert_eq!(last("2027-02-01", "FREQ=WEEKLY"), None);
}

#[test]
fn each_zone_reads_and_the_likeliest_place_comes_first() {
    for name in zones::all() {
        assert_eq!(Zone::named(name).unwrap().name(), name);
    }
    assert_eq!(Zone::named("UTC").unwrap().clock(0), Zone::utc().clock(0));
    let first = |ahead: i32| zones::alike(ahead, NEW_YEAR).first().copied();
    assert_eq!(first(13 * 60), Some(AUCKLAND));
    assert_eq!(first(-5 * 60), Some("America/New_York"));
    assert_eq!(first(5 * 60 + 30), Some("Asia/Kolkata"));
    assert_eq!(first(17), None);
    let nine_ahead = zones::alike(9 * 60, NEW_YEAR);
    assert_eq!(nine_ahead[..2], ["Asia/Tokyo", "Asia/Seoul"]);
    assert_eq!(zones::place("Asia/Ho_Chi_Minh"), "Ho Chi Minh");
    assert_eq!(zones::release(), "2026f");
}

#[test]
fn a_rule_goes_on_from_a_time_with_as_many_as_are_left() {
    for (said, n, left) in [
        (
            "FREQ=WEEKLY;COUNT=5;BYDAY=TH",
            2,
            "FREQ=WEEKLY;COUNT=3;BYDAY=TH",
        ),
        ("RRULE:FREQ=DAILY;COUNT=2", 1, "FREQ=DAILY;COUNT=1"),
        ("FREQ=DAILY;COUNT=2", 7, "FREQ=DAILY;COUNT=1"),
        (
            "FREQ=WEEKLY;UNTIL=20270301",
            3,
            "FREQ=WEEKLY;UNTIL=20270301",
        ),
    ] {
        assert_eq!(goes_on_from(said, n), left);
    }
}
