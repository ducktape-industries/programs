//! A spreadsheet brought in and taken out: what each column is read as, its rows on their way, and the
//! same table as a file again.
use std::cell::{Cell as Count, RefCell};
use std::rc::Rc;

use table_files::{Column as Wide, Holds, Is, Said as Written, Shows, excel};
use view::methods::{
    ChainTx, FilePick, FileRead, FileSaveBytes, Located, NamedChanges, Outcome, Picked, Receipt,
    Submitted, Tx,
};

use super::*;

pub(super) const SALES: &str = "\
Customer,Stage,Owner,Spent,Last order,Paid
Northside Dental,Quiet,Ada,\"$18,240.00\",28/08/2026,yes
Kaitaia Cafe,Regular,Bo Rangi,\"$3,120.50\",21/12/2026,no
Bay Bikes,Regular,Ada,$96.00,ask Kiri,no
Harbour Gym,Quiet,Ada,$960.00,30/09/2026,yes
";

pub(super) fn dropped(cx: &mut TestAppContext, name: &str, bytes: Vec<u8>) {
    let size = bytes.len() as u64;
    cx.host().handle::<FileRead>(move |_| Ok(bytes.clone()));
    let file = Picked {
        name: name.into(),
        size,
        file: 7,
    };
    cx.simulate_file_drop("tables", vec![file]);
    cx.run_until_parked();
}

fn reads(cx: &mut TestAppContext, at: usize, kind: crate::form::KindIs) {
    let button = format!("file-column-{at}");
    let node = cx.node(&button);
    let said = format!("{node:?}").contains(&format!("\"{}\"", words::kind(kind)));
    assert!(said, "column {at} is not read as {kind:?}: {node:?}");
}

#[test]
fn a_file_is_looked_over_and_then_its_rows_are_a_table() {
    use crate::form::KindIs;
    let net = Net::empty();
    let mut cx = opened(&net, "");
    dropped(&mut cx, "Sales.csv", SALES.into());
    says(&cx, &say!(rows_and_columns, rows = 4_u64, columns = 6_u64));
    let kinds = [
        KindIs::Text,
        KindIs::Choice,
        KindIs::Person,
        KindIs::Money,
        KindIs::Date,
        KindIs::YesNo,
    ];
    for (at, kind) in kinds.into_iter().enumerate() {
        reads(&mut cx, at, kind);
    }
    says(&cx, "“ask Kiri”");
    press(&mut cx, "file-odd-4");
    let odd = format!("{:?}", cx.node("file-odd-4-0"));
    assert!(odd.contains("Row 4, ask Kiri"), "{odd}");
    press(&mut cx, "file-odd-4");
    assert!(cx.find("file-odd-4-0").is_none());
    says(&cx, say!(who_reads_it));
    assert_eq!(sent(&cx), []);
    press(&mut cx, "file-add");
    settled(&mut cx);
    is_at(&cx, "1");
    assert_eq!(net.table(1).name, "Sales");
    says(&cx, "Northside Dental");
    let rows = net.says(&["Customer", "Owner", "Spent", "Last order", "Paid"]);
    assert_eq!(
        rows[0],
        "Northside Dental | <@21> | 18240 | 2026-08-28 | yes"
    );
    assert_eq!(rows[2], "Bay Bikes | <@21> | 96 | ask Kiri | no");
    assert!(cx.find("table-under-way").is_none(), "every row is in");
}

