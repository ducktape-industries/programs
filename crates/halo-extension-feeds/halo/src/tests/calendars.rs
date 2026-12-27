use feeds::Clock;
use serde_json::Value;

use super::{NOW, OPEN_DAY, said};
use crate::calendar::{self, Calendar};
use crate::rules::Rule;
use crate::{items, moments};

const ZONE: &str = "BEGIN:VTIMEZONE
TZID:Pacific/Auckland
BEGIN:DAYLIGHT
TZOFFSETFROM:+1200
TZOFFSETTO:+1300
DTSTART:19700927T020000
RRULE:FREQ=YEARLY;BYMONTH=9;BYDAY=-1SU
END:DAYLIGHT
BEGIN:STANDARD
TZOFFSETFROM:+1300
TZOFFSETTO:+1200
DTSTART:19700405T030000
RRULE:FREQ=YEARLY;BYMONTH=4;BYDAY=1SU
END:STANDARD
END:VTIMEZONE";

pub(super) fn a_calendar(events: &[&str]) -> String {
    let events: Vec<String> = events
        .iter()
        .map(|event| format!("BEGIN:VEVENT\n{event}\nEND:VEVENT"))
        .collect();
    let lines = format!(
        "BEGIN:VCALENDAR\nVERSION:2.0\n{ZONE}\n{}\nEND:VCALENDAR\n",
        events.join("\n")
    );
    lines.replace('\n', "\r\n")
}

fn starts(calendar: &Calendar, now: u64) -> Vec<(String, String)> {
    let items = calendar.items(now);
    let start = |item: &Value| {
        let value = items::found(item, "DTSTART").into_iter().next()?;
        let when = calendar.when(item, "DTSTART", value);
        Some((items::part(item, "ID")?, said(when.as_ref())))
    };
    items.iter().filter_map(start).collect()
}

fn next_of(event: &str, now: u64) -> String {
    let calendar = calendar::read(&a_calendar(&[event])).unwrap();
    starts(&calendar, now).remove(0).1
}

#[test]
fn an_event_is_at_the_instant_its_zone_says_in_summer_and_in_winter() {
    let event = "UID:event_317870357@meetup.com
DTSTART;TZID=Pacific/Auckland:20270107T180000
SUMMARY:Open Day - Makers Night
DESCRIPTION:Hackland Makerspace\\nEvery Thursday night\\, Hackland opens its d
 oors.
ORGANIZER;CN=\"Hackland: the makers\":mailto:x@example.org
STATUS:CONFIRMED";
    let calendar = calendar::read(&a_calendar(&[event])).unwrap();
    let item = calendar.items(NOW).remove(0);
    let at = items::found(&item, "DTSTART")[0].clone();
    let at = calendar.when(&item, "DTSTART", &at).unwrap();
    assert_eq!(at.ms, Some(OPEN_DAY));
    assert_eq!(at.zone, "Pacific/Auckland");
    let part = |place| items::part(&item, place).unwrap();
    assert_eq!(part("ORGANIZER.CN"), "Hackland: the makers");
    assert_eq!(
        part("DESCRIPTION"),
        "Hackland Makerspace\nEvery Thursday night, Hackland opens its doors."
    );
    let winter = event.replace("20270107", "20270708");
    let calendar = calendar::read(&a_calendar(&[winter.as_str()])).unwrap();
    let item = calendar.items(NOW).remove(0);
    let value = items::found(&item, "DTSTART")[0].clone();
    let in_utc = Clock::at(calendar.when(&item, "DTSTART", &value).unwrap().ms.unwrap());
    assert_eq!(in_utc.time, Some((6, 0)));
}

#[test]
fn a_repeating_event_is_at_the_next_date_it_falls_on() {
    let weekly = "UID:a\nDTSTART;TZID=Pacific/Auckland:20261203T180000\nRRULE:FREQ=WEEKLY";
    assert_eq!(next_of(weekly, NOW), "Thu 31 Dec 2026, 18:00, repeats");
    assert_eq!(next_of(weekly, OPEN_DAY), "Thu 7 Jan, 18:00, repeats");
    assert_eq!(next_of(weekly, OPEN_DAY + 1), "Thu 14 Jan, 18:00, repeats");
    let left_out = format!("{weekly}\nEXDATE;TZID=Pacific/Auckland:20261231T180000");
    assert_eq!(next_of(&left_out, NOW), "Thu 7 Jan, 18:00, repeats");
    let last = "UID:a\nDTSTART;TZID=Pacific/Auckland:20261203T180000\nRRULE:FREQ=WEEKLY;COUNT=2";
    assert_eq!(next_of(last, NOW), "Thu 10 Dec 2026, 18:00, repeats");
}

#[test]
fn a_rule_that_ends_in_utc_ends_by_the_clocks_of_its_event() {
    let until = "UID:a\nDTSTART;TZID=Pacific/Auckland:20261203T180000\nRRULE:FREQ=WEEKLY;UNTIL=20270107T050000Z";
    assert_eq!(next_of(until, OPEN_DAY), "Thu 7 Jan, 18:00, repeats");
    assert_eq!(next_of(until, OPEN_DAY + 1), "Thu 7 Jan, 18:00, repeats");
}

