//! What is asked of the rows: filters, an order, groups, words to look for, and all of it saved as a
//! view. And the columns themselves, made and changed from their heads.
use tables_contract::{Every, Filter, Group, Pick, Sort, Test, Total};

use super::*;

fn is_quiet() -> Filter {
    Filter {
        column: "#2".into(),
        test: Test::Is,
        values: Some(vec!["Quiet".into()]),
    }
}

fn asks_for_the_quiet(cx: &mut TestAppContext) {
    press(cx, "table-add-filter");
    picks(cx, "Stage");
    press(cx, "tables-value-Quiet");
    press(cx, "tables-form-send");
}

#[test]
fn a_filter_shows_the_rows_that_pass_and_a_row_begun_then_passes_too() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    asks_for_the_quiet(&mut cx);
    assert_eq!(names(&cx), ["Northside Dental", "Harbour Gym"]);
    says(&cx, "Stage is Quiet");
    says(&cx, "2 of 4");
    let begun = format!("cell-{}-1", u64::MAX);
    press(&mut cx, &begun);
    types(&mut cx, &begun, "Tui Books");
    enters(&mut cx, &begun);
    settled(&mut cx);
    assert_eq!(net.says(&["Name", "Stage"])[4], "Tui Books | Quiet");
    says(&cx, "3 of 5");
    assert!(cx.find("table-filter-0").is_some());
    net.does(
        BO,
        Op::EditColumn {
            table: 1,
            column: "Stage".into(),
            edit: ColumnEdit::Name("State".into()),
            from: None,
        },
    );
    settled(&mut cx);
    says(&cx, "State is Quiet");
    assert_eq!(names(&cx), ["Northside Dental", "Harbour Gym"]);
}

#[test]
fn a_row_that_passes_no_more_stays_until_the_next_one_is_gone_to() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-column-1");
    picks(&mut cx, say!(a_to_z));
    assert_eq!(
        names(&cx),
        [
            "Bay Bikes",
            "Harbour Gym",
            "Kaitaia Cafe",
            "Northside Dental"
        ]
    );
    press(&mut cx, "cell-3-1");
    types(&mut cx, "cell-3-1", "Zebra Bikes");
    key(&mut cx, "cell-3-1", "tab");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-3-2"));
    let at = |name: &str| cx.texts().iter().position(|text| text == name);
    assert!(at("Zebra Bikes") < at("Harbour Gym"), "{:?}", cx.texts());
    key(&mut cx, "cell-3-2", "down");
    let at = |name: &str| cx.texts().iter().position(|text| text == name);
    assert!(
        at("Zebra Bikes") > at("Northside Dental"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn the_largest_is_first_and_the_empty_last_where_a_column_is_sorted_from_its_head() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-column-3");
    picks(&mut cx, say!(high_to_low));
    let order = [
        "Northside Dental",
        "Kaitaia Cafe",
        "Harbour Gym",
        "Bay Bikes",
    ];
    assert_eq!(names(&cx), order);
    says(&cx, "Spent, high to low");
    press(&mut cx, "table-put-back");
    says_no(&cx, "Spent, high to low");
}

#[test]
fn rows_are_put_together_under_heads_that_count_and_fold() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-group");
    picks(&mut cx, "Stage");
    says(&cx, "Grouped by Stage");
    says(&cx, "2 rows");
    across::whole_grid(&mut cx);
    says(&cx, "$19,200.00");
    let order = [
        "Bay Bikes",
        "Kaitaia Cafe",
        "Northside Dental",
        "Harbour Gym",
    ];
    assert_eq!(names(&cx), order);
    press(&mut cx, "table-group-Quiet");
    assert_eq!(names(&cx), order[..2]);
    press(&mut cx, "table-group-Quiet");
    assert_eq!(names(&cx), order);
}

#[test]
fn words_looked_for_stand_in_any_cell() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    looks_for(&mut cx, "cafe");
    assert_eq!(names(&cx), ["Kaitaia Cafe"]);
    looks_for(&mut cx, "");
    assert_eq!(names(&cx).len(), 4);
}

#[test]
fn what_is_asked_is_saved_as_a_view_and_opens_by_its_own_link() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    asks_for_the_quiet(&mut cx);
    press(&mut cx, "table-column-5");
    picks(&mut cx, say!(newest_first));
    press(&mut cx, "table-save-as");
    types(&mut cx, crate::form::FIELD, "Quiet ones");
    press(&mut cx, "tables-form-send");
    settled(&mut cx);
    let pick = Pick {
        filters: Some(vec![is_quiet()]),
        sorts: Some(vec![Sort {
            column: "#5".into(),
            down: Some(true),
        }]),
        ..Pick::default()
    };
    let Some(Op::SaveView {
        view: None,
        name,
        pick: saved,
        ..
    }) = sent(&cx).pop()
    else {
        panic!("no view was saved: {:?}", sent(&cx))
    };
    assert_eq!((name.as_str(), saved), ("Quiet ones", Some(pick)));
    is_at(&cx, "1");
    says(&cx, "Quiet ones");
    assert!(
        cx.find("table-save-view").is_none(),
        "nothing differs from it"
    );

    let mut cx = opened(&net, "1/view/1");
    assert_eq!(names(&cx), ["Harbour Gym", "Northside Dental"]);
    cx.simulate_turn("table-view-all");
    assert_eq!(names(&cx).len(), 4);
    cx.simulate_turn("table-view-1");
    is_at(&cx, "1");
}

