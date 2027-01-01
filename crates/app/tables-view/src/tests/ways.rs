//! The same rows as a board and on a calendar: where each stands, what a card says once it is carried
//! somewhere else, and how such a view is made.
use tables_contract::{Drawn, Group};
use view::Point;
use view::prelude::*;
use view::testing::drawn_px;

use super::*;
use crate::month::Month;

/// 21 December 2026.
const A_VISIT: i32 = 20_808;

pub(super) fn save(name: &str, group: Option<&str>, drawn: Drawn) -> Op {
    Op::SaveView {
        table: 1,
        view: None,
        name: name.into(),
        pick: None,
        group: group.map(|column| Group {
            column: column.into(),
            every: None,
        }),
        columns: None,
        drawn: Some(drawn),
        from: None,
    }
}

/// View 1 is a board by `column`.
fn board_by(column: &str) -> Net {
    let net = Net::started();
    net.does(ADA, save("Where they are", Some(column), Drawn::Board));
    net
}

/// View 1 is a calendar of last orders.
fn calendar() -> Net {
    let net = Net::started();
    let by = "Last order".into();
    net.does(ADA, save("Orders in", None, Drawn::Calendar { by }));
    net
}

/// `count` places beside each other in lines of `across`, each 100 wide and high.
fn laid_out(cx: &mut TestAppContext, count: usize, across: usize) {
    let lines = count.div_ceil(across);
    let size = ((across * 100) as f32, (lines * 100) as f32);
    cx.simulate_bounds("tables-seen", (0., 0.), (1000., 1000.));
    cx.simulate_bounds("tables-places", (0., 0.), size);
    cx.run_until_parked();
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    Point { x: px(x), y: px(y) }
}

/// The middle of a place that `laid_out` laid out.
fn middle(place: usize, across: usize) -> Point<Pixels> {
    at(
        (place % across * 100 + 50) as f32,
        (place / across * 100 + 50) as f32,
    )
}

fn takes_up(cx: &mut TestAppContext, card: &str, from: Point<Pixels>) {
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: from,
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(card, down);
    cx.run_until_parked();
    let (x, y) = (f32::from(from.x) - 10., f32::from(from.y) - 10.);
    cx.simulate_bounds("tables-taken-from", (x, y), (80., 20.));
    cx.run_until_parked();
}

fn moves(cx: &mut TestAppContext, over: &str, to: Point<Pixels>, is_held: bool) {
    let moved = MouseMoveEvent {
        position: to,
        pressed_button: is_held.then_some(MouseButton::Left),
        modifiers: Default::default(),
    };
    cx.simulate_mouse_move(over, moved);
    cx.run_until_parked();
}

fn lets_go(cx: &mut TestAppContext, over: &str, at: Point<Pixels>) {
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Default::default(),
        click_count: 1,
    };
    cx.simulate_mouse_up(over, up);
    cx.run_until_parked();
}

fn has(cx: &TestAppContext, node: &str) -> bool {
    cx.find(node).is_some()
}

#[test]
fn a_card_shows_the_other_choice_and_leaves_out_the_name_of_an_empty_amount() {
    let net = Net::started();
    let mut board = save("By payment", Some("Paid"), Drawn::Board);
    if let Op::SaveView { columns, .. } = &mut board {
        *columns = Some(vec![
            "Name".into(),
            "Stage".into(),
            "Spent".into(),
            "Paid".into(),
        ]);
    }
    net.does(ADA, board);
    let cx = opened(&net, "1/view/1");
    let card = view::testing::laid::laid(cx.node("table-card-3"), cx.styles(), 256.);
    let words: Vec<String> = card.said().into_iter().map(|part| part.says).collect();
    assert!(words.iter().any(|word| word == "Lead"), "{words:?}");
    assert!(!words.iter().any(|word| word == "Spent"), "{words:?}");
}

#[test]
fn a_board_has_a_column_for_each_choice_also_where_no_row_is() {
    let net = board_by("Stage");
    net.does(BO, write(2, 2, "Quiet"));
    let mut cx = opened(&net, "1/view/1");
    let order = [
        "Bay Bikes",
        "Northside Dental",
        "Kaitaia Cafe",
        "Harbour Gym",
    ];
    assert_eq!(names(&cx), order);
    for name in ["Lead", "Regular", "Quiet", "$18,240.00"] {
        says(&cx, name);
    }
    assert!(!has(&cx, "table-stack-3"), "no row is without a stage");
    press(&mut cx, "table-card-1");
    is_at(&cx, "1/row/1");
    says(&cx, "Last order");
}