#[test]
fn a_dollar_in_a_picked_or_dropped_file_means_local_dollars_where_they_are_used() {
    for (locale, currency) in [("en-NZ", "NZD"), ("ko-KR", "USD")] {
        for picked in [true, false] {
            let net = Net::empty();
            let mut cx = opened(&net, "");
            cx.simulate_locale(&[locale]);
            cx.run_until_parked();
            if picked {
                let file = Picked {
                    name: "Sales.csv".into(),
                    size: SALES.len() as u64,
                    file: 7,
                };
                cx.host()
                    .handle::<FilePick>(move |_| Ok(vec![file.clone()]));
                cx.host().handle::<FileRead>(|_| Ok(SALES.into()));
                press(&mut cx, "tables-file");
            } else {
                dropped(&mut cx, "Sales.csv", SALES.into());
            }
            press(&mut cx, "file-add");
            settled(&mut cx);
            assert_eq!(net.says(&["Spent"])[0], "18240");
            assert_eq!(
                net.table(1).columns[3].kind,
                Kind::Money {
                    currency: currency.into()
                }
            );
        }
    }
}

#[test]
fn a_column_is_read_otherwise_before_the_rows_are_added() {
    use crate::form::KindIs;
    let net = Net::empty();
    let mut cx = opened(&net, "");
    dropped(&mut cx, "Sales.csv", SALES.into());
    press(&mut cx, "file-column-1");
    let text = crate::form::KINDS
        .iter()
        .position(|kind| *kind == KindIs::Text);
    press(&mut cx, &format!("tables-menu-{}", text.unwrap()));
    reads(&mut cx, 1, KindIs::Text);
    press(&mut cx, "file-cancel");
    says(&cx, say!(no_tables));
    assert_eq!(sent(&cx), []);
}

#[test]
fn what_is_no_spreadsheet_says_so() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    dropped(
        &mut cx,
        "photo.png",
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(),
    );
    says(
        &cx,
        &say!(file_does_not_read, file = "photo.png".to_owned()),
    );
    assert!(cx.find("file-add").is_none());
}

#[test]
fn rows_go_in_lots_and_go_on_from_where_they_stood_when_one_was_refused() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    let left = Rc::new(Count::new(2));
    let (of, may) = (net.clone(), left.clone());
    cx.host().handle::<Submit<Contract>>(move |op| {
        if may.get() == 0 {
            return Ok(refused("capacity", "The block is full."));
        }
        may.set(may.get() - 1);
        Ok(applied(of.send(ADA, op).expect("the op lands")))
    });
    let rows: String = (1..=4_500).map(|at| format!("Shop {at},{at}\n")).collect();
    dropped(
        &mut cx,
        "Shops.csv",
        format!("Shop,Sold\n{rows}").into_bytes(),
    );
    press(&mut cx, "file-add");
    assert_eq!(net.table(1).rows, 2_000);
    says(
        &cx,
        &say!(
            rows_are_in,
            landed = "2,000".to_owned(),
            of = "4,500".to_owned()
        ),
    );
    says(&cx, "The block is full.");
    left.set(9);
    press(&mut cx, "table-go-on");
    settled(&mut cx);
    assert_eq!(net.table(1).rows, 4_500);
    assert_eq!(sent(&cx).len(), 5, "one table, three lots and one refused");
    assert!(cx.find("table-under-way").is_none());
}

const FRAME: [u8; 32] = [7; 32];
/// The last block that may carry an op of these tests.
const UNTIL: u64 = 90;

/// Each lot of rows goes out and its answer is lost: a block carries it, or none does. Somebody else adds
/// a row to the table meanwhile.
fn answers_are_lost(net: &Net, cx: &TestAppContext, is_carried: bool) {
    let of = net.clone();
    let carried = Rc::new(RefCell::new(None));
    let found = carried.clone();
    let _ = cx.host().stream::<NamedChanges>();
    cx.host()
        .handle::<ChainTx>(move |_| Ok(found.borrow().clone()));
    cx.host().handle::<Submit<Contract>>(move |op| {
        if !matches!(op, Op::Add { .. }) {
            return Ok(applied(of.send(ADA, op).expect("the op lands")));
        }
        let theirs = Op::Add {
            table: 1,
            columns: vec!["#1".into()],
            rows: vec![vec!["Somebody else's".into()]],
            today: None,
            from: None,
        };
        of.does(BO, theirs);
        if is_carried {
            let output = of.send(ADA, op).expect("the op lands");
            let receipt = Receipt {
                program: tables_contract::PROGRAM.into(),
                outcome: Outcome::Applied { output },
                events: Vec::new(),
                nested: Vec::new(),
            };
            let tx = Tx {
                hash: FRAME,
                receipt: Some(receipt),
                ..Tx::default()
            };
            let located = Located {
                tx,
                ..Located::default()
            };
            carried.replace(Some(located));
        }
        Ok(Submitted::InDoubt {
            frame: FRAME,
            until: UNTIL,
        })
    });
}

