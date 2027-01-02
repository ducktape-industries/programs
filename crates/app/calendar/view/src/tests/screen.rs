//! The days on a computer, the event beside them and the form over them.
use calendar_contract::Seat;
use view::design;
use view::wire::WidgetCommand;

use super::made::{FIRST, due, joined, repeating, shift, shown, step, whole, with};
use super::*;

/// A review on Friday that a page waits for, and a launch after that page.
fn plan() -> Vec<Thing> {
    let review = shown("Review call", "2027-02-05 10:00", "2027-02-05 11:00");
    let launch = shown("Launch", "2027-02-09 10:00", "2027-02-09 11:00");
    vec![
        with(joined(review, 3, &[]), &[MINA, JUN]),
        joined(due("Landing page done", "2027-02-05"), 2, &[3]),
        with(joined(launch, 4, &[2]), &[MINA]),
    ]
}

/// The review in the hours of its day.
const REVIEW: &str = "calendar-3-1-1";

/// A hand that let go where it took hold pressed.
fn lets_go(cx: &mut TestAppContext, name: &str) {
    cx.simulate_release(name);
    cx.run_until_parked();
}

fn moved(event: u64, starts: &str, ends: Option<&str>) -> Moved {
    Moved {
        event,
        time: FIRST,
        starts: starts.into(),
        ends: ends.map(str::to_owned),
        zone: Some("Europe/London".into()),
    }
}

#[test]
fn a_week_shows_what_stands_on_it_and_a_press_opens_an_event_beside_it() {
    let items = plan();
    let net = Net {
        whole: Some(whole(&items[0], Vec::new())),
        ..Net::of(items)
    };
    let mut cx = opened(net, "");
    says(&cx, "1 – 7 February 2027");
    says(&cx, "Review call");
    says(&cx, "10:00 – 11:00 AM");
    says(&cx, "Landing page done");
    // on Tuesday of the week after
    says_no(&cx, "Launch");
    lets_go(&mut cx, REVIEW);
    is_at(&cx, "3/1/1");
    says(&cx, "Friday 5 February, 10:00 – 11:00 AM");
    says(&cx, "example.org");
    press(&mut cx, "calendar-answer-Yes");
    assert_eq!(
        sent(&cx),
        [Op::Answer {
            event: 3,
            time: Some(FIRST),
            answer: Answer::Yes
        }]
    );
}

#[test]
fn a_turned_week_is_there_at_once_and_one_not_yet_read_is_not_an_empty_week() {
    let mut cx = opened(Net::of(plan()), "");
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, "calendar-ahead");
    says(&cx, "Launch");
    press(&mut cx, "calendar-ahead");
    assert!(cx.find("calendar-coming").is_some());
}

#[test]
fn a_meeting_stands_in_two_days_but_only_begins_once() {
    let night = shown("Night bake", "2027-02-03 22:00", "2027-02-04 02:00");
    let mut cx = opened(Net::of(vec![night]), "");
    says(&cx, "10 PM – 2 AM");
    says(&cx, "Until 2 AM");
    press(&mut cx, "calendar-day-20853");
    says(&cx, "Night bake");
    says(&cx, "Until 2 AM");
    says_no(&cx, "10 PM –");
}

fn busy_thursday() -> Vec<Thing> {
    [
        ("Interview: head of the roastery", "13:00", "14:00"),
        ("Dentist", "13:00", "14:00"),
        ("Delivery of the big ovens", "13:15", "15:00"),
        (
            "Call with the harbour office about the parking",
            "13:30",
            "14:30",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, from, to))| {
        let item = shown(
            name,
            &format!("2027-02-04 {from}"),
            &format!("2027-02-04 {to}"),
        );
        joined(item, i as u64 + 1, &[])
    })
    .collect()
}

#[test]
fn a_busy_day_has_room_for_each_lane_and_a_drag_begins_in_its_own_lane() {
    let mut cx = opened(Net::of(busy_thursday()), "");
    assert_eq!(
        cx.style("calendar-day-20853").size.width,
        Some(view::relative(0.4).into())
    );
    assert_eq!(
        cx.style("calendar-day-20854").size.width,
        Some(view::relative(0.1).into())
    );
    cx.simulate_bounds("calendar-ground", (0., 0.), (1000., 1344.));
    cx.simulate_drag("calendar-4-1-1", 100., 0.);
    cx.run_until_parked();
    lets_go(&mut cx, "calendar-4-1-1");
    let moves = vec![moved(4, "2027-02-05 13:30", Some("2027-02-05 14:30"))];
    assert_eq!(sent(&cx), [Op::Move { moves }]);
}

#[test]
fn what_is_taken_by_hand_moves_at_once_where_nothing_waits_for_it() {
    let mut cx = opened(Net::of(plan()), "");
    cx.simulate_bounds("calendar-ground", (0., 0.), (1280., 1344.));
    // an hour down, and a day to the left
    cx.simulate_drag(REVIEW, -200., 56.);
    cx.run_until_parked();
    lets_go(&mut cx, REVIEW);
    let moves = vec![moved(3, "2027-02-04 11:00", Some("2027-02-04 12:00"))];
    assert_eq!(sent(&cx), [Op::Move { moves }]);
    says(&cx, "Review call moved: Tomorrow, 11 AM");
    // its row, as it was read last, still says where it was
    says_no(&cx, "10:00 – 11:00 AM");
}

#[test]
fn the_last_quarter_hour_has_room_for_a_name_but_still_starts_at_a_quarter_to_midnight() {
    let mut cx = opened(Net::of(plan()), "");
    cx.simulate_bounds("calendar-ground", (0., 0.), (1280., 1344.));
    cx.simulate_drag(REVIEW, 0., 770.);
    cx.run_until_parked();
    lets_go(&mut cx, REVIEW);
    let moves = vec![moved(3, "2027-02-05 23:45", Some("2027-02-06 00:45"))];
    assert_eq!(sent(&cx), [Op::Move { moves }]);
}

