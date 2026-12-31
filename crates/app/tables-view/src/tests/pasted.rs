//! Cells copied from a sheet and pasted into a cell of the list.
use view::methods::{ClipboardFiles, Pasted};

use super::*;

fn holds(cx: &TestAppContext, text: &str) {
    let text = text.to_owned();
    cx.host().handle::<ClipboardFiles>(move |()| {
        Ok(Pasted {
            files: Vec::new(),
            text: text.clone(),
        })
    });
}

/// Presses the cell and pastes `text` in it.
fn pastes(cx: &mut TestAppContext, cell: &str, text: &str) {
    holds(cx, text);
    press(cx, cell);
    key(cx, cell, "ctrl-v");
}

fn puts_all(cells: &[(u64, &[(u32, &str)])]) -> Op {
    let put = |(column, to): &(u32, &str)| Put {
        column: format!("#{column}"),
        to: (*to).into(),
        ..Put::default()
    };
    let rows = cells.iter().map(|(row, cells)| PutRow {
        row: *row,
        cells: cells.iter().map(put).collect(),
    });
    Op::Write {
        table: 1,
        rows: rows.collect(),
        since: None,
        today: Some("2026-12-30".into()),
        from: None,
    }
}

#[test]
fn one_value_goes_among_the_words_of_the_cell() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    pastes(&mut cx, "cell-3-1", " and Skates\r\n");
    assert_eq!(sent(&cx), []);
    enters(&mut cx, "cell-3-1");
    settled(&mut cx);
    assert_eq!(net.says(&["Name"])[2], "Bay Bikes and Skates");
}

#[test]
fn several_go_over_the_cells_to_the_right_and_under_it_in_one_op() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    pastes(
        &mut cx,
        "cell-2-3",
        "1,000\t12\t2026-12-01\r\n2,000\t\t\r\n",
    );
    says(&cx, "$2,000.00");
    across::whole_grid(&mut cx);
    says(&cx, "$22,200.00");
    let first: &[(u32, &str)] = &[(3, "1,000"), (4, "12"), (5, "2026-12-01")];
    let second: &[(u32, &str)] = &[(3, "2,000"), (4, ""), (5, "")];
    assert_eq!(sent(&cx), [puts_all(&[(2, first), (3, second)])]);
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-2-3"));
    says(&cx, &say!(pasted_over, rows = 2_u64));
    settled(&mut cx);
    let spent = net.says(&["Spent", "Orders", "Last order"]);
    assert_eq!(spent[1..3], ["1000 | 12 | 2026-12-01", "2000 |  | "]);
}

#[test]
fn what_goes_past_the_last_row_becomes_new_rows_and_one_press_takes_all_of_it_back() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    let was = net.says(&["Name", "Stage"]);
    pastes(
        &mut cx,
        "cell-4-1",
        "Hill Cafe\tLead\nTui Books\tQuiet\n\t\nRimu Vets\tAsleep\n",
    );
    settled(&mut cx);
    let now = net.says(&["Name", "Stage"]);
    assert_eq!(
        now[3..],
        [
            "Hill Cafe | Lead",
            "Tui Books | Quiet",
            "Rimu Vets | Asleep"
        ]
    );
    let said = [
        say!(pasted_over, rows = 1_u64),
        say!(pasted_new, rows = 2_u64),
        say!(pasted_unread, cells = 1_u64),
    ];
    says(&cx, &said.join(" "));
    press(&mut cx, "tables-said-back");
    settled(&mut cx);
    assert_eq!(net.says(&["Name", "Stage"]), was);
}

#[test]
fn what_is_right_of_the_last_column_stays_out_and_is_said() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    pastes(&mut cx, "cell-1-7", "no\tmore\t\nyes\t\tand more");
    settled(&mut cx);
    assert_eq!(net.says(&["Paid"])[..2], ["no", "yes"]);
    let said = [
        say!(pasted_over, rows = 2_u64),
        say!(pasted_left_out, cells = 2_u64),
    ];
    says(&cx, &said.join(" "));
}

#[test]
fn a_column_that_calculates_goes_on_doing_so_and_the_ones_after_it_get_their_own() {
    let net = Net::started();
    let formula = "{Spent} * 2".into();
    let twice = Op::AddColumn {
        table: 1,
        column: column(
            "Twice",
            Kind::Calculates {
                formula,
                shown: None,
            },
        ),
        before: Some("Orders".into()),
        from: None,
    };
    net.does(ADA, twice);
    let mut cx = opened(&net, "1");
    pastes(&mut cx, "cell-1-3", "10\t999\t3\n20\t999\t4");
    settled(&mut cx);
    let now = net.says(&["Spent", "Twice", "Orders"]);
    assert_eq!(now[..2], ["10 | 20 | 3", "20 | 40 | 4"]);
}

#[test]
fn rows_that_are_begun_have_what_the_filter_asks_for() {
    let net = Net::started();
    let leads = tables_contract::Pick {
        filters: Some(vec![tables_contract::Filter {
            column: "Stage".into(),
            test: tables_contract::Test::Is,
            values: Some(vec!["Lead".into()]),
        }]),
        ..Default::default()
    };
    let view = Op::SaveView {
        table: 1,
        view: None,
        name: "Leads".into(),
        pick: Some(leads),
        group: None,
        columns: None,
        drawn: None,
        from: None,
    };
    net.does(ADA, view);
    let mut cx = opened(&net, "1/view/1");
    let first = format!("cell-{}-1", u64::MAX);
    pastes(&mut cx, &first, "Tui Books\nRimu Vets");
    settled(&mut cx);
    let now = net.says(&["Name", "Stage"]);
    assert_eq!(now[4..], ["Tui Books | Lead", "Rimu Vets | Lead"]);
}

#[test]
fn a_paste_that_is_refused_shows_the_rows_as_they_were_and_says_why() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    net.does(
        BO,
        Op::Delete {
            table: 1,
            rows: vec![3],
            from: None,
        },
    );
    pastes(
        &mut cx,
        "cell-2-1",
        "Kaitaia Kitchen\nBay Boats\nHarbour Pool\nRimu Vets",
    );
    says_no(&cx, "Kaitaia Kitchen");
    says_no(&cx, "Rimu Vets");
    assert_eq!(cx.field_text("cell-2-1").as_deref(), Some("Kaitaia Cafe"));
    assert!(cx.find("tables-said").is_some(), "{:?}", cx.texts());
    settled(&mut cx);
    assert_eq!(net.says(&["Name"])[1], "Kaitaia Cafe");
}

#[test]
fn many_rows_go_in_lots_and_what_is_typed_meanwhile_lands_in_its_row() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    let first = format!("cell-{}-1", u64::MAX);
    let names: Vec<String> = (1..=2_500).map(|at| format!("Shop {at}")).collect();
    cx.host().never::<Submit<Contract>>();
    pastes(&mut cx, &first, &names.join("\n"));
    key(&mut cx, &first, "tab");
    let stage = format!("cell-{}-3", u64::MAX);
    press(&mut cx, &stage);
    types(&mut cx, &stage, "70");
    enters(&mut cx, &stage);
    let of = net.clone();
    cx.host()
        .handle::<Submit<Contract>>(move |op| Ok(applied(of.send(ADA, op).expect("the op lands"))));
    cx.host().answer_held::<Submit<Contract>>();
    settled(&mut cx);
    assert_eq!(net.table(1).rows, 2_504);
    assert_eq!(
        net.says(&["Name", "Spent"])[4..6],
        ["Shop 1 | 70", "Shop 2 | "]
    );
    says(&cx, &say!(pasted_new, rows = 2_500_u64));
}
