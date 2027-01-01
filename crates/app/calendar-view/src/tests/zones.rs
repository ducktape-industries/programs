//! Whose clock the days go by: the device's with nothing asked, or that of any city the reader finds.
use super::made::{shown, whole};
use super::*;

fn by_zone(cx: &TestAppContext) -> Option<String> {
    let asked = cx.host().requests::<Asked<Contract>>().into_iter();
    let mut zones = asked.filter_map(|asked| match asked {
        Query::Days { zone, .. } => Some(zone),
        _ => None,
    });
    zones.next_back()
}

fn makes_one(cx: &mut TestAppContext) -> When {
    press(cx, "calendar-new");
    types(cx, "calendar-form-title", "Packaging");
    press(cx, "calendar-form-save");
    match &sent(cx)[..] {
        [Op::Create { when, .. }] => when.clone(),
        other => panic!("one op makes an event: {other:?}"),
    }
}

fn hour(starts: &str, ends: &str, zone: &str) -> When {
    When {
        starts: starts.into(),
        ends: Some(ends.into()),
        zone: Some(zone.into()),
        repeats: None,
    }
}

#[test]
fn the_days_open_by_the_devices_clock_and_ask_nothing() {
    let mut cx = opened(Net::of(Vec::new()), "");
    says(&cx, "1 – 7 February 2027");
    says_no(&cx, say!(which_clock));
    assert!(cx.find("calendar-elsewhere").is_none());
    assert_eq!(by_zone(&cx).as_deref(), Some("Europe/London"));
    let when = makes_one(&mut cx);
    let noon = hour("2027-02-03 12:00", "2027-02-03 13:00", "Europe/London");
    assert_eq!(when, noon);
}

#[test]
fn any_city_is_found_and_the_days_go_by_its_clock() {
    let mut cx = opened(Net::of(Vec::new()), "");
    press(&mut cx, "calendar-clock");
    says(&cx, say!(same_as_this_device));
    says(&cx, "London");
    types(&mut cx, "calendar-look-for-place", "서울");
    says(&cx, "South Korea");
    says(&cx, "8:42 PM");
    press(&mut cx, "calendar-zone-Asia/Seoul-Seoul");
    assert!(cx.find("calendar-clock-sheet").is_none());
    says(&cx, "Seoul time");
    assert_eq!(by_zone(&cx).as_deref(), Some("Asia/Seoul"));
    // the same sheet leads back to the device's
    press(&mut cx, "calendar-elsewhere");
    press(&mut cx, "calendar-zone-here");
    says_no(&cx, "Seoul time");
    press(&mut cx, "calendar-clock");
    types(&mut cx, "calendar-look-for-place", "seo");
    cx.simulate_submit("calendar-look-for-place");
    cx.run_until_parked();
    let when = makes_one(&mut cx);
    let nine = hour("2027-02-03 21:00", "2027-02-03 22:00", "Asia/Seoul");
    assert_eq!(when, nine);
}

#[test]
fn a_booked_wait_follows_the_clock_of_the_days_even_into_tomorrow() {
    let utc = "2027-02-03 17:50:07 UTC";
    let booked = NOW + 368 * 60_000 + 7_000;
    let check = made::waiting(utc, Some(booked));
    let mut cx = opened(Net::of(vec![check]), "");
    says(&cx, "Waits until 5:50:07 PM · Today");
    says_no(&cx, utc);
    press(&mut cx, "calendar-clock");
    types(&mut cx, "calendar-look-for-place", "서울");
    press(&mut cx, "calendar-zone-Asia/Seoul-Seoul");
    let expected = "Waits until 2:50:07 AM · Tomorrow";
    says(&cx, expected);
    let button = cx.interactivity("calendar-1-1-1");
    assert!(button.aria.label.as_deref().unwrap().contains(expected));
    says_no(&cx, "5:50:07 PM");
}