#[test]
fn what_could_not_be_moved_is_back_where_it_was_and_the_page_says_why() {
    let mut cx = opened(Net::of(plan()), "");
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(refused("refused", "Mina called it off")));
    cx.simulate_bounds("calendar-ground", (0., 0.), (1280., 1344.));
    cx.simulate_drag(REVIEW, -200., 56.);
    cx.run_until_parked();
    lets_go(&mut cx, REVIEW);
    says(&cx, "Mina called it off");
    says(&cx, "10:00 – 11:00 AM");
}

#[test]
fn the_keys_take_a_thing_along_and_enter_leaves_it_there() {
    let mut cx = opened(Net::of(plan()), "");
    let down = |cx: &mut TestAppContext, keys: &[&str]| {
        for key in keys {
            cx.simulate_key_down(REVIEW, key);
            cx.run_until_parked();
        }
    };
    cx.simulate_focus(REVIEW);
    // an arrow alone is no move, and what is taken along goes back at any key but Enter
    down(&mut cx, &["down", "alt-down", "escape"]);
    assert_eq!(
        cx.heard().last(),
        Some(&say!(stays_where_it_is, name = "Review call"))
    );
    down(&mut cx, &["alt-left", "down", "down", "down", "down"]);
    assert_eq!(sent(&cx), []);
    cx.simulate_enter(REVIEW);
    cx.run_until_parked();
    let moves = vec![moved(3, "2027-02-04 11:00", Some("2027-02-04 12:00"))];
    assert_eq!(sent(&cx), [Op::Move { moves }]);
    says(&cx, "Review call moved: Tomorrow, 11 AM");
}

#[test]
fn shift_moves_its_end_alone_and_no_key_takes_it_off_the_days_that_are_shown() {
    let mut cx = opened(Net::of(plan()), "");
    cx.simulate_focus(REVIEW);
    // on Friday, with two days after it in the week
    for key in ["alt-right", "right", "right", "right", "escape"] {
        cx.simulate_key_down(REVIEW, key);
        cx.run_until_parked();
    }
    for key in ["alt-shift-down", "down"] {
        cx.simulate_key_down(REVIEW, key);
        cx.run_until_parked();
    }
    cx.simulate_enter(REVIEW);
    cx.run_until_parked();
    let moves = vec![moved(3, "2027-02-05 10:00", Some("2027-02-05 11:30"))];
    assert_eq!(sent(&cx), [Op::Move { moves }]);
    says(
        &cx,
        "Review call moved: Friday 5 February, 10:00 – 11:30 AM",
    );
}

#[test]
fn the_empty_hours_are_one_stop_that_the_arrows_walk() {
    let mut cx = opened(Net::of(plan()), "");
    let hours = "calendar-empty-hours";
    cx.simulate_focus(hours);
    // from the next full hour of today, a day on and an hour down
    for key in ["right", "down", "enter"] {
        cx.simulate_key_down(hours, key);
        cx.run_until_parked();
    }
    types(&mut cx, "calendar-form-title", "Packaging");
    press(&mut cx, "calendar-form-save");
    let [Op::Create { when, .. }] = &sent(&cx)[..] else {
        panic!("one op makes an event: {:?}", sent(&cx));
    };
    assert_eq!(when.starts, "2027-02-04 13:00");
}

fn scrolls(cx: &TestAppContext, id: &str) -> impl DoubleEndedIterator<Item = (f32, f32)> {
    let asked = cx.host().requests::<view::methods::HostWidget>();
    asked.into_iter().filter_map(move |command| match command {
        WidgetCommand::ScrollTo { target, x, y } => {
            (target.last()?.name()? == id).then_some((x, y))
        }
        _ => None,
    })
}

fn scroll(cx: &TestAppContext, id: &str) -> (f32, f32) {
    scrolls(cx, id)
        .next_back()
        .unwrap_or_else(|| panic!("no scroll for {id}"))
}

fn scrolled_to(cx: &TestAppContext) -> f32 {
    scroll(cx, "calendar-hours").1
}

fn narrow_week(net: Net, route: &str) -> TestAppContext {
    let mut cx = handled(net);
    cx.simulate_resize(700., 900.);
    cx.open::<Calendar>();
    seat(&mut cx, route);
    cx
}

fn holds(root: &view::wire::Node, one: &view::wire::Node) -> bool {
    std::ptr::eq(root, one) || root.children().iter().any(|child| holds(child, one))
}

/// Whether the event that is open lies over the days, rather than beside them.
fn is_over_the_days(cx: &TestAppContext) -> bool {
    cx.find("calendar-side-over")
        .is_some_and(|wrapper| wrapper.children().len() == 2)
}

#[test]
fn what_is_asked_of_an_event_that_lies_over_the_days_lies_over_the_event() {
    let items = plan();
    let net = Net {
        whole: Some(whole(&items[1], Vec::new())),
        ..Net::of(items)
    };
    let mut cx = narrow_week(net, "2/1/1");
    assert!(is_over_the_days(&cx));
    let is_seen = |cx: &TestAppContext, sheet: &str| {
        let event = &cx.node("calendar-side-over").children()[1];
        holds(event, cx.node(sheet))
    };
    opens_its_menu(&mut cx);
    assert!(is_seen(&cx, "calendar-here"));
    picks(&mut cx, say!(move_it));
    assert!(is_seen(&cx, "calendar-move"));
    cx.simulate_dismiss("calendar-move");
    cx.run_until_parked();
    opens_its_menu(&mut cx);
    picks(&mut cx, say!(change));
    assert!(is_seen(&cx, "calendar-form"));
}

fn shows_sunday(cx: &TestAppContext) {
    let width = design::rem(56. + 10. * 88.).to_pixels(cx.rem_size()) + design::bar_room(false);
    let x = scroll(cx, "calendar-week").0;
    assert!((x + 700. - f32::from(width)).abs() < 0.1, "week at {x}");
}

