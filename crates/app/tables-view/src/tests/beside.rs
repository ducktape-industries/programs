//! What stands beside the rows: the fields of one, what was done to it and by whom, where a value is
//! from, and a table or a row in the card of a link.
use tables_contract::What;
use view::methods::{Framing, FramingGiven};

use super::*;

#[test]
fn a_row_opens_as_its_fields_and_is_written_there() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-open-4");
    is_at(&cx, "1/row/4");
    says(&cx, "Harbour Gym");
    press(&mut cx, "table-field-4-3");
    types(&mut cx, "field-4-3", "1000");
    enters(&mut cx, "field-4-3");
    assert_eq!(sent(&cx), [write(4, 3, "1000")]);
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("field-4-4"));
    settled(&mut cx);
    says(&cx, "$1,000.00");
}

#[test]
fn a_row_that_is_gone_says_so_and_a_deleted_one_comes_back() {
    let net = Net::started();
    let cx = opened(&net, "1/row/40");
    says(&cx, say!(row_is_gone));
    let mut cx = opened(&net, "1/row/3");
    press(&mut cx, "table-row-menu");
    picks(&mut cx, say!(delete_row));
    settled(&mut cx);
    assert_eq!(names(&cx).len(), 3);
    press(&mut cx, "tables-said-back");
    settled(&mut cx);
    assert_eq!(names(&cx).len(), 4);
}

#[test]
fn a_table_says_what_was_done_to_it_and_any_of_it_is_taken_back() {
    let net = Net::started();
    let from = Some(ASKED.to_owned());
    net.does(
        BO,
        Op::Write {
            table: 1,
            rows: vec![puts(1, 2, "Lead")],
            since: None,
            today: None,
            from,
        },
    );
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-more");
    press(&mut cx, say!(history));
    says(&cx, &words::what(&What::Added { rows: 4, first: 1 }));
    says(&cx, &words::what(&What::Wrote { rows: 1, cells: 1 }));
    assert!(cx.find("table-asked-3").is_some(), "{:?}", cx.texts());
    press(&mut cx, "table-back-3");
    settled(&mut cx);
    let back = Op::TakeBack {
        table: 1,
        changes: vec![3],
        from: None,
    };
    assert_eq!(sent(&cx), [back]);
    assert_eq!(net.says(&["Stage"])[0], "Quiet");
    says(
        &cx,
        &words::what(&What::TookBack {
            changes: vec![3],
            rows: 1,
        }),
    );
    for stands in ["Lead", "Quiet"] {
        let newest = format!("table-back-{}", net.table(1).change);
        let offers = format!("{:?}", cx.node(&newest));
        assert!(offers.contains(say!(undo)), "{offers}");
        press(&mut cx, &newest);
        settled(&mut cx);
        assert_eq!(net.says(&["Stage"])[0], stands);
    }
}

#[test]
fn the_history_of_a_row_says_what_stood_in_its_cells() {
    let net = Net::started();
    net.does(BO, write(1, 2, "Lead"));
    let mut cx = opened(&net, "1/row/1");
    press(&mut cx, "table-side-past");
    let was = say!(
        column_was,
        column = "Stage".to_owned(),
        was = "Quiet".to_owned()
    );
    says(&cx, &was);
}

#[test]
fn a_change_to_an_empty_cell_says_so_and_has_its_author_just_below() {
    let net = Net::started();
    net.does(BO, write(3, 3, "480"));
    let mut cx = opened(&net, "1/row/3");
    press(&mut cx, "table-side-past");
    says(&cx, "Changed Spent · previously empty");
    let id = format!("table-change-{}", net.table(1).change);
    let line = cx.node(&id);
    let laid = view::testing::laid::laid(line, cx.styles(), 428.);
    let height = laid.place(&id).unwrap().height();
    assert!((64. ..=72.).contains(&height), "{height}");
}

