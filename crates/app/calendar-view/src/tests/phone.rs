//! The calendar on a phone: the days under each other, and one page at a time.
use super::made::{due, joined, shown, whole};
use super::*;
use crate::days::{At, Day};

const PHONE: (f32, f32) = (390., 844.);

fn on_a_phone(net: Net, route: &str) -> TestAppContext {
    let mut cx = handled(net);
    cx.simulate_resize(PHONE.0, PHONE.1);
    cx.open::<Calendar>();
    cx.simulate_touch(true);
    seat(&mut cx, route);
    cx
}

fn week() -> Vec<Thing> {
    vec![
        shown("Pay review", "2027-02-03 16:00", "2027-02-03 16:30"),
        joined(due("Landing page done", "2027-02-05"), 2, &[]),
    ]
}

fn day(text: &str) -> Day {
    At::read(text).expect("a day").day
}

/// The days are scrolled until this one is the first in sight.
fn scrolls_to(cx: &mut TestAppContext, first: &str) {
    let what_it_holds = (day(first) - day("1900-01-01")) as usize * 2 + 1;
    cx.simulate_range("calendar-list", what_it_holds..what_it_holds + 18);
    cx.run_until_parked();
}

#[test]
fn a_booked_wait_on_the_phone_follows_the_device_clock() {
    let utc = "2027-02-03 17:50 UTC";
    let check = made::waiting(utc, Some(NOW + 368 * 60_000));
    let mut cx = handled(Net::of(vec![check]));
    cx.simulate_locale(&["ko-KR"]);
    cx.simulate_resize(PHONE.0, PHONE.1);
    cx.open::<Calendar>();
    cx.simulate_touch(true);
    // A view reads the device's offset with a head, so it is there before the first one.
    cx.simulate_offset(540);
    seat(&mut cx, "");
    says(&cx, "내일 오전 2:50까지 대기");
    says_no(&cx, utc);
}

#[test]
fn a_phone_lists_every_day_with_what_it_holds() {
    let mut cx = on_a_phone(Net::of(week()), "");
    says(&cx, "Wed 3 Feb");
    says(&cx, "4 PM");
    says(&cx, "Thu 4 Feb");
    says(&cx, "Fri 5 Feb");
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(month));
    says(&cx, "Feb 2027");
    assert!(
        cx.find("calendar-menu").is_none(),
        "the sheet is gone once it was answered"
    );
    press(&mut cx, "calendar-ahead");
    says(&cx, "Mar 2027");
    press(&mut cx, "calendar-today");
    says(&cx, "Feb 2027");
}

#[test]
fn a_month_on_a_phone_names_what_a_day_holds_and_counts_what_it_has_no_room_for() {
    let mut items = week();
    let hours = [(3, "09"), (4, "10"), (5, "11"), (6, "13")];
    items.extend(hours.map(|(event, hour)| {
        let at = |minute: &str| format!("2027-02-10 {hour}:{minute}");
        let tasting = shown(&format!("Tasting {hour}"), &at("00"), &at("30"));
        joined(tasting, event, &[])
    }));
    let mut cx = on_a_phone(Net::of(items), "");
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(month));
    cx.simulate_bounds("calendar-month-ground", (0., 0.), (390., 600.));
    cx.run_until_parked();
    says(&cx, "Pay review");
    says(&cx, "Landing page done");
    says(&cx, "Tasting 10");
    says_no(&cx, "Tasting 11");
    says(&cx, "+2");
    press(&mut cx, "calendar-day-20859");
    says(&cx, "Tasting 13");
}

/// Has a finger rest on something.
fn holds(cx: &mut TestAppContext, name: &str) {
    cx.simulate_aux_click(name);
    cx.run_until_parked();
}

const PAY_REVIEW: &str = "calendar-1-1-1-on-20852";
/// Where the row of the pay review lies on the screen, and the days after it.
const WEDNESDAY: (f32, f32) = (0., 150.);
const FRIDAY: (f32, f32) = (0., 250.);

/// A finger holds the pay review until it is lifted, and the days have told where they lie.
fn lifts_the_pay_review(cx: &mut TestAppContext) {
    holds(cx, PAY_REVIEW);
    assert!(cx.find("calendar-lifted").is_some());
    for (day, (left, middle)) in [(20_852, WEDNESDAY), (20_854, FRIDAY)] {
        let lies = format!("calendar-day-{day}-all-lies");
        cx.simulate_bounds(&lies, (left, middle - 50.), (PHONE.0, 100.));
    }
    goes_over(cx, PAY_REVIEW, WEDNESDAY);
}

