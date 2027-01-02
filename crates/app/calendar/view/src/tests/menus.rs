//! Whatever stands on the calendar is acted on where it stands: under the pointer, or under what holds
//! the keys.
use view::methods::ClipboardWrite;
use view::{Modifiers, MouseButton, MouseDownEvent, Point, px};

use super::made::{FIRST, joined, listed, shown, whole, with};
use super::*;

const REVIEW: &str = "calendar-3-1-1";
/// What hears the right button over it.
const OVER_THE_REVIEW: &str = "calendar-3-1-1-over-it";
const MENU: &str = "calendar-here";
/// Friday, which the review is on.
const FRIDAY: &str = "calendar-day-20854-all";

fn plan() -> Net {
    let review = shown("Review call", "2027-02-05 10:00", "2027-02-05 11:00");
    Net::of(vec![
        joined(review, 3, &[]),
        listed("Holidays", "Waitangi Day", "2027-02-06"),
    ])
}

fn presses(cx: &mut TestAppContext, name: &str, button: MouseButton, click_count: usize) {
    let press = MouseDownEvent {
        button,
        position: Point {
            x: px(300.),
            y: px(200.),
        },
        modifiers: Modifiers::default(),
        click_count,
        first_mouse: false,
    };
    cx.simulate_mouse_down(name, press);
    cx.run_until_parked();
}

fn right(cx: &mut TestAppContext, name: &str) {
    presses(cx, name, MouseButton::Right, 1);
}

/// When the event begins that the form makes.
fn begins(cx: &mut TestAppContext) -> String {
    types(cx, "calendar-form-title", "Packaging");
    press(cx, "calendar-form-save");
    match &sent(cx)[..] {
        [Op::Create { when, .. }] => when.starts.clone(),
        other => panic!("one op makes an event: {other:?}"),
    }
}

#[test]
fn a_right_press_on_a_day_makes_an_event_there() {
    let mut cx = month_of(plan());
    right(&mut cx, FRIDAY);
    cx.assert_anchored(MENU, view::wire::Anchor::TopLeft, [300., 200.]);
    picks(&mut cx, say!(new_event));
    assert!(cx.find(MENU).is_none());
    assert_eq!(begins(&mut cx), "2027-02-05 10:00");
}

#[test]
fn a_day_pressed_twice_makes_an_event_at_once_and_pressed_once_makes_none() {
    let mut cx = month_of(plan());
    presses(&mut cx, FRIDAY, MouseButton::Left, 1);
    assert!(cx.find("calendar-form-title").is_none());
    presses(&mut cx, FRIDAY, MouseButton::Left, 2);
    assert_eq!(begins(&mut cx), "2027-02-05 10:00");
}

#[test]
fn a_day_of_a_month_opens_from_its_menu() {
    let mut cx = month_of(plan());
    right(&mut cx, FRIDAY);
    picks(&mut cx, say!(open_this_day));
    assert!(cx.find("calendar-hours").is_some());
    says(&cx, "Friday 5 February");
}

#[test]
fn a_right_press_on_an_hour_makes_an_event_at_that_hour() {
    let mut cx = opened(plan(), "");
    right(&mut cx, "calendar-at-20853-900");
    picks(&mut cx, say!(new_event));
    assert_eq!(begins(&mut cx), "2027-02-04 15:00");
}

#[test]
fn whoever_makes_an_event_is_told_what_else_they_have_then() {
    let review = shown("Review call", "2027-02-05 10:00", "2027-02-05 11:00");
    let mut cx = opened(Net::of(vec![with(joined(review, 3, &[]), &[MINA])]), "");
    right(&mut cx, "calendar-at-20854-600");
    picks(&mut cx, say!(new_event));
    says(&cx, "You are at Review call then");
    assert!(cx.find("calendar-form-free").is_none());
}

#[test]
fn a_right_press_on_an_event_is_about_that_event_and_not_its_day() {
    for by_month in [false, true] {
        let mut cx = if by_month {
            month_of(plan())
        } else {
            opened(plan(), "")
        };
        right(&mut cx, OVER_THE_REVIEW);
        says(&cx, say!(change));
        says(&cx, say!(move_it));
        says_no(&cx, say!(open_this_day));
        picks(&mut cx, say!(call_off));
        let all = Op::CallOff {
            event: 3,
            time: None,
        };
        assert_eq!(sent(&cx), [all]);
        assert!(cx.find(MENU).is_none());
    }
}

#[test]
fn the_link_of_an_event_is_copied() {
    let mut cx = opened(plan(), "");
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    right(&mut cx, OVER_THE_REVIEW);
    picks(&mut cx, say!(copy_link));
    says(&cx, say!(link_copied));
    let copied = cx.host().requests::<ClipboardWrite>();
    let own = "duck://example-0a1b2c3d/@ducktape-industries/calendar/3";
    assert_eq!(copied, [own]);
}

#[test]
fn the_keys_open_the_menu_under_what_holds_them() {
    let mut cx = opened(plan(), "");
    cx.simulate_focus(REVIEW);
    cx.simulate_key_down(REVIEW, "shift-f10");
    cx.run_until_parked();
    assert!(cx.find(MENU).is_none(), "it isn't known where that lies");
    cx.simulate_bounds("calendar-here-anchor", (400., 300.), (160., 54.));
    cx.run_until_parked();
    cx.assert_anchored(MENU, view::wire::Anchor::TopLeft, [400., 354.]);
    cx.simulate_dismiss("calendar-here-over");
    cx.run_until_parked();
    assert!(cx.find(MENU).is_none());
    // what the menu was asked for on has the keys again
    cx.simulate_key_down(REVIEW, "down");
    assert_eq!(sent(&cx), []);
}

#[test]
fn the_menu_of_the_open_event_stands_at_its_button() {
    let mut net = plan();
    net.whole = Some(whole(&net.items[0], Vec::new()));
    let mut cx = opened(net, "3/1/1");
    opens_its_menu(&mut cx);
    cx.assert_anchored(MENU, view::wire::Anchor::TopRight, [1408., 92.]);
    says(&cx, say!(move_it));
}

#[test]
fn a_time_called_off_is_brought_back_where_it_stands() {
    let mut net = plan();
    if let Thing::Event(shown) = &mut net.items[0] {
        shown.stands = calendar_contract::Stands::CalledOff;
        shown.repeats = true;
    }
    let mut cx = opened(net, "");
    right(&mut cx, REVIEW);
    says_no(&cx, say!(move_it));
    picks(&mut cx, say!(bring_it_back));
    let back = Op::BringBack {
        event: 3,
        time: Some(FIRST),
    };
    assert_eq!(sent(&cx), [back]);
}