fn shops() -> Vec<u8> {
    let rows: String = (1..=2_500).map(|at| format!("Shop {at},{at}\n")).collect();
    format!("Shop,Sold\n{rows}").into_bytes()
}

#[test]
fn rows_whose_answer_was_lost_are_added_once_whoever_adds_beside_them() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    answers_are_lost(&net, &cx, true);
    dropped(&mut cx, "Shops.csv", shops());
    press(&mut cx, "file-add");
    settled(&mut cx);
    assert_eq!(net.table(1).rows, 2_500 + 2, "two lots and two of Bo's");
    assert!(cx.find("table-under-way").is_none(), "{:?}", cx.texts());
}

#[test]
fn rows_no_block_took_wait_for_whoever_brought_them() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    answers_are_lost(&net, &cx, false);
    dropped(&mut cx, "Shops.csv", shops());
    press(&mut cx, "file-add");
    assert!(cx.find("table-go-on").is_none(), "a block may carry them");
    let past = Head {
        height: UNTIL + 1,
        time: NOW,
        ..Head::default()
    };
    cx.host().stream::<ChainHeads>().send(past);
    cx.run_until_parked();
    assert_eq!(net.table(1).rows, 1, "Bo's alone");
    assert!(cx.find("table-go-on").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_file_with_no_row_of_names_loses_none_of_its_rows() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    let bank = "2026-01-02,Bunnings,45.10\n2026-01-03,Countdown,12.00\n";
    dropped(&mut cx, "Bank.csv", bank.into());
    says(&cx, &say!(rows_and_columns, rows = 2_u64, columns = 3_u64));
    press(&mut cx, "file-add");
    settled(&mut cx);
    assert_eq!(net.table(1).rows, 2);
}

#[test]
fn a_year_names_a_column_and_a_row_of_names_can_be_a_row_like_the_others() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    let regions = "Sold by region\nRegion,2021,2022\nOtago,n/a,n/a\nNelson,4,5\n";
    dropped(&mut cx, "Regions.csv", regions.into());
    says(&cx, &say!(names_in_row, row = 2_u64));
    says(&cx, &say!(rows_over_the_names, rows = 1_u64));
    says(&cx, &say!(rows_and_columns, rows = 2_u64, columns = 3_u64));
    press(&mut cx, "file-names");
    says(&cx, &say!(rows_and_columns, rows = 4_u64, columns = 3_u64));
    press(&mut cx, "file-names");
    press(&mut cx, "file-add");
    settled(&mut cx);
    let names = net.table(1).columns;
    let names: Vec<&str> = names.iter().map(|column| column.name.as_str()).collect();
    assert_eq!(names, ["Region", "2021", "2022"]);
    assert_eq!(net.says(&["Region"]), ["Otago", "Nelson"]);
}

