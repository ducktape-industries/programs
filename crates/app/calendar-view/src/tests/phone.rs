//! The calendar on a phone: the days under each other, and one page at a time.
use super::made::{due, joined, shown, whole};
use super::*;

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

#[test]
fn a_phone_lists_the_days_that_hold_something() {
    let mut cx = on_a_phone(Net::of(week()), "");
    says(&cx, "Wed 3");
    says(&cx, "4 PM");
    says(&cx, "Fri 5");
    says_no(&cx, "Thu 4");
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

/// Has a finger rest on something.
fn holds(cx: &mut TestAppContext, name: &str) {
    cx.simulate_aux_click(name);
    cx.run_until_parked();
}

#[test]
fn what_a_finger_holds_is_acted_on_where_it_stands() {
    let mut cx = on_a_phone(Net::of(week()), "");
    holds(&mut cx, "calendar-1-1-1-on-20852");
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
fn a_week_on_a_phone_is_seven_days_from_the_one_looked_at() {
    let items = vec![
        shown("Stocktaking", "2027-02-09 09:00", "2027-02-09 10:00"),
        joined(due("Tax return", "2027-02-10"), 2, &[]),
    ];
    let mut cx = on_a_phone(Net::of(items), "");
    says(&cx, "3 Feb – 9 Feb");
    says(&cx, "Stocktaking");
    says_no(&cx, "Tax return");
    press(&mut cx, "calendar-ahead");
    says(&cx, "10 Feb – 16 Feb");
    says_no(&cx, "Stocktaking");
    says(&cx, "Tax return");
}

#[test]
fn even_an_empty_week_names_the_days_it_covers_across_a_year() {
    let mut cx = on_a_phone(Net::of(Vec::new()), "day/2026-12-31");
    says(&cx, "31 Dec – 6 Jan");
    says(&cx, say!(nothing_on_these_days));
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, "calendar-ahead");
    says(&cx, "7 Jan – 13 Jan");
    assert!(cx.find("calendar-coming").is_some());
    says_no(&cx, say!(nothing_on_these_days));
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
fn agenda_and_plan_can_lift_the_last_line_clear_of_the_bottom_corner() {
    let mut cx = on_a_phone(Net::of(week()), "");
    let end = Some(view::relative(0.5).into());
    assert_eq!(cx.style("calendar-list-end").size.height, end);
    press(&mut cx, "calendar-spans");
    picks(&mut cx, say!(plan));
    says(&cx, "1 Feb – 14 Mar");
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