#[test]
fn a_summer_booking_uses_the_summer_clock_even_in_february() {
    let check = made::waiting("2027-07-01 12:00 UTC", Some(1_814_443_200_000));
    let cx = opened(Net::of(vec![check]), "");
    says(&cx, "Waits until 1 PM · Thu 1 Jul");
}

#[test]
fn the_words_of_an_older_calendar_are_not_a_clock_to_parse() {
    let utc = "2027-02-03 17:50 UTC";
    let mut cx = handled(Net::of(vec![made::waiting(utc, None)]));
    cx.simulate_resize(1440., 900.);
    cx.open::<Calendar>();
    cx.simulate_offset(540);
    seat(&mut cx, "");
    says(&cx, utc);
}

#[test]
fn nothing_that_was_read_by_the_old_clock_stands_under_the_new_one() {
    let review = shown("Review call", "2027-02-05 10:00", "2027-02-05 11:00");
    let net = Net {
        whole: Some(whole(&review, Vec::new())),
        ..Net::of(vec![review])
    };
    let mut cx = opened(net, "1/1/1");
    assert!(cx.find("calendar-1-1-1").is_some());
    says(&cx, "10:00 – 11:00 AM");
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, "calendar-clock");
    types(&mut cx, "calendar-look-for-place", "seoul");
    press(&mut cx, "calendar-zone-Asia/Seoul-Seoul");
    says(&cx, "Seoul time");
    assert!(cx.find("calendar-1-1-1").is_none());
    assert!(cx.find("calendar-coming").is_some());
    says_no(&cx, "10:00 – 11:00 AM");
}

#[test]
fn a_city_nobody_knows_says_what_to_try() {
    let mut cx = opened(Net::of(Vec::new()), "");
    press(&mut cx, "calendar-clock");
    types(&mut cx, "calendar-look-for-place", "Nowhere at all");
    says(&cx, say!(no_such_place));
}

#[test]
fn whatever_letter_a_city_begins_with_the_calendar_goes_on() {
    for (locale, offset) in [("en-GB", 0), ("ko-KR", 540)] {
        let mut cx = handled(Net::of(Vec::new()));
        cx.simulate_locale(&[locale]);
        cx.simulate_resize(1440., 900.);
        cx.open::<Calendar>();
        cx.simulate_offset(offset);
        seat(&mut cx, "");
        press(&mut cx, "calendar-clock");
        for letter in 'a'..='z' {
            types(&mut cx, "calendar-look-for-place", &letter.to_string());
        }
    }
    let mut cx = opened(Net::of(Vec::new()), "");
    press(&mut cx, "calendar-clock");
    types(&mut cx, "calendar-look-for-place", "taizhou");
    press(&mut cx, "calendar-zone-Asia/Shanghai-Taizhou");
    assert_eq!(by_zone(&cx).as_deref(), Some("Asia/Shanghai"));
}

/// Denver and Phoenix have one clock today and part in March.
#[test]
fn an_event_says_whose_clock_it_goes_by_where_the_device_leaves_that_open() {
    let mut cx = handled(Net::of(Vec::new()));
    cx.simulate_locale(&["en-US"]);
    cx.simulate_resize(1440., 900.);
    cx.open::<Calendar>();
    cx.simulate_offset(-7 * 60);
    seat(&mut cx, "");
    assert!(cx.find("calendar-elsewhere").is_none());
    press(&mut cx, "calendar-new");
    press(&mut cx, "calendar-form-clock");
    types(&mut cx, "calendar-look-for-place", "Phoenix");
    press(&mut cx, "calendar-zone-America/Phoenix-Phoenix");
    types(&mut cx, "calendar-form-title", "Packaging");
    press(&mut cx, "calendar-form-save");
    let [Op::Create { when, .. }] = &sent(&cx)[..] else {
        panic!("one op makes an event: {:?}", sent(&cx));
    };
    let five = hour("2027-02-03 05:00", "2027-02-03 06:00", "America/Phoenix");
    assert_eq!(*when, five);
}