#[test]
fn a_board_draws_the_columns_that_are_in_sight() {
    let net = board_by("Name");
    let mut cx = opened(&net, "1/view/1");
    let drawn = |cx: &TestAppContext| -> Vec<usize> {
        let stacks = (0..4).filter(|at| has(cx, &format!("table-stack-{at}")));
        stacks.collect()
    };
    assert_eq!(drawn(&cx), [0, 1, 2, 3]);
    cx.simulate_bounds("tables-seen", (0., 0.), (100., 1000.));
    cx.simulate_bounds("tables-places", (0., 0.), (400., 100.));
    cx.run_until_parked();
    assert_eq!(drawn(&cx), [0, 1, 2]);
    cx.simulate_bounds("tables-places", (-300., 0.), (400., 100.));
    cx.run_until_parked();
    assert_eq!(drawn(&cx), [2, 3]);
}

#[test]
fn a_card_put_down_in_another_column_says_what_that_one_does() {
    let net = board_by("Stage");
    let mut cx = opened(&net, "1/view/1");
    laid_out(&mut cx, 3, 3);
    takes_up(&mut cx, "table-card-1", middle(2, 3));
    moves(&mut cx, "table-board", middle(1, 3), true);
    assert!(has(&cx, "table-card-carried"), "it follows the pointer");
    lets_go(&mut cx, "tables-carried", middle(1, 3));
    assert_eq!(sent(&cx), [write(1, 2, "Regular")]);
    let order = [
        "Bay Bikes",
        "Northside Dental",
        "Kaitaia Cafe",
        "Harbour Gym",
    ];
    assert_eq!(names(&cx), order);
    settled(&mut cx);
    assert_eq!(net.says(&["Stage"])[0], "Regular");
    assert!(!has(&cx, "table-card-carried"), "it is let go");
}

#[test]
fn a_carried_card_is_drawn_under_the_pointer_wherever_the_page_is() {
    let net = board_by("Stage");
    let mut cx = opened(&net, "1/view/1");
    cx.simulate_bounds("tables-seen", (272., 90.), (1000., 1000.));
    cx.simulate_bounds("tables-places", (272., 90.), (300., 100.));
    takes_up(&mut cx, "table-card-1", at(502., 110.));
    moves(&mut cx, "table-board", at(402., 150.), true);
    let inset = &cx.style("tables-lifted").inset;
    let drawn = (drawn_px(inset.left), drawn_px(inset.top));
    assert_eq!(drawn, (Some(120.), Some(50.)));
}

#[test]
fn a_card_let_go_where_it_was_or_nowhere_stays_as_it_is() {
    let net = board_by("Stage");
    let mut cx = opened(&net, "1/view/1");
    laid_out(&mut cx, 3, 3);
    for to in [middle(2, 3), at(150., 1200.), at(450., 50.)] {
        takes_up(&mut cx, "table-card-1", at(210., 20.));
        moves(&mut cx, "table-board", to, true);
        lets_go(&mut cx, "tables-carried", to);
    }
    takes_up(&mut cx, "table-card-1", at(210., 20.));
    moves(&mut cx, "table-board", middle(1, 3), true);
    moves(&mut cx, "tables-carried", middle(1, 3), false);
    assert!(
        !has(&cx, "table-card-carried"),
        "the button came up elsewhere"
    );
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));
}

#[test]
fn a_board_by_people_hands_a_row_to_whoever_it_is_put_with() {
    let net = board_by("Owner");
    let mut cx = opened(&net, "1/view/1");
    says(&cx, "Bo Rangi");
    laid_out(&mut cx, 3, 3);
    takes_up(&mut cx, "table-card-1", middle(0, 3));
    moves(&mut cx, "table-board", middle(1, 3), true);
    lets_go(&mut cx, "tables-carried", middle(1, 3));
    assert_eq!(sent(&cx), [write(1, 6, "<@30>")]);
}

#[test]
fn a_row_begun_in_a_column_of_a_board_says_what_the_column_does() {
    let net = board_by("Stage");
    let mut cx = opened(&net, "1/view/1");
    press(&mut cx, "table-stack-add-1");
    let ops = sent(&cx);
    let [Op::Add { columns, rows, .. }] = &ops[..] else {
        panic!("{ops:?}")
    };
    assert_eq!(
        (&columns[..], &rows[0][..]),
        (&["#2".to_owned()][..], &["Regular".to_owned()][..])
    );
    is_at(&cx, "1/row/5");
}