#[test]
fn opening_what_is_in_sight_and_going_back_leave_the_hours_alone() {
    for (at, id) in [(0, REVIEW), (1, "calendar-2-1-1-over")] {
        let items = plan();
        let net = Net {
            whole: Some(whole(&items[at], Vec::new())),
            ..Net::of(items)
        };
        let mut cx = opened(net, "");
        let hours = scrolls(&cx, "calendar-hours").count();
        let days = scrolls(&cx, "calendar-week").count();
        lets_go(&mut cx, id);
        assert!(cx.find("calendar-event").is_some());
        assert_eq!(scrolls(&cx, "calendar-week").count(), days);
        assert_eq!(scrolls(&cx, "calendar-hours").count(), hours);
        cx.host()
            .stream::<view::methods::HostReturn>()
            .send(Vec::new());
        cx.run_until_parked();
        assert!(cx.find("calendar-event").is_none());
        assert_eq!(scrolls(&cx, "calendar-hours").count(), hours);
    }
}

#[test]
fn a_deadline_moves_sideways_without_asking_for_an_hour() {
    let mut items = busy_thursday();
    items.push(joined(due("Menu", "2027-02-06"), 5, &[]));
    let mut cx = narrow_week(Net::of(items), "");
    let hours = scrolls(&cx, "calendar-hours").count();
    let id = "calendar-5-1-1-over";
    cx.simulate_focus(id);
    cx.simulate_key_down(id, "alt-right");
    cx.run_until_parked();
    shows_sunday(&cx);
    cx.simulate_key_down(id, "escape");
    cx.run_until_parked();
    assert_eq!(scrolls(&cx, "calendar-hours").count(), hours);
}

#[test]
fn details_coming_over_the_days_and_going_leave_them_where_they_were() {
    let items = plan();
    let net = Net {
        whole: Some(whole(&items[0], Vec::new())),
        ..Net::of(items)
    };
    let mut cx = narrow_week(net, "");
    let days = scrolls(&cx, "calendar-week").count();
    let hours = scrolls(&cx, "calendar-hours").count();
    lets_go(&mut cx, REVIEW);
    assert!(is_over_the_days(&cx));
    press(&mut cx, "calendar-side-close");
    assert!(!is_over_the_days(&cx));
    assert_eq!(scrolls(&cx, "calendar-week").count(), days);
    assert_eq!(scrolls(&cx, "calendar-hours").count(), hours);
}

#[test]
fn what_was_moved_stands_among_the_others_where_it_stands_once_it_is_read_again() {
    let fair = |event: u64, day: &str| joined(shown("Fair", day, day), event, &[]);
    let items = [
        fair(3, "2027-02-03"),
        fair(1, "2027-02-05"),
        fair(2, "2027-02-05"),
    ];
    let mut cx = opened(Net::of(items.to_vec()), "");
    cx.simulate_bounds("calendar-ground", (0., 0.), (700., 1344.));
    cx.simulate_drag("calendar-3-1-1-over", 200., 0.);
    cx.run_until_parked();
    lets_go(&mut cx, "calendar-3-1-1-over");
    let moves = vec![moved(3, "2027-02-05", None)];
    assert_eq!(sent(&cx), [Op::Move { moves }]);
    let drawn = format!("{:?}", cx.find("calendar-whole-days"));
    let place = |event: u64| drawn.find(&format!("calendar-{event}-1-1-over"));
    assert!((place(1) < place(2)) & (place(2) < place(3)), "{drawn}");
}

#[test]
fn a_press_on_a_name_leaves_the_days_standing_until_theirs_are_here() {
    let mut cx = opened(Net::of(plan()), "");
    let before = scrolls(&cx, "calendar-hours").count();
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, &format!("calendar-whose-{JUN}"));
    says(&cx, "Review call");
    assert!(cx.find("calendar-coming").is_none());
    assert_eq!(scrolls(&cx, "calendar-hours").count(), before);
}

#[test]
fn the_hours_in_sight_stay_there_while_the_days_turn_and_open_anew_after_a_month() {
    let net = Net::of(plan());
    let mut cx = opened(net.clone(), "");
    let today = "calendar-today";
    assert_eq!(cx.interactivity(today).aria.label.as_deref(), Some("Today"));
    assert!(cx.style(today).background.is_none());
    assert!(cx.style(today).border_color.is_none());
    let before = scrolls(&cx, "calendar-hours").count();
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, "calendar-ahead");
    press(&mut cx, "calendar-ahead");
    assert!(cx.find("calendar-hours").is_some(), "they aren't read yet");
    cx.host()
        .handle::<Asked<Contract>>(move |asked| net.answer(asked));
    press(&mut cx, "calendar-today");
    assert_eq!(scrolls(&cx, "calendar-hours").count(), before);
    press(&mut cx, "calendar-by-month");
    press(&mut cx, "calendar-by-week");
    assert_eq!(scrolls(&cx, "calendar-hours").count(), before + 1);
    is_topped_by(&cx, 8.);
}

#[test]
fn the_day_asked_for_and_the_hour_walked_to_stay_in_sight_in_a_wide_week() {
    let mut cx = narrow_week(Net::of(busy_thursday()), "day/2027-02-07");
    shows_sunday(&cx);
    press(&mut cx, "calendar-today");
    assert_eq!(scroll(&cx, "calendar-week").0, 0.);
    let hours = "calendar-empty-hours";
    cx.simulate_focus(hours);
    for _ in 0..4 {
        cx.simulate_key_down(hours, "right");
        cx.run_until_parked();
    }
    shows_sunday(&cx);
    is_topped_by(&cx, 9.);
}

#[test]
fn a_move_by_key_brings_the_preview_into_sight_and_escape_brings_the_meeting_back() {
    let mut cx = narrow_week(Net::of(busy_thursday()), "");
    let event = "calendar-1-1-1";
    cx.simulate_focus(event);
    for key in ["alt-right", "right", "right"] {
        cx.simulate_key_down(event, key);
        cx.run_until_parked();
    }
    shows_sunday(&cx);
    cx.simulate_key_down(event, "escape");
    cx.run_until_parked();
    assert_eq!(scroll(&cx, "calendar-week").0, 0.);
    assert_eq!(sent(&cx), []);
}