#[test]
fn a_finger_takes_a_thing_to_another_day_at_the_same_hour() {
    let mut cx = on_a_phone(Net::of(week()), "");
    lifts_the_pay_review(&mut cx);
    goes_over(&mut cx, PAY_REVIEW, FRIDAY);
    lets_go_at(&mut cx, PAY_REVIEW, FRIDAY);
    let sent = sent(&cx);
    let [Op::Move { moves }] = sent.as_slice() else {
        panic!("it goes at once: {sent:?}");
    };
    let to = (moves[0].starts.as_str(), moves[0].ends.as_deref());
    assert_eq!(to, ("2027-02-05 16:00", Some("2027-02-05 16:30")));
    assert!(cx.find("calendar-lifted").is_none());
    assert!(cx.find("calendar-menu").is_none());
}

#[test]
fn what_a_finger_brings_back_or_is_cut_off_with_stays() {
    let mut cx = on_a_phone(Net::of(week()), "");
    lifts_the_pay_review(&mut cx);
    goes_over(&mut cx, PAY_REVIEW, FRIDAY);
    lets_go_at(&mut cx, PAY_REVIEW, WEDNESDAY);
    assert!(cx.find("calendar-lifted").is_none());
    assert!(cx.find("calendar-menu").is_none(), "it was no press");
    lifts_the_pay_review(&mut cx);
    goes_over(&mut cx, PAY_REVIEW, FRIDAY);
    cx.simulate_press_cancel(PAY_REVIEW);
    cx.run_until_parked();
    assert!(cx.find("calendar-lifted").is_none());
    assert!(cx.find("calendar-day-20854-all-lies").is_none());
    assert!(sent(&cx).is_empty());
}

#[test]
fn what_a_finger_holds_is_acted_on_where_it_stands() {
    let mut cx = on_a_phone(Net::of(week()), "");
    holds(&mut cx, PAY_REVIEW);
    lets_go_at(&mut cx, PAY_REVIEW, WEDNESDAY);
    picks(&mut cx, say!(move_it));
    assert!(cx.find("calendar-move").is_some());
    cx.simulate_dismiss("calendar-move");
    cx.run_until_parked();
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(month));
    cx.simulate_bounds("calendar-month-ground", (0., 0.), (390., 600.));
    cx.run_until_parked();
    holds(&mut cx, "calendar-day-20854");
    says(&cx, "Friday 5 February");
    picks(&mut cx, say!(new_event));
    assert!(cx.find("calendar-form-title").is_some());
    says(&cx, "Friday 5 February");
}

#[test]
fn a_day_of_the_list_that_a_finger_holds_makes_an_event_there() {
    let mut cx = on_a_phone(Net::of(week()), "");
    holds(&mut cx, "calendar-day-20854");
    says(&cx, "Friday 5 February");
    picks(&mut cx, say!(new_event));
    assert!(cx.find("calendar-form-title").is_some());
}

#[test]
fn the_days_go_on_after_these_and_before_them_and_today_brings_them_back() {
    let items = vec![
        shown("Stocktaking", "2027-06-16 09:00", "2027-06-16 10:00"),
        joined(due("Tax return", "2026-12-31"), 2, &[]),
    ];
    let mut cx = on_a_phone(Net::of(items), "");
    says(&cx, "Feb 2027");
    says_no(&cx, "Stocktaking");
    says_no(&cx, "Tax return");
    scrolls_to(&mut cx, "2027-06-14");
    says(&cx, "Jun 2027");
    says(&cx, "Stocktaking");
    scrolls_to(&mut cx, "2026-12-28");
    says(&cx, "Dec 2026");
    says(&cx, "Tax return");
    press(&mut cx, "calendar-today");
    says(&cx, "Feb 2027");
    press(&mut cx, "calendar-ahead");
    assert_eq!(words_in(cx.node("calendar-day-in-sight")), ["Wed 10 Feb"]);
}

fn words_in(node: &view::wire::Node) -> Vec<&str> {
    let within = node.children().iter().flat_map(words_in);
    node.text().into_iter().chain(within).collect()
}