#[test]
fn days_go_out_as_days_and_with_their_time() {
    let net = Net::started();
    let after = Kind::Calculates {
        formula: "{Last order} + 30".into(),
        shown: None,
    };
    let column = NewColumn {
        name: "Ring them".into(),
        kind: Some(after),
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
    net.does(BO, write(2, 5, "2026-12-21 14:30"));
    let mut cx = opened(&net, "1");
    cx.host().handle::<FileSaveBytes>(|_| Ok(true));
    press(&mut cx, "table-more");
    picks(&mut cx, say!(save_as_file));
    press(&mut cx, say!(excel_whole_table));
    let saved = cx.host().requests::<FileSaveBytes>();
    let sheets = table_files::read(&saved[0].bytes).expect("the book reads");
    let is = |row: usize, column: usize| sheets[0].rows[row].cells[column].is.clone();
    let day = |typed: &str| Is::Day(day_of(typed), None);
    assert_eq!(is(1, 4), day("2026-08-28"));
    assert_eq!(is(1, 7), day("2026-09-27"));
    let at = 14 * 3_600 + 30 * 60;
    assert_eq!(is(2, 4), Is::Day(day_of("2026-12-21"), Some(at)));
}

fn day_of(typed: &str) -> i32 {
    use tables_contract::day::{Day, DayOrder};
    Day::read(typed, DayOrder::DayFirst, None).map_or(0, |day| day.day)
}

fn a_book() -> Vec<u8> {
    let wide = |name: &str, wears: Shows| Wide {
        name: name.into(),
        wears,
    };
    let columns = [
        wide("Customer", Shows::Plain),
        wide("Spent", Shows::Money("NZD".into(), 2)),
        wide("Orders", Shows::Number(None)),
        wide("Each order", Shows::Money("NZD".into(), 2)),
    ];
    let plain = |holds: Holds| Written {
        holds,
        formula: None,
    };
    let row = |name: &str, spent: &str, orders: &str, each: &str| {
        vec![
            plain(Holds::Text(name.into())),
            plain(Holds::Number(spent.into())),
            plain(Holds::Number(orders.into())),
            Written {
                holds: Holds::Number(each.into()),
                formula: Some("{#2}/{#3}".into()),
            },
        ]
    };
    let rows = vec![
        row("Northside Dental", "18240", "152", "120"),
        row("Kaitaia Cafe", "3120.5", "41", "76.1097560976"),
    ];
    excel("Customers", &columns, &rows)
}

#[test]
fn the_formulas_of_a_book_come_along_and_go_back_out() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    dropped(&mut cx, "Customers.xlsx", a_book());
    says(&cx, "{Spent}");
    says(&cx, "76.11");
    says_no(&cx, "76.1097560976");
    press(&mut cx, "file-add");
    settled(&mut cx);
    assert_eq!(net.says(&["Each order"]), ["120", "76.1097560976"]);
    cx.host().handle::<FileSaveBytes>(|_| Ok(true));
    press(&mut cx, "table-more");
    picks(&mut cx, say!(save_as_file));
    press(&mut cx, say!(excel_whole_table));
    let saved = cx.host().requests::<FileSaveBytes>();
    assert_eq!(saved[0].name, "Customers.xlsx");
    says(
        &cx,
        &say!(name_is_saved, name = "Customers.xlsx".to_owned()),
    );
    let sheets = table_files::read(&saved[0].bytes).expect("the book reads");
    let each = &sheets[0].rows[1].cells[3];
    assert_eq!(each.formula.as_deref(), Some("{#2} / {#3}"));
    assert_eq!(each.is, Is::Number("120".into()));
}

#[test]
fn the_rows_that_are_shown_go_out_as_csv() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    cx.host().handle::<FileSaveBytes>(|_| Ok(true));
    looks_for(&mut cx, "cafe");
    press(&mut cx, "table-more");
    picks(&mut cx, say!(save_as_file));
    press(&mut cx, say!(csv_these_rows));
    let saved = cx.host().requests::<FileSaveBytes>();
    let said = String::from_utf8(saved[0].bytes.clone()).expect("words");
    let lines: Vec<&str> = said.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("Name,Stage,Spent"), "{lines:?}");
    assert!(lines[1].starts_with("Kaitaia Cafe,Regular,"), "{lines:?}");
    assert!(lines[1].contains("Bo Rangi"), "{lines:?}");
}