#[test]
fn an_open_event_keeps_its_day_in_sight_and_docks_wherever_the_days_can_still_be_read() {
    let sunday = joined(
        shown("Close", "2027-02-07 16:00", "2027-02-07 16:30"),
        5,
        &[],
    );
    let mut net = Net::of(busy_thursday());
    net.whole = Some(whole(&sunday, Vec::new()));
    net.items.push(sunday);
    let mut cx = narrow_week(net, "5/1/1");
    shows_sunday(&cx);
    cx.simulate_resize(500., 900.);
    cx.run_until_parked();
    assert!(cx.find("calendar-hours").is_none());
    cx.simulate_resize(970., 900.);
    cx.run_until_parked();
    assert!(is_over_the_days(&cx));
    cx.simulate_resize(1100., 900.);
    cx.run_until_parked();
    assert!(!is_over_the_days(&cx));
    assert_eq!(
        scroll(&cx, "calendar-week").0,
        0.,
        "the whole week is in sight"
    );
    cx.simulate_resize(1440., 900.);
    cx.run_until_parked();
    assert!(!is_over_the_days(&cx));
    assert!(cx.find("calendar-event").is_some());
    is_topped_by(&cx, 13.);
    cx.simulate_resize(700., 900.);
    cx.run_until_parked();
    shows_sunday(&cx);
    press(&mut cx, "calendar-side-close");
    shows_sunday(&cx);
}

#[test]
fn an_open_lane_is_in_sight_even_when_the_day_itself_is_wider_than_the_window() {
    let items = (1..=11)
        .map(|n| {
            joined(
                shown("Review", "2027-02-04 13:00", "2027-02-04 14:00"),
                n,
                &[],
            )
        })
        .collect::<Vec<_>>();
    let net = Net {
        whole: Some(whole(&items[10], Vec::new())),
        ..Net::of(items)
    };
    let cx = narrow_week(net, "11/1/1");
    let edge = design::rem(56. + 14. * 88.).to_pixels(cx.rem_size()) + design::bar_room(false);
    assert!((scroll(&cx, "calendar-week").0 + 700. - f32::from(edge)).abs() < 0.1);
}

/// The pointer over the hours of a week whose day has 1344 pixels, an hour 56 of them.
fn over_the_hours(cx: &mut TestAppContext, on: &str, clock: f32) {
    goes_over(cx, on, (500., clock * 56.));
}

fn button_goes(cx: &mut TestAppContext, on: &str, clock: f32, is_down: bool) {
    let position = view::Point {
        x: view::px(500.),
        y: view::px(clock * 56.),
    };
    let (button, modifiers) = (view::MouseButton::Left, view::Modifiers::default());
    match is_down {
        true => cx.simulate_mouse_down(
            on,
            view::MouseDownEvent {
                button,
                position,
                modifiers,
                click_count: 1,
                first_mouse: false,
            },
        ),
        false => cx.simulate_mouse_up(
            on,
            view::MouseUpEvent {
                button,
                position,
                modifiers,
                click_count: 1,
            },
        ),
    }
    cx.run_until_parked();
}

#[test]
fn a_time_swept_over_the_empty_hours_is_the_time_of_the_event_it_makes() {
    for (from, to) in [(10., 11.5), (11.5, 10.)] {
        let mut cx = opened(Net::default(), "");
        cx.simulate_bounds("calendar-ground", (0., 0.), (980., 1344.));
        let hour = format!("calendar-at-20854-{}", from as u16 * 60);
        button_goes(&mut cx, &hour, from, true);
        assert!(cx.find("calendar-sweep").is_none(), "it may be a press");
        over_the_hours(&mut cx, &hour, (from + to) / 2.);
        over_the_hours(&mut cx, "calendar-sweep", to);
        says(&cx, "10:00 – 11:30 AM");
        button_goes(&mut cx, "calendar-sweep", to, false);
        assert!(cx.find("calendar-swept").is_none());
        types(&mut cx, "calendar-form-title", "Packaging");
        press(&mut cx, "calendar-form-save");
        let [Op::Create { when, .. }] = &sent(&cx)[..] else {
            panic!("one op makes an event: {:?}", sent(&cx));
        };
        assert_eq!(
            (when.starts.as_str(), when.ends.as_deref()),
            ("2027-02-05 10:00", Some("2027-02-05 11:30"))
        );
    }
}

#[test]
fn what_is_made_at_an_hour_that_was_pressed_leaves_the_hours_where_they_were() {
    let review = joined(
        shown("Review call", "2027-02-05 13:00", "2027-02-05 14:00"),
        9,
        &[],
    );
    let net = Net {
        whole: Some(whole(&review, Vec::new())),
        ..Net::of(vec![review])
    };
    let mut cx = opened(net, "");
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(applied(view::methods::encode(&9u64))));
    press(&mut cx, "calendar-at-20854-780");
    types(&mut cx, "calendar-form-title", "Review call");
    let hours = scrolls(&cx, "calendar-hours").count();
    press(&mut cx, "calendar-form-save");
    assert!(cx.find("calendar-event").is_some());
    assert_eq!(scrolls(&cx, "calendar-hours").count(), hours);
}

#[test]
fn a_name_that_comes_late_never_starts_as_an_account_number() {
    let mut cx = handled(Net::default());
    cx.host().never::<Asked<identity_role::Contract>>();
    cx.simulate_resize(1440., 900.);
    cx.open::<Calendar>();
    seat(&mut cx, "");
    press(&mut cx, "calendar-new");
    says_no(&cx, "account 15");
    cx.host()
        .handle::<Asked<identity_role::Contract>>(|asked| Ok(who(&asked)));
    cx.host().answer_held::<Asked<identity_role::Contract>>();
    cx.run_until_parked();
    says(&cx, "Mina");
}