#[test]
fn a_view_grouped_by_the_months_of_a_date_says_so() {
    let net = Net::started();
    net.does(
        BO,
        Op::SaveView {
            table: 1,
            view: None,
            name: "By month".into(),
            pick: None,
            group: Some(Group {
                column: "Last order".into(),
                every: Some(Every::Month),
            }),
            columns: Some(vec!["Name".into(), "Spent".into()]),
            drawn: None,
            from: None,
        },
    );
    let cx = opened(&net, "1/view/1");
    says(&cx, "Grouped by Last order, by month");
    says_no(&cx, "Orders");
    assert_eq!(names(&cx).len(), 4);
}

#[test]
fn a_column_is_made_and_changed_and_taken_off_from_its_head() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-add-column");
    types(&mut cx, crate::form::FIELD, "Each order");
    press(&mut cx, "tables-kind-Calculates");
    types(&mut cx, "tables-formula", "={Spent}/{Orders}");
    press(&mut cx, "tables-form-send");
    settled(&mut cx);
    says(&cx, "Each order");
    assert_eq!(net.says(&["Each order"])[0], "120");

    press(&mut cx, "table-column-4");
    picks(&mut cx, say!(total_under_it));
    picks(&mut cx, say!(total_average));
    settled(&mut cx);
    assert_eq!(net.table(1).columns[3].total, Total::Average);
    across::whole_grid(&mut cx);
    says(&cx, "67");

    press(&mut cx, "table-column-4");
    picks(&mut cx, say!(name_and_kind));
    types(&mut cx, crate::form::FIELD, "Visits");
    press(&mut cx, "tables-kind-Text");
    press(&mut cx, "tables-form-send");
    settled(&mut cx);
    let of = &net.table(1).columns[3];
    assert_eq!((of.name.as_str(), &of.kind), ("Visits", &Kind::Text));

    press(&mut cx, "table-column-7");
    picks(&mut cx, say!(take_column_off));
    settled(&mut cx);
    assert!(net.table(1).columns.iter().all(|of| of.name != "Paid"));
    says(&cx, &say!(name_is_off, name = "Paid".to_owned()));
    press(&mut cx, "tables-said-back");
    settled(&mut cx);
    assert!(net.table(1).columns.iter().any(|of| of.name == "Paid"));
}

#[test]
fn a_name_the_table_has_already_is_said_before_it_is_sent() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-add-column");
    types(&mut cx, crate::form::FIELD, "Spent");
    enters(&mut cx, crate::form::FIELD);
    assert_eq!(sent(&cx), []);
    assert!(cx.find("tables-form-problem").is_some(), "{:?}", cx.texts());
    assert!(cx.find(crate::form::FIELD).is_some());
    assert_eq!(net.table(1).columns.len(), 7);
}

#[test]
fn a_column_is_hidden_from_one_reader_until_they_save_it() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-column-4");
    picks(&mut cx, say!(hide_from_view));
    assert!(cx.find("table-column-4").is_none());
    assert_eq!(sent(&cx), []);
    press(&mut cx, "table-column-3");
    picks(&mut cx, say!(hide_from_view));
    press(&mut cx, "table-hidden");
    picks(&mut cx, "Orders");
    assert!(cx.find("table-column-4").is_some());
    assert!(cx.find("table-column-3").is_none());
    press(&mut cx, "table-hidden");
    picks(&mut cx, say!(show_every_column));
    assert!(cx.find("table-column-3").is_some());
    assert!(cx.find("table-hidden").is_none(), "nothing is hidden now");
}

#[test]
fn a_column_shown_again_leaves_the_others_in_the_order_the_view_has_them() {
    let net = Net::started();
    let order = |columns: &[&str]| Op::SaveView {
        table: 1,
        view: None,
        name: "What they spend".into(),
        pick: None,
        group: None,
        columns: Some(columns.iter().map(|of| (*of).to_owned()).collect()),
        drawn: None,
        from: None,
    };
    net.does(BO, order(&["Spent", "Name", "Stage"]));
    let mut cx = opened(&net, "1/view/1");
    press(&mut cx, "table-hidden");
    picks(&mut cx, "Orders");
    cx.host().never::<Submit<Contract>>();
    press(&mut cx, "table-save-view");
    assert!(cx.interactivity("table-save-view").aria.busy);
    assert!(!cx.interactivity("table-add-row").aria.busy);
    let saved = sent(&cx);
    let columns = match &saved[..] {
        [Op::SaveView { columns, .. }] => columns.clone(),
        _ => None,
    };
    let columns = columns.unwrap_or_else(|| panic!("no view in {saved:?}"));
    assert_eq!(columns, ["#3", "#4", "#1", "#2"]);
}

