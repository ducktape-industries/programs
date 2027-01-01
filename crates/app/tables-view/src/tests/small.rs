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
fn only_the_phone_needs_the_list_to_say_tables() {
    let net = Net::started();
    let mut desk = opened(&net, "");
    for wide in [1440., 528.] {
        desk.simulate_resize(wide, 900.);
        desk.run_until_parked();
        says(&desk, "1 table");
        says_no(&desk, say!(tables));
        says(&desk, say!(from_a_file));
        says(&desk, say!(new_table));
    }
    let phone = on_a_phone(&net, "");
    says(&phone, say!(tables));
}

#[test]
fn the_amount_over_the_rows_lines_up_with_them_not_the_orders() {
    use tables_contract::{Drawn, Total};
    let net = Net::started();
    net.does(
        ADA,
        Op::EditColumn {
            table: 1,
            column: "Orders".into(),
            edit: ColumnEdit::Total(Total::Sum),
            from: None,
        },
    );
    net.does(ADA, ways::save("By stage", Some("Stage"), Drawn::Rows));
    let cx = on_a_phone(&net, "1/view/1");
    let group = cx.node("table-group-Quiet");
    let laid = view::testing::laid::laid(group, cx.styles(), PHONE.0);
    let words = laid.said();
    let right = |text: &str| {
        words
            .iter()
            .find(|part| part.says == text)
            .unwrap()
            .drawn
            .right
    };
    assert!(right("160") < right("$19,200.00"));
    assert!((right("$19,200.00") - (PHONE.0 - 16.)).abs() < 1.);
}

#[test]
fn the_warning_opens_clear_of_the_corner_without_sending_add_off_the_phone() {
    let net = Net::empty();
    let mut cx = on_a_phone(&net, "");
    brought::dropped(&mut cx, "Sales.csv", brought::SALES.into());
    says(&cx, "See 1 cell");
    for height in [PHONE.1, 500.] {
        cx.simulate_resize(PHONE.0, height);
        cx.run_until_parked();
        for _ in 0..2 {
            let page =
                view::testing::laid::laid_within(cx.node("tables"), cx.styles(), (PHONE.0, height));
            let target = page.place("file-odd-4").unwrap();
            assert!(target.height() >= 44., "{target:?}");
            assert!(target.right <= PHONE.0 - 80., "{target:?}");
            let add = page.place("file-add").unwrap();
            assert!(
                (add.bottom <= height) & (add.top >= target.bottom),
                "{add:?} {target:?}"
            );
            assert!(page.place("file-body").unwrap().height() > 0.);
            says(&cx, say!(who_reads_it));
            press(&mut cx, "file-odd-4");
        }
    }
}

#[test]
fn a_closed_filter_still_says_it_is_applied() {
    let net = Net::started();
    with_a_view(&net);
    let all = on_a_phone(&net, "1");
    assert!(all.style("table-asks").background.is_none());
    let filtered = on_a_phone(&net, "1/view/1");
    assert!(filtered.style("table-asks").background.is_some());
}

#[test]
fn a_phone_shows_a_row_in_two_lines_and_opens_it_as_its_fields() {
    let net = Net::started();
    let mut cx = on_a_phone(&net, "1");
    says(&cx, "Northside Dental");
    says(&cx, "$18,240.00");
    says(&cx, "Orders: 152");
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
fn a_phone_deletes_a_row_from_its_name() {
    let net = Net::started();
    let mut cx = on_a_phone(&net, "1/row/3");
    press(&mut cx, "tables-page-open");
    picks(&mut cx, say!(delete_row));
    settled(&mut cx);
    assert_eq!(net.table(1).rows, 3);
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

#[test]
fn a_table_with_no_rows_offers_a_phone_the_first_one() {
    let net = Net::started();
    let rows = vec![1, 2, 3, 4];
    net.does(
        BO,
        Op::Delete {
            table: 1,
            rows,
            from: None,
        },
    );
    let mut cx = on_a_phone(&net, "1");
    says(&cx, say!(no_rows));
    press(&mut cx, "table-first-row");
    settled(&mut cx);
    is_at(&cx, "1/row/5");
}

fn foot_at_the_bottom(cx: &TestAppContext) {
    let page = view::testing::laid::laid_within(cx.node("tables"), cx.styles(), PHONE);
    let foot = page.place("table-foot").unwrap();
    assert!((foot.bottom - PHONE.1).abs() < 1., "{foot:?}");
}

#[test]
fn the_phone_foot_stays_put_from_the_first_read_to_the_first_row_and_an_empty_search() {
    let net = Net::empty();
    let mut cx = on_a_phone(&net, "");
    press(&mut cx, "tables-new");
    settled(&mut cx);
    says(&cx, say!(no_rows));
    says(&cx, "0 rows");
    foot_at_the_bottom(&cx);
    let asked = cx.host().requests::<Asked<Contract>>();
    assert!(
        !asked
            .iter()
            .any(|query| matches!(query, Query::Whole { .. }))
    );
    net.does(
        BO,
        Op::Add {
            table: 1,
            columns: vec!["#1".into()],
            rows: vec![vec!["Tui Books".into()]],
            today: None,
            from: None,
        },
    );
    settled(&mut cx);
    says(&cx, "Tui Books");
    foot_at_the_bottom(&cx);
    looks_for(&mut cx, "no such shop");
    says(&cx, say!(no_match));
    foot_at_the_bottom(&cx);
}

#[test]
fn removing_a_table_does_not_say_that_either_button_is_adding_a_row() {
    let net = Net::empty();
    let mut cx = on_a_phone(&net, "");
    press(&mut cx, "tables-new");
    settled(&mut cx);
    cx.host().never::<Submit<Contract>>();
    press(&mut cx, "tables-page-open");
    picks(&mut cx, say!(take_table_off));
    assert!(matches!(sent(&cx).last(), Some(Op::Remove { .. })));
    for button in ["table-first-row", "table-add-row"] {
        let aria = &cx.interactivity(button).aria;
        assert_eq!(aria.disabled, Some(true));
        assert!(!aria.busy);
    }
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(refused("refused", "Not removed")));
    cx.host().answer_held::<Submit<Contract>>();
    cx.run_until_parked();
    assert_ne!(cx.interactivity("table-add-row").aria.disabled, Some(true));
    assert_ne!(
        cx.interactivity("table-first-row").aria.disabled,
        Some(true)
    );
}

#[test]
fn only_the_pressed_row_button_turns() {
    let buttons = ["table-first-row", "table-add-row"];
    for pressed in buttons {
        let net = Net::empty();
        let mut cx = on_a_phone(&net, "");
        press(&mut cx, "tables-new");
        settled(&mut cx);
        cx.host().never::<Submit<Contract>>();
        press(&mut cx, pressed);
        for button in buttons {
            assert_eq!(cx.interactivity(button).aria.busy, pressed == button);
        }
    }
}