#[test]
fn a_calendar_shows_the_month_it_is_and_turns_to_others() {
    let net = calendar();
    let mut cx = opened(&net, "1/view/1");
    says(&cx, "December 2026");
    says(&cx, "4 rows · By Last order");
    says(&cx, "1 row has no day");
    says(&cx, "Stage");
    assert_eq!(names(&cx), ["Kaitaia Cafe"]);
    for _ in 0..3 {
        press(&mut cx, "table-month-before");
    }
    says(&cx, "September 2026");
    assert_eq!(names(&cx), ["Harbour Gym"]);
    press(&mut cx, "table-month-now");
    says(&cx, "December 2026");
    press(&mut cx, "table-chip-2");
    is_at(&cx, "1/row/2");
}

#[test]
fn a_bad_date_keeps_its_words_and_can_be_opened_beside_an_empty_one() {
    let net = calendar();
    net.does(BO, write(1, 5, "ask Ada"));
    let mut cx = opened(&net, "1/view/1");
    says(&cx, "2 rows have no day");
    press(&mut cx, "table-no-day");
    says(&cx, "Bay Bikes");
    picks(&mut cx, "Northside Dental");
    is_at(&cx, "1/row/1");
    let mut phone = handled(&net);
    phone.simulate_touch(true);
    seated(&mut phone, Some(ADA), "1/view/1");
    says(&phone, "No date · ask Ada");
    says(&phone, say!(nothing_in_it));
    says(&phone, "$18,240.00");
}

#[test]
fn a_row_put_down_on_another_day_keeps_its_time() {
    let net = calendar();
    net.does(BO, write(2, 5, "2026-12-21 14:30"));
    let mut cx = opened(&net, "1/view/1");
    says(&cx, "14:30 Kaitaia Cafe");
    laid_out(&mut cx, 35, 7);
    takes_up(&mut cx, "table-chip-2", middle(21, 7));
    moves(&mut cx, "table-month", middle(24, 7), true);
    lets_go(&mut cx, "tables-carried", middle(24, 7));
    assert_eq!(sent(&cx), [write(2, 5, "2026-12-24 14:30")]);
}

#[test]
fn a_day_with_more_rows_than_it_has_room_for_lists_them_all() {
    let net = calendar();
    for row in [1, 3, 4] {
        net.does(BO, write(row, 5, "2026-12-21"));
    }
    let mut cx = opened(&net, "1/view/1");
    assert_eq!(names(&cx).len(), 3);
    says(&cx, "1 more");
    press(&mut cx, &format!("table-day-more-{A_VISIT}"));
    picks(&mut cx, "Harbour Gym");
    is_at(&cx, "1/row/4");
}

#[test]
fn a_day_shows_as_many_rows_as_its_week_is_high() {
    let net = calendar();
    for row in [1, 3, 4] {
        net.does(BO, write(row, 5, "2026-12-21"));
    }
    let mut cx = opened(&net, "1/view/1");
    cx.simulate_bounds("tables-places", (0., 0.), (700., 5. * 200.));
    cx.run_until_parked();
    assert_eq!(names(&cx).len(), 4);
    assert!(!has(&cx, &format!("table-day-more-{A_VISIT}")));
}

#[test]
fn a_row_begun_on_a_calendar_is_on_the_day_it_is_or_the_one_pressed() {
    let net = calendar();
    let mut cx = opened(&net, "1/view/1");
    press(&mut cx, "table-add-row");
    let on = |cx: &TestAppContext| match sent(cx).pop() {
        Some(Op::Add { rows, .. }) => rows[0][0].clone(),
        op => panic!("{op:?}"),
    };
    assert_eq!(on(&cx), "2026-12-30");
    let mut cx = opened(&net, "1/view/1");
    press(&mut cx, &format!("table-day-add-{A_VISIT}"));
    assert_eq!(on(&cx), "2026-12-21");
}