#[test]
fn a_whole_day_has_a_line_for_each_date() {
    let mut cx = opened(Net::default(), "");
    press(&mut cx, "calendar-new");
    press(&mut cx, "calendar-form-whole");
    for id in ["calendar-form-day", "calendar-form-last"] {
        assert_eq!(cx.style(id).size.width, Some(view::relative(1.).into()));
    }
}

#[test]
fn a_rule_with_no_end_marks_no_last_day() {
    let mut cx = opened(Net::default(), "day/2027-02-03");
    press(&mut cx, "calendar-new");
    press(&mut cx, "calendar-form-repeats");
    press(&mut cx, "calendar-form-Weekly");
    let opens = "calendar-form-until-day";
    let day = "calendar-form-until-days-20852";
    press(&mut cx, opens);
    checked(&cx, day, false);
    press(&mut cx, day);
    press(&mut cx, opens);
    checked(&cx, day, true);
    press(&mut cx, "calendar-form-no-end");
    press(&mut cx, opens);
    checked(&cx, day, false);
}

#[test]
fn a_press_on_save_says_what_is_missing_and_puts_the_keys_there() {
    let mut cx = opened(Net::default(), "");
    press(&mut cx, "calendar-new");
    press(&mut cx, "calendar-form-save");
    says(&cx, say!(give_it_a_name));
    assert!(has_the_keys(&cx, "calendar-form-title"));
    assert_eq!(sent(&cx), []);
    types(&mut cx, "calendar-form-title", "Packaging");
    says_no(&cx, say!(give_it_a_name));
    press(&mut cx, "calendar-form-save");
    assert_eq!(sent(&cx).len(), 1);
}

#[test]
fn whoever_brings_somebody_is_told_that_they_are_free_then() {
    let mut cx = opened(Net::default(), "");
    press(&mut cx, "calendar-new");
    assert!(cx.find("calendar-form-all-free").is_none());
    types(&mut cx, "calendar-form-who", "Jun");
    press(&mut cx, "calendar-form-brings-18");
    says(&cx, "Jun is free then");
}

fn tasting() -> Net {
    let tasting = shown("Wine tasting", "2026-11-12 15:00", "2026-11-12 16:00");
    let tasting = joined(tasting, 9, &[]);
    Net {
        whole: Some(whole(&tasting, Vec::new())),
        ..Net::of(vec![tasting])
    }
}

#[test]
fn a_meeting_long_over_is_found_by_its_name_and_opens_in_its_own_week() {
    for by_key in [false, true] {
        let mut cx = opened(tasting(), "");
        match by_key {
            true => {
                cx.simulate_focus("calendar-today");
                cx.simulate_key_down("calendar-today", "ctrl-f");
                cx.run_until_parked();
            }
            false => press(&mut cx, "calendar-find"),
        }
        let field = "calendar-look-for-event";
        assert!(has_the_keys(&cx, field));
        says(&cx, say!(what_a_find_reaches));
        types(&mut cx, field, "beer");
        says(&cx, say!(no_event_by_that_name));
        types(&mut cx, field, "wine");
        says(&cx, "Thursday 12 November 2026, 3:00 – 4:00 PM");
        match by_key {
            true => {
                cx.simulate_submit(field);
                cx.run_until_parked();
            }
            false => press(&mut cx, "calendar-found-9"),
        }
        is_at(&cx, "9/1/1");
        assert!(cx.find(field).is_none());
        says(&cx, "9 – 15 November 2026");
    }
}

#[test]
fn looking_for_an_event_leaves_what_is_being_written_alone() {
    let mut cx = opened(tasting(), "");
    press(&mut cx, "calendar-new");
    types(&mut cx, "calendar-form-title", "Packaging");
    cx.simulate_key_down("calendar-form-title", "ctrl-f");
    cx.run_until_parked();
    assert!(cx.find("calendar-look-for-event").is_none());
    assert!(cx.find("calendar-form-title").is_some());
}

/// The hour whose name is the first thing in sight, from its upper edge.
fn is_topped_by(cx: &TestAppContext, hour: f64) {
    let line = f64::from(design::text::SECONDARY.line_h().0) * design::ROOT;
    let top = design::rem(hour * 56. - line / 2.).to_pixels(cx.rem_size());
    let (top, to) = (f32::from(top), scrolled_to(cx));
    assert!((to - top).abs() < 0.1, "scrolled to {to}, not {top}");
}

#[test]
fn the_hours_are_scrolled_to_the_whole_name_of_an_hour() {
    let mut cx = opened(Net::of(plan()), "");
    is_topped_by(&cx, 8.);
    let hours = "calendar-empty-hours";
    cx.simulate_focus(hours);
    cx.simulate_key_down(hours, "down");
    cx.run_until_parked();
    is_topped_by(&cx, 10.);
}

#[test]
fn hours_that_begin_at_midnight_are_scrolled_to_their_beginning() {
    let night = shown("Night bake", "2027-02-03 00:30", "2027-02-03 05:00");
    let cx = opened(Net::of(vec![night]), "");
    assert_eq!(scrolled_to(&cx).abs(), 0.);
}

#[test]
fn the_longest_title_scrolls_with_the_event_and_the_days_it_can_move_to() {
    let title = "회의".repeat(150);
    let event = due(&title, "2027-02-05");
    let net = Net {
        whole: Some(whole(&event, Vec::new())),
        ..Net::of(vec![event])
    };
    let mut cx = opened(net, "");
    cx.simulate_resize(1200., 480.);
    cx.run_until_parked();
    lets_go(&mut cx, "calendar-1-1-1-over");
    says(&cx, &title);
    assert!(holds(
        cx.node("calendar-event"),
        cx.node("calendar-side-title")
    ));
    opens_its_menu(&mut cx);
    picks(&mut cx, say!(move_it));
    assert!(holds(
        cx.node("calendar-move-body"),
        cx.node("calendar-move-head")
    ));
}