#[test]
fn what_a_day_holds_is_never_under_the_name_of_another() {
    let items = vec![shown("Stocktaking", "2027-06-16 09:00", "2027-06-16 10:00")];
    let mut cx = on_a_phone(Net::of(items), "");
    let wednesday = day("2027-06-16");
    let name = format!("calendar-day-{wednesday}");
    let is_said = |cx: &TestAppContext| {
        let words = &cx.node(&name).children()[0];
        let style = &cx.styles()[words.style().unwrap()];
        style.visibility.is_none()
    };
    scrolls_to(&mut cx, "2027-06-14");
    assert_eq!(words_in(cx.node("calendar-day-in-sight")), ["Mon 14 Jun"]);
    assert!(is_said(&cx));
    // the name of the day comes to the top of the list, and what the day holds stands under it
    let place = (wednesday - day("1900-01-01")) as usize * 2;
    cx.simulate_range("calendar-list", place..place + 18);
    cx.run_until_parked();
    assert_eq!(words_in(cx.node("calendar-day-in-sight")), ["Wed 16 Jun"]);
    assert!(!is_said(&cx), "it is said once");
    let its = words_in(cx.node(&format!("{name}-all")));
    assert!(its.contains(&"Stocktaking"), "{its:?}");
}

/// Whose days were read last.
fn read_of(cx: &TestAppContext) -> Vec<u64> {
    let asked = cx.host().requests::<Asked<Contract>>().into_iter();
    let mut whose = asked.filter_map(|asked| match asked {
        Query::Days { of, .. } => Some(of),
        _ => None,
    });
    whose.next_back().expect("the days are read")
}

#[test]
fn a_reader_has_their_own_days_alone_at_a_press_and_everybodys_again() {
    let mut cx = on_a_phone(Net::of(week()), "");
    let everybodys = read_of(&cx);
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(what_stands_here));
    press(&mut cx, "calendar-of-mine");
    checked(&cx, "calendar-shows-15", true);
    checked(&cx, "calendar-shows-18", false);
    press(&mut cx, "calendar-shows-18");
    checked(&cx, "calendar-shows-18", true);
    assert_eq!(read_of(&cx), [MINA, JUN]);
    press(&mut cx, "calendar-shows-18");
    checked(&cx, "calendar-shows-18", false);
    cx.simulate_dismiss("calendar-whose-sheet");
    cx.run_until_parked();
    assert_eq!(read_of(&cx), [MINA]);
    press(&mut cx, "calendar-narrowed");
    assert_eq!(read_of(&cx), everybodys);
    assert!(cx.find("calendar-narrowed").is_none());
}

#[test]
fn the_people_search_does_not_offer_programs_with_matching_names() {
    let mut cx = on_a_phone(Net::default(), "");
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(what_stands_here));
    cx.host().handle::<Asked<identity_role::Contract>>(|asked| {
        let accounts = [
            Known::from(Profile {
                number: JUN,
                name: "Jun".into(),
                kind: Whose::User,
            }),
            Known::from(Profile {
                number: 30,
                name: "journal".into(),
                kind: Whose::System("journal".into()),
            }),
        ];
        Ok(found(&accounts, &asked).expect("identity"))
    });
    types(&mut cx, "calendar-look-for-whom", "j");
    assert!(cx.find("calendar-shows-18").is_some());
    assert!(cx.find("calendar-shows-30").is_none());
}

#[test]
fn a_day_of_the_list_that_is_not_read_yet_does_not_look_free() {
    let mut cx = on_a_phone(Net::of(Vec::new()), "day/2026-12-31");
    says(&cx, "Dec 2026");
    let comes = |text: &str| format!("calendar-day-{}-coming", day(text));
    assert!(cx.find(&comes("2026-12-31")).is_none());
    cx.host().never::<Asked<Contract>>();
    scrolls_to(&mut cx, "2027-06-14");
    says(&cx, "Mon 14 Jun");
    assert!(cx.find(&comes("2027-06-14")).is_some());
}

#[test]
fn a_clock_stands_on_the_first_line_of_a_name() {
    let cx = on_a_phone(Net::of(week()), "");
    let from_the_top = div().items_start().style().align_items;
    assert_eq!(
        cx.style("calendar-1-1-1-on-20852").align_items,
        from_the_top
    );
}

#[test]
fn a_plan_can_lift_the_last_line_clear_of_the_bottom_corner() {
    let mut cx = on_a_phone(Net::of(week()), "");
    let end = Some(view::relative(0.5).into());
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(plan));
    says(&cx, "Feb – Mar");
    assert_eq!(cx.style("calendar-list-end").size.height, end);
}