#[test]
fn a_month_is_shown_in_whole_weeks_from_a_monday() {
    let december = Month::of(A_VISIT);
    assert_eq!(
        (december.year, december.month, december.weeks),
        (2026, 12, 5)
    );
    assert_eq!(december.days(), A_VISIT - 21..A_VISIT + 14);
    let february = Month::of(december.turned(2));
    assert_eq!(
        (february.year, february.month, february.weeks),
        (2027, 2, 4)
    );
    assert_eq!(february.days().start, february.first());
}

#[test]
fn one_more_view_is_a_board_or_a_calendar_of_the_rows_that_are_looked_at() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-add-view");
    picks(&mut cx, "Board by Stage");
    settled(&mut cx);
    says(&cx, "By Stage");
    assert!(has(&cx, "table-stack-2"), "it is open as a board");
    press(&mut cx, "table-add-view");
    picks(&mut cx, "Calendar by Last order");
    is_at(&cx, "1");
    settled(&mut cx);
    says(&cx, "December 2026");
    let drawn = net.table(1).views;
    let drawn: Vec<Option<Drawn>> = drawn.iter().map(|view| view.drawn.read()).collect();
    let by = "Last order".into();
    assert_eq!(drawn, [Some(Drawn::Board), Some(Drawn::Calendar { by })]);
}

#[test]
fn what_a_board_goes_by_can_be_another_column_and_never_none() {
    let net = board_by("Stage");
    let mut cx = opened(&net, "1/view/1");
    press(&mut cx, "table-group");
    says_no(&cx, say!(not_grouped));
    picks(&mut cx, "Paid");
    says(&cx, "Grouped by Paid");
    assert!(has(&cx, "table-stack-2"), "yes, no and nothing");
    press(&mut cx, "table-save-view");
    settled(&mut cx);
    let saved = &net.table(1).views[0];
    assert_eq!(saved.group.as_ref().unwrap().column, "Paid");
    assert_eq!(saved.drawn.read(), Some(Drawn::Board));
}

#[test]
fn under_a_finger_a_board_and_a_calendar_are_lists_with_a_head_for_each_place() {
    for (net, heads) in [
        (board_by("Stage"), ["Lead", "Quiet"]),
        (calendar(), ["21 Dec 2026", "30 Sep 2026"]),
    ] {
        let mut cx = handled(&net);
        cx.simulate_touch(true);
        seated(&mut cx, Some(ADA), "1/view/1");
        for head in heads {
            says(&cx, head);
        }
        assert_eq!(names(&cx).len(), 4);
    }
}

#[test]
fn a_calendar_under_a_finger_opens_on_the_last_day_there_was_where_none_is_to_come() {
    let net = calendar();
    let days = (1..=2).flat_map(|month| (1..=28).map(move |day| (month, day)));
    let rows =
        days.map(|(month, day)| vec!["Tui Books".into(), format!("2026-{month:02}-{day:02}")]);
    net.does(
        ADA,
        Op::Add {
            table: 1,
            columns: vec!["Name".into(), "Last order".into()],
            rows: rows.collect(),
            today: None,
            from: None,
        },
    );
    let mut cx = handled(&net);
    cx.simulate_touch(true);
    seated(&mut cx, Some(ADA), "1/view/1");
    says(&cx, "21 Dec 2026");
    says_no(&cx, "2 Jan 2026");
    says(&cx, "60 rows");
    says_no(&cx, "Orders in  60");
}

#[test]
fn whoever_has_no_account_carries_nothing_and_begins_nothing() {
    for (net, card) in [
        (board_by("Stage"), "table-card-2"),
        (calendar(), "table-chip-2"),
    ] {
        let mut cx = handled(&net);
        seated(&mut cx, None, "1/view/1");
        assert!(has(&cx, card));
        let adds = ["table-add-view", "table-stack-add-1", "table-add-row"];
        assert!(
            adds.iter().all(|add| !has(&cx, add)),
            "a reader is offered it"
        );
        cx.simulate_mouse_down(card, MouseDownEvent::default());
        cx.run_until_parked();
        assert!(!has(&cx, "tables-taken-from"));
    }
}

#[test]
fn adding_to_a_stack_leaves_the_other_buttons_still() {
    let net = board_by("Stage");
    let mut cx = opened(&net, "1/view/1");
    cx.host().never::<Submit<Contract>>();
    press(&mut cx, "table-stack-add-1");
    assert!(cx.interactivity("table-stack-add-1").aria.busy);
    assert!(!cx.interactivity("table-stack-add-0").aria.busy);
    assert!(!cx.interactivity("table-add-row").aria.busy);
}
