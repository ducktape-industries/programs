//! Which rows a finger feels as it scrolls: a list's own, on a device a finger scrolls.
use super::*;
use crate::wire;

fn is_a_detent<E: crate::IntoElement>(element: impl FnOnce() -> E) -> bool {
    let (node, ..): (wire::Node, wire::Styles, _) =
        crate::testing::lower(|_: &mut Context<()>| element());
    node.interactivity().is_some_and(|row| row.detent)
}

#[test]
fn a_lists_rows_are_detents_where_a_finger_scrolls_them() {
    let theme = Theme::light();
    for (ladder, feels) in [(&TOUCH, true), (&POINTER, false)] {
        assert_eq!(is_a_detent(|| row("row", ladder, &theme)), feels);
        let side = || sidebar_row("side", false, ladder, &theme);
        assert_eq!(is_a_detent(side), feels);
        let sheet = || sheet_row("sheet", "Copy", ladder, &theme, |_, _, _| {});
        assert_eq!(is_a_detent(sheet), feels);
        let table = || table_row("table", ladder, &theme);
        assert_eq!(is_a_detent(table), feels);
        let own = || pressed_row(div().id("own"), ladder);
        assert_eq!(is_a_detent(own), feels);
    }
    let line = || div().id("line").detent();
    assert!(is_a_detent(line));
}

fn passed(held: impl FnOnce() -> crate::AnyElement) {
    let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
        div().id("list").overflow_y_scroll().child(held())
    });
    crate::testing::assert_rows_tick(&node, &styles);
}

fn bare() -> Stateful<Div> {
    div()
        .id("bare")
        .role(Role::Button)
        .focusable()
        .on_click(|_, _, _| {})
}

#[test]
#[should_panic(expected = "a finger feels every row it could pick from as it passes")]
fn a_row_that_would_pass_in_silence_fails_the_test_that_draws_it() {
    passed(|| bare().into_any_element());
}

#[test]
#[should_panic(expected = "a finger feels every row it could pick from as it passes")]
fn a_silent_row_is_not_taken_for_a_button_by_its_line_standing_mid_height() {
    let line = || div().child("Ada");
    passed(|| {
        bare()
            .flex()
            .flex_col()
            .justify_center()
            .child(line())
            .into_any_element()
    });
}

#[test]
fn a_games_panel_is_no_row_of_what_scrolls_and_a_card_enter_and_space_press_is() {
    passed(|| bare().consumes_keys(["space", "up"]).into_any_element());
    let card = || bare().consumes_keys(["enter", "space"]).into_any_element();
    let silent = std::panic::catch_unwind(|| passed(card));
    assert!(silent.is_err());
}

#[test]
fn a_forms_button_as_wide_as_what_scrolls_is_no_row_of_it() {
    let theme = Theme::light();
    for kind in [Kind::Outline, Kind::Primary, Kind::Quiet, Kind::Danger] {
        let keep = || button("keep", "Keep it", &TOUCH, &theme, |_, _, _| {}).kind(kind);
        passed(|| keep().into_any_element());
        passed(|| keep().small().into_any_element());
        passed(|| keep().flush().into_any_element());
        passed(|| keep().small().flush().into_any_element());
    }
}

#[test]
fn a_forms_picker_as_wide_as_what_scrolls_is_a_field_and_no_row_of_it() {
    let theme = Theme::light();
    let who = || picker("who", "Who", "Ada", &TOUCH, &theme, |_, _| {});
    passed(|| who().into_any_element());
}

#[test]
fn a_chart_that_points_at_what_is_pressed_is_read_and_no_row() {
    passed(|| bare().role(Role::Figure).into_any_element());
}