#[test]
fn a_date_of_a_repeating_event_that_moved_stands_as_its_own() {
    let weekly = "UID:a\nDTSTART;TZID=Pacific/Auckland:20261203T180000\nRRULE:FREQ=WEEKLY";
    let moved = "UID:a\nRECURRENCE-ID;TZID=Pacific/Auckland:20261231T180000\nDTSTART;TZID=Pacific/Auckland:20270101T190000";
    let calendar = calendar::read(&a_calendar(&[weekly, moved])).unwrap();
    let expected = [
        ("a", "Thu 7 Jan, 18:00, repeats"),
        ("a/20261231T180000", "Fri 1 Jan, 19:00"),
    ];
    let expected = expected.map(|(id, at)| (id.to_owned(), at.to_owned()));
    assert_eq!(starts(&calendar, NOW), expected);
}

#[test]
fn a_rule_this_does_not_know_leaves_the_first_date() {
    let event = "UID:a\nDTSTART;VALUE=DATE:20261203\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU;BYSETPOS=1";
    assert_eq!(next_of(event, NOW), "Thu 3 Dec 2026, repeats");
    let on_dates = "UID:a\nDTSTART;VALUE=DATE:20261203\nRDATE;VALUE=DATE:20270203";
    assert_eq!(next_of(on_dates, NOW), "Thu 3 Dec 2026, repeats");
}

#[test]
fn a_calendar_cut_short_is_none() {
    let whole = a_calendar(&["UID:a\nDTSTART:20261203T180000Z"]);
    let cut = &whole[..whole.len() - 20];
    assert!(calendar::read(cut).is_err());
    assert!(calendar::read(&whole).is_ok());
}

fn days(rule: &str, start: (u16, u8, u8), many: usize) -> Vec<String> {
    let start = Clock {
        year: start.0,
        month: start.1,
        day: start.2,
        time: None,
    };
    let rule = Rule::read(rule).unwrap();
    let days = (0..).map(|day| {
        let ms = u64::try_from((start.days() + day) * 86_400_000).unwrap();
        Clock {
            time: None,
            ..Clock::at(ms)
        }
    });
    days.filter(|day| rule.falls_on(start, *day))
        .take(many)
        .map(|day| format!("{}-{}", day.month, day.day))
        .collect()
}

#[test]
fn a_rule_falls_on_the_days_it_names() {
    let first = (2027, 1, 7);
    assert_eq!(
        days("FREQ=DAILY;INTERVAL=10", first, 3),
        ["1-7", "1-17", "1-27"]
    );
    assert_eq!(
        days("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH", first, 3),
        ["1-7", "1-19", "1-21"]
    );
    assert_eq!(days("FREQ=MONTHLY;BYDAY=2TH", first, 2), ["1-14", "2-11"]);
    assert_eq!(days("FREQ=MONTHLY;BYDAY=-1FR", first, 2), ["1-29", "2-26"]);
    assert_eq!(
        days("FREQ=MONTHLY;BYMONTHDAY=-1", first, 2),
        ["1-31", "2-28"]
    );
    assert_eq!(days("FREQ=MONTHLY", (2027, 1, 31), 2), ["1-31", "3-31"]);
    assert_eq!(days("FREQ=YEARLY", (2028, 2, 29), 2), ["2-29", "2-29"]);
    assert_eq!(
        days("FREQ=YEARLY;BYMONTH=4;BYDAY=1SU", first, 2),
        ["4-4", "4-2"]
    );
}

#[test]
fn a_moment_reads_however_a_service_writes_it() {
    let open_day = |text: &str| {
        let when = moments::read(text);
        (when.ms, when.zone)
    };
    let at = |zone: &str| (Some(OPEN_DAY), zone.to_owned());
    assert_eq!(open_day("2027-01-07T05:00:00Z"), at("UTC"));
    assert_eq!(open_day("2027-01-07T18:00:00.000+13:00"), at("+13:00"));
    assert_eq!(open_day("2027-01-07 18:00 +1300"), at("+13:00"));
    assert_eq!(open_day("20270107T050000Z"), at("UTC"));
    assert_eq!(open_day("Thu, 07 Jan 2027 18:00:00 +1300"), at("+13:00"));
    assert_eq!(open_day("Thu, 7 Jan 2027 05:00:00 GMT"), at("UTC"));
    assert_eq!(open_day("1799298000"), at("UTC"));
    assert_eq!(open_day("1799298000000"), at("UTC"));
    assert_eq!(said(Some(&moments::read("2027-01-07"))), "Thu 7 Jan");
    let in_no_zone = moments::read("2027-01-07T18:00");
    assert_eq!(
        (said(Some(&in_no_zone)).as_str(), in_no_zone.ms),
        ("Thu 7 Jan, 18:00", None)
    );
    for no_moment in ["next week", "2027-13-01", "12", ""] {
        assert_eq!(moments::read(no_moment).written, no_moment);
    }
}