/// Somebody found what one row spent and looked for the last order of another in vain.
fn looked_up(net: &Net) {
    let mut found = puts(3, 3, "480");
    found.cells[0].note = Some("Their yearly report, page 4".into());
    found.cells[0].link = Some("https://bay-bikes.example/report".into());
    let mut looked = puts(4, 5, "");
    looked.cells[0].note = Some("Not on their site".into());
    net.does(
        BO,
        Op::Write {
            table: 1,
            rows: vec![found, looked],
            since: None,
            today: None,
            from: None,
        },
    );
}

#[test]
fn what_was_looked_for_and_not_found_says_so_and_is_asked_for() {
    let net = Net::started();
    looked_up(&net);
    let mut cx = opened(&net, "1");
    says(&cx, "Not on their site");
    press(&mut cx, "table-add-filter");
    picks(&mut cx, "Last order");
    press(&mut cx, "tables-test-NotFound");
    press(&mut cx, "tables-form-send");
    assert_eq!(names(&cx), ["Harbour Gym"]);
    press(&mut cx, "table-filter-0");
    press(&mut cx, "tables-test-Empty");
    press(&mut cx, "tables-form-send");
    assert_eq!(names(&cx), ["Bay Bikes"]);
}

fn in_the_pane(cx: &TestAppContext, key: &str) -> bool {
    fn found(node: &view::wire::Node, key: &str) -> bool {
        node.key() == Some(key) || node.children().iter().any(|child| found(child, key))
    }
    let pane = cx.node("tables-side-over").children().get(1);
    pane.is_some_and(|pane| found(pane, key))
}

#[test]
fn a_floating_row_opens_its_menu_and_the_source_of_a_cell_in_front_of_it() {
    let net = Net::started();
    looked_up(&net);
    let mut cx = opened(&net, "1");
    cx.simulate_resize(640., 800.);
    press(&mut cx, "table-open-3");
    press(&mut cx, "table-row-menu");
    assert!(cx.find("tables-menu-0").is_some());
    assert!(cx.find("tables-menu-lines").is_none());
    cx.simulate_dismiss("tables-over");
    cx.simulate_enter("table-row-menu");
    cx.run_until_parked();
    assert!(in_the_pane(&cx, "tables-menu"));
    cx.assert_fitted_sheet("tables-menu");
    assert!(cx.find("tables-menu-lines").is_some());
    cx.simulate_dismiss("tables-menu");
    press(&mut cx, "table-source-3-3");
    assert!(in_the_pane(&cx, "tables-source"));
    says(&cx, "Their yearly report, page 4");
    cx.simulate_resize(1024., 800.);
    assert_eq!(cx.node("tables-side-over").children().len(), 1);
    assert!(cx.find("tables-source-page").is_some());
    cx.simulate_resize(640., 800.);
    cx.simulate_dismiss("tables-source");
    assert!(cx.find("tables-source-page").is_none());
    assert!(cx.find("table-row-menu").is_some());
}

#[test]
fn a_table_form_keeps_the_typing_when_a_row_floats_and_docks() {
    let net = Net::started();
    let mut cx = opened(&net, "1/row/3");
    cx.simulate_resize(1024., 800.);
    press(&mut cx, "table-more");
    picks(&mut cx, say!(rename_table));
    let field = "tables-form-field";
    let was = cx.field_text(field);
    types(&mut cx, field, "Work");
    cx.simulate_resize(640., 800.);
    assert!(in_the_pane(&cx, "tables-form"));
    cx.simulate_undo();
    assert_eq!(cx.field_text(field), was);
    cx.simulate_resize(1024., 800.);
    cx.simulate_redo();
    assert_eq!(cx.field_text(field).as_deref(), Some("Work"));
}

#[test]
fn a_value_says_where_it_is_from_and_is_taken_back_from_there() {
    let net = Net::started();
    looked_up(&net);
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-3-3-source");
    says(&cx, "$480.00");
    says(&cx, "Their yearly report, page 4");
    says(&cx, "Bo Rangi");
    assert!(cx.find("tables-source-page").is_some());
    press(&mut cx, "tables-source-back");
    settled(&mut cx);
    assert_eq!(net.says(&["Spent"])[2], "");
}