#[test]
fn a_table_taken_off_comes_back_with_one_press() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-more");
    picks(&mut cx, say!(take_table_off));
    settled(&mut cx);
    assert!(net.table(1).removed.is_some());
    says(&cx, say!(no_tables));
    press(&mut cx, "tables-said-back");
    settled(&mut cx);
    assert!(net.table(1).removed.is_none());
}

#[test]
fn a_filter_goes_on_with_all_its_values_and_takes_one_more() {
    let net = Net::started();
    let either = Filter {
        column: "Name".into(),
        test: Test::Is,
        values: Some(vec!["Bay Bikes".into(), "Harbour Gym".into()]),
    };
    net.does(
        BO,
        Op::SaveView {
            table: 1,
            view: None,
            name: "Two of them".into(),
            pick: Some(Pick {
                filters: Some(vec![either]),
                ..Pick::default()
            }),
            group: None,
            columns: None,
            drawn: None,
            from: None,
        },
    );
    let mut cx = opened(&net, "1/view/1");
    press(&mut cx, "table-filter-0");
    press(&mut cx, "tables-form-send");
    assert_eq!(names(&cx), ["Bay Bikes", "Harbour Gym"]);
    press(&mut cx, "table-filter-0");
    press(&mut cx, "tables-another-value");
    types(&mut cx, crate::form::FIELD, "Kaitaia Cafe");
    press(&mut cx, "tables-other-Harbour Gym");
    press(&mut cx, "tables-form-send");
    assert_eq!(names(&cx), ["Kaitaia Cafe", "Bay Bikes"]);
}

#[test]
fn a_calculated_column_called_otherwise_is_shown_as_it_was() {
    let net = Net::started();
    let each = Kind::Calculates {
        formula: "{Spent} / {Orders}".into(),
        shown: Some(tables_contract::Shown::Number { places: Some(2) }),
    };
    let column = NewColumn {
        name: "Each order".into(),
        kind: Some(each.clone()),
        ..NewColumn::default()
    };
    net.does(
        BO,
        Op::AddColumn {
            table: 1,
            column,
            before: None,
            from: None,
        },
    );
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-column-8");
    picks(&mut cx, say!(name_and_kind));
    types(&mut cx, crate::form::FIELD, "An order");
    press(&mut cx, "tables-form-send");
    settled(&mut cx);
    let of = &net.table(1).columns[7];
    assert_eq!((of.name.as_str(), &of.kind), ("An order", &each));
}

/// The page is started again from what was kept of it, as after new code or a phone that put it away.
fn started_again(net: &Net, cx: &TestAppContext, account: u64, route: &str) -> TestAppContext {
    let kept = cx.snapshot().unwrap();
    let mut again = handled(net);
    again.restore::<Tables>(&kept).unwrap();
    seat(&mut again, Some(account), route);
    again
}

#[test]
fn what_was_asked_of_the_rows_outlives_the_page() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    asks_for_the_quiet(&mut cx);
    press(&mut cx, "table-column-1");
    picks(&mut cx, say!(a_to_z));
    let shown = names(&cx);
    assert_eq!(shown, ["Harbour Gym", "Northside Dental"]);
    let again = started_again(&net, &cx, ADA, "1");
    assert_eq!(names(&again), shown);
    says(&again, "Stage is Quiet");
    assert!(again.find("table-put-back").is_some());
}

#[test]
fn what_one_account_looked_for_is_not_there_for_the_next() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    looks_for(&mut cx, "gym");
    assert_eq!(names(&cx), ["Harbour Gym"]);
    let again = started_again(&net, &cx, ADA, "1");
    assert_eq!(names(&again), ["Harbour Gym"]);
    let next = started_again(&net, &cx, BO, "1");
    assert_eq!(names(&next).len(), 4);
}

#[test]
fn a_menu_waits_to_hear_where_its_button_lies_and_stands_beside_it() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    cx.simulate_click("table-group");
    cx.run_until_parked();
    assert!(cx.find("tables-menu-0").is_none(), "it would lie anywhere");
    cx.simulate_bounds("tables-menu-control", (300., 40.), (90., 28.));
    cx.run_until_parked();
    assert!(cx.find("tables-menu-0").is_some(), "{:?}", cx.texts());
    assert!(cx.find("tables-menu-control").is_none());
}

#[test]
fn what_is_asked_opens_its_menu_beside_itself_and_not_at_the_button_over_it() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-group");
    picks(&mut cx, "Stage");
    for (pressed, other) in [
        ("table-grouped", "table-group"),
        ("table-group", "table-grouped"),
    ] {
        press(&mut cx, pressed);
        assert!(cx.find("tables-menu-0").is_some(), "{:?}", cx.texts());
        let is_open = |id: &str| cx.interactivity(id).aria.expanded;
        assert_eq!(
            (is_open(pressed), is_open(other)),
            (Some(true), Some(false))
        );
    }
}

#[test]
fn where_no_row_passes_one_press_shows_them_all() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    looks_for(&mut cx, "nobody at all");
    says(&cx, say!(no_match));
    press(&mut cx, "table-all-rows");
    assert_eq!(names(&cx).len(), 4);
    assert!(cx.find("table-search").is_none());
}