#[test]
fn short_meetings_show_the_name_and_the_clock_only_where_both_fit() {
    let mut items = plan();
    let short = shown("Check the proofs", "2027-02-05 08:00", "2027-02-05 08:45");
    items.push(with(short, &[MINA]));
    let under = shown("Open the shop", "2027-02-05 07:00", "2027-02-05 07:48");
    items.push(joined(under, 5, &[]));
    let over = shown("Taste the batch", "2027-02-05 09:00", "2027-02-05 09:49");
    items.push(joined(over, 6, &[]));
    let cx = opened(Net::of(items), "");
    says(&cx, "Check the proofs");
    says_no(&cx, "8:00 – 8:45 AM");
    // two lines and the room around them take a little more than 48 minutes
    says(&cx, "Open the shop");
    says_no(&cx, "7:00 – 7:48 AM");
    says(&cx, "9:00 – 9:49 AM");
    says(&cx, "10:00 – 11:00 AM");
}

#[test]
fn days_and_their_names_leave_the_same_room_for_the_scroll_bar() {
    let mut cx = opened(Net::of(plan()), "");
    let room = Some(view::design::bar_room(false).into());
    assert_eq!(cx.style("calendar-choices").padding.bottom, room);
    // a list leaves the room for its bar by itself
    for (span, rows) in [
        ("week", Some("calendar-hours")),
        ("month", None),
        ("plan", Some("calendar-plans")),
        ("day", Some("calendar-hours")),
    ] {
        if span == "week" {
            assert_eq!(cx.style("calendar-whole-days").padding.right, room);
        } else {
            press(&mut cx, &format!("calendar-by-{span}"));
        }
        assert_eq!(cx.style("calendar-columns").padding.right, room, "{span}");
        let rows = rows.map(|rows| cx.style(rows).padding.right);
        assert!(rows.is_none_or(|bar| bar == room), "{span}");
    }
}

#[test]
fn turning_the_days_is_no_step_to_go_back_over() {
    let mut cx = opened(Net::of(plan()), "");
    let arrived = cx.host().requests::<HostNavigate>();
    assert_eq!(arrived, [Navigation::Visit(Vec::new())]);
    press(&mut cx, "calendar-ahead");
    says(&cx, "8 – 14 February 2027");
    says(&cx, "Launch");
    press(&mut cx, "calendar-by-plan");
    says(&cx, "February – March 2027");
    says(&cx, "Launch");
    assert_eq!(cx.host().requests::<HostNavigate>(), arrived);
}

#[test]
fn a_link_that_names_nothing_says_so_over_the_days() {
    let mut cx = opened(Net::of(plan()), "");
    cx.simulate_link_to_nothing("nowhere");
    says(&cx, "Review call");
}

#[test]
fn a_moved_day_takes_along_what_would_come_too_early() {
    let items = plan();
    let net = Net {
        whole: Some(whole(&items[1], vec![step(&items[0])])),
        shifts: vec![shift(&items[2], "2027-02-10 10:00", "2027-02-10 11:00")],
        ..Net::of(items)
    };
    let mut cx = opened(net, "2/1/1");
    opens_its_menu(&mut cx);
    picks(&mut cx, say!(move_it));
    let day = days::At::read("2027-02-09").unwrap().day;
    press(&mut cx, &format!("calendar-move-days-{day}"));
    says(&cx, "Tuesday 9 February");
    says(&cx, "1 thing would come too early");
    says(&cx, "Wed 10 Feb, 10 AM");
    says(&cx, "Review call, Fri 5");
    press(&mut cx, "calendar-move-all");
    let moves = vec![
        moved(2, "2027-02-09", None),
        moved(4, "2027-02-10 10:00", Some("2027-02-10 11:00")),
    ];
    assert_eq!(sent(&cx), [Op::Move { moves }]);
}

#[test]
fn a_press_on_a_name_shows_only_what_is_theirs() {
    let mut cx = opened(Net::of(plan()), "");
    press(&mut cx, &format!("calendar-whose-{JUN}"));
    let asked = cx.host().requests::<Asked<Contract>>();
    let of = asked.iter().rev().find_map(|one| match one {
        Query::Days { of, .. } => Some(of.clone()),
        _ => None,
    });
    assert_eq!(of, Some(vec![JUN]));
}

#[test]
fn an_agents_line_is_what_it_is_asked_to_do() {
    let does = Does {
        agent: 101,
        work: "Say what is low".into(),
    };
    let mut cx = handled(Net::of(Vec::new()));
    cx.simulate_resize(1440., 900.);
    let calendar = cx.open::<Calendar>();
    seat(&mut cx, "");
    press(&mut cx, "calendar-new");
    cx.update(&calendar, |view, _, cx| {
        cx.notify();
        let form = view.form.as_mut().expect("the form is open");
        form.brings(101, true);
        form.lets_go(MINA);
    });
    cx.run_until_parked();
    types(&mut cx, "calendar-form-title", "Low stock");
    press(&mut cx, "calendar-form-save");
    assert_eq!(sent(&cx), []);
    assert!(has_the_keys(&cx, "calendar-form-work-101"));
    types(&mut cx, "calendar-form-work-101", &does.work);
    press(&mut cx, "calendar-form-save");
    let [Op::Create { when, work, .. }] = &sent(&cx)[..] else {
        panic!("one op makes an event: {:?}", sent(&cx));
    };
    assert_eq!((when.ends.as_deref(), &work[..]), (None, &[does][..]));
}

/// The review, as one time of what repeats by this rule.
fn every_week(rule: &str) -> Net {
    let review = shown("Review call", "2027-02-05 10:00", "2027-02-05 11:00");
    let (item, whole) = repeating(joined(review, 3, &[]), rule);
    Net {
        whole: Some(whole),
        ..Net::of(vec![item])
    }
}

fn changes_it(cx: &mut TestAppContext) {
    opens_its_menu(cx);
    picks(cx, say!(change));
}