#[test]
fn a_link_opens_as_it_is_said_and_one_the_app_opens_nothing_for_has_no_button() {
    let net = Net::started();
    let site = Op::AddColumn {
        table: 1,
        column: column("Site", Kind::Link),
        before: None,
        from: None,
    };
    net.does(ADA, site);
    for (typed, opens) in [
        ("northside.example", Some("https://northside.example")),
        (
            "http://northside.example",
            Some("https://northside.example"),
        ),
        (
            "mina@northside.example",
            Some("mailto:mina@northside.example"),
        ),
        (
            "https://northside.example/a",
            Some("https://northside.example/a"),
        ),
        (
            "northside.example/@mina",
            Some("https://northside.example/@mina"),
        ),
        ("tel:021555123", None),
    ] {
        net.does(ADA, write(1, 8, typed));
        let mut cx = opened(&net, "1");
        press(&mut cx, "cell-1-8");
        assert_eq!(
            cx.find("table-cell-link").is_some(),
            opens.is_some(),
            "{typed}"
        );
        if opens.is_some() {
            press(&mut cx, "table-cell-link");
        }
        let visits = cx.host().requests::<LinkVisit>();
        let visited = visits.first().map(|visit| visit.link.as_str());
        assert_eq!(visited, opens, "{typed}");
    }
}

pub(super) fn in_a_card(net: &Net, route: &str) -> TestAppContext {
    framed(handled(net), route)
}

pub(super) fn framed(mut cx: TestAppContext, route: &str) -> TestAppContext {
    let _ = cx.host().stream::<FramingGiven>();
    seated(&mut cx, Some(ADA), route);
    let given = view::Given {
        inline: true,
        titled: true,
        ..view::Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        ..Framing::default()
    });
    cx.run_until_parked();
    cx
}

#[test]
fn the_card_of_a_row_says_its_cells_and_moves_with_them() {
    let net = Net::started();
    let mut cx = in_a_card(&net, "1/row/1");
    says(&cx, "Stage");
    says(&cx, "Quiet");
    assert!(cx.find("table-lines").is_none());
    net.does(BO, write(1, 2, "Lead"));
    settled(&mut cx);
    says(&cx, "Lead");
}

#[test]
fn the_card_of_a_table_says_its_first_rows_and_how_many_more_there_are() {
    let net = Net::started();
    let more: Vec<Vec<String>> = (1..=20).map(|at| vec![format!("Shop {at}")]).collect();
    net.does(
        BO,
        Op::Add {
            table: 1,
            columns: vec!["Name".into()],
            rows: more,
            today: None,
            from: None,
        },
    );
    let cx = in_a_card(&net, "1");
    says(&cx, "Northside Dental");
    says_no(&cx, "Shop 20");
    says(&cx, "more rows");
}

#[test]
fn a_card_says_each_value_as_the_table_does_and_reads_no_more_rows_than_it_shows() {
    let net = Net::started();
    let each = NewColumn {
        name: "Each".into(),
        kind: Some(Kind::Calculates {
            formula: "=Spent/Orders".into(),
            shown: None,
        }),
        ..NewColumn::default()
    };
    let add = Op::AddColumn {
        table: 1,
        column: each,
        before: None,
        from: None,
    };
    net.does(BO, add);
    let cx = in_a_card(&net, "1/row/4");
    for said in ["$960.00", "120", "Bo Rangi"] {
        says(&cx, said);
    }
    says_no(&cx, "2026-09-30");
    let cx = in_a_card(&net, "1");
    says(&cx, "$18,240.00");
    let asked = cx.host().requests::<Asked<Contract>>();
    let whole = |query: &&Query| matches!(query, Query::Whole { .. } | Query::Tables { .. });
    assert_eq!(asked.iter().find(whole), None);
}
