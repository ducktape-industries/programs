//! A table on a phone, and what outlives a view that is put away.
use tables_contract::{Filter, Pick, Test};

use super::*;

const PHONE: (f32, f32) = (390., 844.);

fn on_a_phone(net: &Net, route: &str) -> TestAppContext {
    let mut cx = handled(net);
    cx.simulate_resize(PHONE.0, PHONE.1);
    cx.open::<Tables>();
    cx.simulate_touch(true);
    seat(&mut cx, Some(ADA), route);
    cx
}

#[test]
fn a_phone_shows_a_row_in_two_lines_and_opens_it_as_its_fields() {
    let net = Net::started();
    let mut cx = on_a_phone(&net, "1");
    says(&cx, "Northside Dental");
    says(&cx, "$18,240.00");
    says(&cx, "Quiet · 152");
    assert!(cx.find("table-across").is_none(), "no grid on a phone");
    press(&mut cx, "table-row-2");
    is_at(&cx, "1/row/2");
    press(&mut cx, "table-field-2-1");
    types(&mut cx, "field-2-1", "Kaitaia Kitchen");
    enters(&mut cx, "field-2-1");
    settled(&mut cx);
    assert_eq!(net.says(&["Name"])[1], "Kaitaia Kitchen");
    cx.simulate_back();
    cx.run_until_parked();
    says(&cx, "Northside Dental");
}

#[test]
fn a_phone_asks_for_rows_in_a_sheet_and_adds_one_from_its_foot() {
    let net = Net::started();
    let mut cx = on_a_phone(&net, "1");
    press(&mut cx, "table-asks");
    cx.assert_fitted_sheet("tables-asks");
    says(&cx, say!(show_rows_where));
    press(&mut cx, "tables-asks-done");
    assert!(cx.find("tables-asks").is_none());
    press(&mut cx, "table-add-row");
    settled(&mut cx);
    is_at(&cx, "1/row/5");
    assert_eq!(net.table(1).rows, 5);
    says_no(&cx, say!(row_is_gone));
}

#[test]
fn the_filter_holds_still_as_the_choices_disappear() {
    let net = Net::started();
    let mut cx = on_a_phone(&net, "1");
    press(&mut cx, "table-asks");
    press(&mut cx, "table-add-filter");
    cx.assert_fitted_sheet("tables-menu");
    picks(&mut cx, "Stage");
    assert!(cx.find("tables-value-Quiet").is_some());
    cx.assert_steady_sheet("tables-form");
    press(&mut cx, "tables-test-Empty");
    assert!(cx.find("tables-value-Quiet").is_none());
    cx.assert_steady_sheet("tables-form");
}

#[test]
fn a_view_that_comes_back_opens_where_it_was() {
    let net = Net::started();
    let cx = opened(&net, "1/row/2");
    let kept = cx.snapshot().expect("a snapshot");
    let mut cx = handled(&net);
    cx.restore::<Tables>(&kept).expect("it goes on");
    seat(&mut cx, Some(ADA), "1/row/2");
    says(&cx, "Kaitaia Cafe");
}

/// A view of the regular customers, saved by somebody.
fn with_a_view(net: &Net) {
    let regular = Filter {
        column: "Stage".into(),
        test: Test::Is,
        values: Some(vec!["Regular".into()]),
    };
    net.does(
        BO,
        Op::SaveView {
            table: 1,
            view: None,
            name: "Regulars".into(),
            pick: Some(Pick {
                filters: Some(vec![regular]),
                ..Pick::default()
            }),
            group: None,
            columns: None,
            drawn: None,
            from: None,
        },
    );
}

#[test]
fn a_phone_opens_what_is_done_with_a_table_from_its_name_and_draws_no_second_more() {
    let net = Net::started();
    let mut cx = on_a_phone(&net, "1");
    let drawn = format!("{:?}", cx.root());
    assert!(
        !drawn.contains("icons/ellipsis.svg"),
        "the phone draws a `···` itself"
    );
    press(&mut cx, "tables-page-open");
    cx.assert_fitted_sheet("tables-menu");
    assert!(cx.find("tables-menu-lines").is_some(), "{:?}", cx.texts());
    for line in [say!(rename_table), say!(history), say!(take_table_off)] {
        says(&cx, line);
    }
    says_no(&cx, say!(take_view_off));
    picks(&mut cx, say!(save_as_file));
    says(&cx, say!(excel_whole_table));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("tables-menu-lines").is_none());
    says(&cx, "Northside Dental");
}

#[test]
fn the_tab_of_the_view_that_is_open_opens_what_is_done_with_that_view() {
    let net = Net::started();
    with_a_view(&net);
    let on_a_desk = opened(&net, "1/view/1");
    for (mut cx, sheet) in [(on_a_phone(&net, "1/view/1"), true), (on_a_desk, false)] {
        press(&mut cx, "table-view-1");
        assert_eq!(cx.find("tables-menu-lines").is_some(), sheet);
        says(&cx, say!(rename_view));
        says_no(&cx, say!(take_table_off));
        picks(&mut cx, say!(rename_view));
        cx.assert_fitted_sheet("tables-form");
        types(&mut cx, "tables-form-field", "Come often");
        assert_eq!(sent(&cx), []);
        cx.simulate_back();
        cx.run_until_parked();
        press(&mut cx, "table-view-all");
        is_at(&cx, "1");
        press(&mut cx, "table-view-all");
        assert!(cx.find("tables-menu-0").is_none(), "every row is no view");
        cx.simulate_turn("table-view-1");
        is_at(&cx, "1");
        assert!(cx.find("tables-menu-0").is_none(), "a tab first opens");
    }
}