#[test]
fn a_change_of_what_repeats_goes_on_from_its_rule_and_not_from_where_this_time_was_moved() {
    let mut net = every_week("FREQ=WEEKLY;BYDAY=TH;COUNT=4");
    // by its rule it is a day earlier
    let when = net.whole.as_mut().and_then(|whole| whole.goes_on.as_mut());
    let when = when.expect("the event goes on");
    when.starts = "2027-02-04 10:00".into();
    when.ends = Some("2027-02-04 11:00".into());
    let mut cx = opened(net, "3/1/1");
    says(&cx, "Every Thursday, 4 times from this one on");
    changes_it(&mut cx);
    says(&cx, say!(edit_from_here));
    says(&cx, "4 times from this one on");
    press(&mut cx, "calendar-form-whole");
    press(&mut cx, "calendar-form-save");
    let when = When {
        starts: "2027-02-04".into(),
        ends: None,
        zone: Some("Europe/London".into()),
        repeats: Some("FREQ=WEEKLY;BYDAY=TH;COUNT=4".into()),
    };
    let from = Op::SetWhen {
        event: 3,
        from: FIRST,
        when,
    };
    assert_eq!(sent(&cx), [from]);
}

#[test]
fn a_time_moved_for_good_takes_its_rule_along_with_as_many_times_as_are_left() {
    let mut cx = opened(every_week("FREQ=WEEKLY;BYDAY=FR;COUNT=4"), "");
    cx.simulate_bounds("calendar-ground", (0., 0.), (1280., 1344.));
    cx.simulate_drag(REVIEW, -200., 56.);
    cx.run_until_parked();
    lets_go(&mut cx, REVIEW);
    press(&mut cx, "calendar-move-every");
    let when = When {
        starts: "2027-02-04 11:00".into(),
        ends: Some("2027-02-04 12:00".into()),
        zone: Some("Europe/London".into()),
        repeats: Some("FREQ=WEEKLY;BYDAY=TH;COUNT=4".into()),
    };
    let from = Op::SetWhen {
        event: 3,
        from: FIRST,
        when,
    };
    assert_eq!(sent(&cx), [from]);
}

#[test]
fn every_time_that_was_moved_goes_back_by_the_rule_it_went_by() {
    let mut cx = opened(every_week("FREQ=WEEKLY;BYDAY=FR"), "");
    let there = calendar_contract::Time { rule: 2, n: 1 };
    cx.host()
        .handle::<Submit<Contract>>(move |_| Ok(applied(view::methods::encode(&there))));
    cx.simulate_bounds("calendar-ground", (0., 0.), (1280., 1344.));
    cx.simulate_drag(REVIEW, -200., 56.);
    cx.run_until_parked();
    lets_go(&mut cx, REVIEW);
    press(&mut cx, "calendar-move-every");
    press(&mut cx, "calendar-said-back");
    let when = When {
        starts: "2027-02-05 10:00".into(),
        ends: Some("2027-02-05 11:00".into()),
        zone: Some("Europe/London".into()),
        repeats: Some("FREQ=WEEKLY;BYDAY=FR".into()),
    };
    let back = Op::SetWhen {
        event: 3,
        from: there,
        when,
    };
    assert_eq!(sent(&cx).last(), Some(&back));
}

#[test]
fn a_time_beside_the_rule_is_changed_alone() {
    let mut net = every_week("FREQ=WEEKLY;BYDAY=FR");
    let beside = calendar_contract::Time {
        rule: calendar_contract::OUTSIDE,
        n: 1,
    };
    for thing in &mut net.items {
        if let Thing::Event(shown) = thing {
            shown.time = beside;
        }
    }
    let whole = net.whole.as_mut().expect("the event is told of");
    whole.shown.time = beside;
    whole.goes_on = None;
    let mut cx = opened(net, "3/0/1");
    changes_it(&mut cx);
    assert!(cx.find("calendar-form-repeats").is_none());
    press(&mut cx, "calendar-form-whole");
    press(&mut cx, "calendar-form-save");
    let moves = vec![Moved {
        time: beside,
        ..moved(3, "2027-02-05", None)
    }];
    assert_eq!(sent(&cx), [Op::Move { moves }]);
}

#[test]
fn an_event_called_off_as_a_whole_offers_only_to_bring_all_of_it_back() {
    let mut net = every_week("FREQ=WEEKLY;BYDAY=FR");
    let whole = net.whole.as_mut().expect("the event is told of");
    whole.shown.stands = calendar_contract::Stands::CalledOff;
    whole.event.off = Some(calendar_contract::Stamp { by: JUN, at: NOW });
    let mut cx = opened(net, "3/1/1");
    opens_its_menu(&mut cx);
    says_no(&cx, say!(change));
    says_no(&cx, say!(call_off_all));
    picks(&mut cx, say!(bring_all_back));
    assert_eq!(
        sent(&cx),
        [Op::BringBack {
            event: 3,
            time: None
        }]
    );
}

#[test]
fn what_was_called_off_by_mistake_is_brought_back_beside_its_day() {
    let mut net = every_week("FREQ=WEEKLY;BYDAY=FR");
    let whole = net.whole.as_mut().expect("the event is told of");
    whole.shown.stands = calendar_contract::Stands::CalledOff;
    let mut cx = opened(net, "3/1/1");
    press(&mut cx, "calendar-bring-back");
    let back = Op::BringBack {
        event: 3,
        time: Some(FIRST),
    };
    assert_eq!(sent(&cx), [back]);
}

#[test]
fn what_the_days_know_of_an_event_stands_as_it_opens() {
    let mut cx = opened(Net::of(plan()), "");
    cx.host().never::<Asked<Contract>>();
    lets_go(&mut cx, REVIEW);
    says(&cx, "Friday 5 February, 10:00 – 11:00 AM");
    assert!(cx.find("calendar-event-coming").is_some());
}