#[test]
fn on_a_phone_the_three_answers_share_the_width_of_the_page() {
    let meeting = made::with(week().remove(0), &[MINA, JUN]);
    let net = Net {
        whole: Some(whole(&meeting, Vec::new())),
        ..Net::of(vec![meeting])
    };
    let mut cx = on_a_phone(net, "");
    press(&mut cx, "calendar-1-1-1-on-20852");
    assert_eq!(
        cx.style("calendar-answers").size.width,
        Some(view::relative(1.).into())
    );
    let lines = cx.texts();
    let answer = lines.iter().position(|s| s == "Maybe").unwrap();
    let names = lines.iter().position(|s| s.contains("answered")).unwrap();
    assert!(
        answer < names,
        "wrapping names must not move the answer under a finger"
    );
    press(&mut cx, "calendar-answer-No");
    assert!(matches!(
        sent(&cx).as_slice(),
        [Op::Answer {
            answer: Answer::No,
            ..
        }]
    ));
}

#[test]
fn an_event_is_a_page_of_its_own_and_goes_back_to_the_days() {
    let items = week();
    let net = Net {
        whole: Some(whole(&items[1], Vec::new())),
        ..Net::of(items)
    };
    let mut cx = on_a_phone(net, "");
    press(&mut cx, "calendar-2-1-1-on-20854");
    is_at(&cx, "2/1/1");
    says(&cx, "By Friday 5 February");
    says_no(&cx, "Pay review");
    cx.simulate_back();
    cx.run_until_parked();
    says(&cx, "Pay review");
}

#[test]
fn a_future_deadline_can_come_before_a_step_finishes_without_being_late() {
    let before = shown("Send proofs", "2027-02-05 11:00", "2027-02-05 12:00");
    let mut deadline = joined(due("Print menu", "2027-02-05"), 2, &[1]);
    let Thing::Event(event) = &mut deadline else {
        unreachable!()
    };
    event.is_early = true;
    let net = Net {
        whole: Some(whole(&deadline, vec![made::step(&before)])),
        ..Net::of(vec![before, deadline])
    };
    let mut cx = on_a_phone(net, "");
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(plan));
    says(&cx, "Due Fri 5 Feb");
    says_no(&cx, "was due");
    says_no(&cx, "Was due");
    press(&mut cx, "calendar-2-1-1-step");
    says(&cx, say!(it_comes_too_early));
    says_no(&cx, say!(late));
    assert_eq!(
        cx.texts()
            .iter()
            .filter(|text| text.as_str() == say!(it_comes_too_early))
            .count(),
        1
    );
    says_no(&cx, "Before Send proofs");
}

#[test]
fn a_deadline_alone_is_one_row_and_a_missed_one_says_so_when_opened() {
    let item = due("Samples back", "2027-02-02");
    let mut cx = on_a_phone(
        Net {
            whole: Some(whole(&item, Vec::new())),
            ..Net::of(vec![item])
        },
        "",
    );
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(plan));
    assert_eq!(
        cx.texts()
            .iter()
            .filter(|text| text.contains("Samples back"))
            .count(),
        1
    );
    press(&mut cx, "calendar-1-1-1-step");
    says(&cx, say!(late));
}

#[test]
fn a_new_events_deadline_check_has_a_visible_label() {
    let mut cx = on_a_phone(Net::of(Vec::new()), "");
    press(&mut cx, "calendar-new");
    says(&cx, say!(has_to_be_done_by_then));
}

#[test]
fn somebody_found_for_a_new_event_is_a_row_a_finger_picks() {
    let mut cx = on_a_phone(Net::of(Vec::new()), "");
    press(&mut cx, "calendar-new");
    types(&mut cx, "calendar-form-who", "Ju");
    assert!(cx.find(&format!("calendar-form-brings-{JUN}")).is_some());
}

#[test]
fn an_event_is_looked_for_from_the_menu_of_the_days_and_opens_as_its_page() {
    let tasting = joined(
        shown("Wine tasting", "2026-11-12 15:00", "2026-11-12 16:00"),
        9,
        &[],
    );
    let net = Net {
        whole: Some(whole(&tasting, Vec::new())),
        ..Net::of(vec![tasting])
    };
    let mut cx = on_a_phone(net, "");
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(look_for_an_event));
    let field = "calendar-look-for-event";
    assert!(has_the_keys(&cx, field));
    types(&mut cx, field, "wine");
    press(&mut cx, "calendar-found-9");
    is_at(&cx, "9/1/1");
    assert!(cx.find("calendar-event").is_some());
}