#[test]
fn a_link_to_a_whole_series_goes_on_being_the_time_it_opened() {
    let mut cx = opened(every_week("FREQ=WEEKLY;BYDAY=FR"), "3");
    is_at(&cx, "3/1/1");
    opens_its_menu(&mut cx);
    picks(&mut cx, say!(call_off_this_time));
    let once = Op::CallOff {
        event: 3,
        time: Some(FIRST),
    };
    assert_eq!(sent(&cx), [once]);
    says(&cx, "Review call is called off: ");
    let asked = cx.host().requests::<Asked<Contract>>().into_iter();
    let mut times = asked.filter_map(|asked| match asked {
        Query::Whole { time, .. } => Some(time),
        _ => None,
    });
    assert_eq!(times.next_back(), Some(Some(FIRST)));
}

#[test]
fn whoever_was_invited_is_asked_whether_they_come_and_told_by_whom() {
    let items = plan();
    let mut asked = whole(&items[0], Vec::new());
    let seats = asked.event.people.iter().filter_map(|seat| seat.read());
    let by_jun = seats.map(|seat| Seat { by: JUN, ..seat });
    asked.event.people = by_jun.map(Open::from).collect();
    let net = Net {
        whole: Some(asked),
        ..Net::of(items)
    };
    let cx = opened(net, "3/1/1");
    says(&cx, "Jun invited you. Are you coming?");
}

#[test]
fn a_form_waits_for_its_own_answer_and_not_for_one_sent_before_it() {
    let items = plan();
    let net = Net {
        whole: Some(whole(&items[0], Vec::new())),
        ..Net::of(items)
    };
    let mut cx = opened(net, "3/1/1");
    cx.host().never::<Submit<Contract>>();
    press(&mut cx, "calendar-answer-Yes");
    changes_it(&mut cx);
    types(&mut cx, "calendar-form-title", "Review of the plan");
    press(&mut cx, "calendar-form-save");
    assert_eq!(sent(&cx).len(), 1, "one at a time: {:?}", sent(&cx));
    goes_through(&mut cx);
    assert_eq!(sent(&cx).len(), 2, "{:?}", sent(&cx));
    assert!(cx.find("calendar-form-title").is_some());
    goes_through(&mut cx);
    assert!(cx.find("calendar-form-title").is_none());
}

#[test]
fn what_is_due_is_marked_done_on_it_and_nobody_is_asked_to_come() {
    let item = with(
        joined(due("Order flour", "2027-02-05"), 2, &[]),
        &[MINA, JUN],
    );
    let net = Net {
        whole: Some(whole(&item, Vec::new())),
        ..Net::of(vec![item])
    };
    let mut cx = opened(net, "2/1/1");
    assert!(cx.find("calendar-who").is_some());
    assert!(cx.find("calendar-answers").is_none());
    assert!(cx.find("calendar-join").is_none());
    says_no(&cx, "coming");
    says_no(&cx, "haven’t answered");
    press(&mut cx, "calendar-finish");
    assert_eq!(
        sent(&cx),
        [Op::Finish {
            event: 2,
            time: Some(FIRST),
            done: true
        }]
    );
}

/// Two plans that follow each other share some weeks, so that what is read ahead holds days in sight.
#[test]
fn plans_that_are_read_stand_whatever_becomes_of_the_weeks_read_beside_them() {
    for refused in [None, Some("this computer doesn't answer")] {
        let net = Net::of(plan());
        let mut cx = opened(net.clone(), "");
        cx.host().handle_or_hold::<Asked<Contract>>(move |asked| {
            let is_before =
                matches!(&asked, Query::Days { from, .. } if from.as_str() < "2027-02-01");
            match is_before {
                true => refused.map(|why| Err(Error::new("unavailable", why))),
                false => Some(net.answer(asked)),
            }
        });
        press(&mut cx, "calendar-by-plan");
        says(&cx, "Landing page done");
        assert!(cx.find("calendar-coming").is_none());
    }
}

#[test]
fn one_due_date_has_one_name_on_the_chart_and_opens_from_that_name() {
    let item = due("Samples back", "2027-02-02");
    let mut cx = opened(
        Net {
            whole: Some(whole(&item, Vec::new())),
            ..Net::of(vec![item])
        },
        "",
    );
    press(&mut cx, "calendar-by-plan");
    assert_eq!(
        cx.texts()
            .iter()
            .filter(|text| text.contains("Samples back"))
            .count(),
        1
    );
    press(&mut cx, "calendar-1-1-1-name");
    says(&cx, say!(late));
}

#[test]
fn a_busy_month_cell_opens_the_whole_day() {
    let items = (1..=6)
        .map(|n| {
            joined(
                shown(
                    &format!("Order {n}"),
                    "2027-02-05 09:00",
                    "2027-02-05 10:00",
                ),
                n,
                &[],
            )
        })
        .collect();
    let mut cx = month_of(Net::of(items));
    says(&cx, "Order 1");
    says_no(&cx, "Order 6");
    press(&mut cx, "calendar-more-20854");
    says(&cx, "Friday 5 February");
    says(&cx, "Order 6");
}

const ABOUT_A_TASK: &str = "new/@ducktape-industries/task/3186";
const HOLDS_THE_TASK: &str =
    "calendar-form-holds-duck://example-0a1b2c3d/@ducktape-industries/task/3186";

#[test]
fn a_link_heard_before_the_clock_is_read_opens_its_form_once_it_is() {
    let mut cx = handled(Net::of(Vec::new()));
    cx.simulate_resize(1440., 900.);
    cx.open::<Calendar>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(MINA),
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send(ABOUT_A_TASK.into());
    cx.run_until_parked();
    assert!(cx.find("calendar-form-title").is_none());
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(cx.find(HOLDS_THE_TASK).is_some(), "{:?}", cx.texts());

    let cx = opened(Net::of(Vec::new()), "new");
    assert!(cx.find("calendar-form-title").is_some(), "{:?}", cx.texts());
    assert!(cx.find(HOLDS_THE_TASK).is_none(), "{:?}", cx.texts());
}
