//! Tables over its ops and queries, as two people use a list of customers.
use identity_role::mock::{HostIdentity as _, Roster};
use identity_role::{Kind as Whose, Profile};
use program::{Env, MockHost};

use super::*;

mod answers;
mod back;
mod dated;
mod kinds;
mod screens;
mod shape;
mod told;

const ADA: u64 = 1;
const GRACE: u64 = 2;
const ASKED: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/general/41";
/// 30 December 2026, 10:00.
const NOW: u64 = 1_798_624_800_000;

fn env() -> Env {
    Env {
        time: NOW,
        ..MockHost::env(PROGRAM)
    }
}

fn try_send(host: &MockHost, by: u64, op: Op) -> Result<Landed, Error> {
    answered(host, by, op)
}

fn answered<T: borsh::BorshDeserialize>(host: &MockHost, by: u64, op: Op) -> Result<T, Error> {
    let env = env().signed(by.to_le_bytes().to_vec(), Some(by));
    host.attempt(|| Tables::execute(&host.exec(env), op))?;
    Ok(abi::decode(&host.borrow().output).unwrap())
}

fn send(host: &MockHost, by: u64, op: Op) -> Landed {
    try_send(host, by, op).unwrap_or_else(|refused| panic!("{refused:?}"))
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Tables::query(&host.query(env()), query).unwrap()
}

fn refusal(host: &MockHost, by: u64, op: Op) -> String {
    try_send(host, by, op).unwrap_err().message
}

fn host() -> MockHost {
    let host = MockHost::default();
    let people = [(ADA, "Ada"), (GRACE, "Grace Hopper")].map(|(number, name)| Profile {
        number,
        name: name.into(),
        kind: Whose::User,
    });
    host.identity(Roster::from(people.to_vec()));
    host
}

fn column(name: &str, kind: Kind) -> NewColumn {
    NewColumn {
        name: name.into(),
        kind: Some(kind),
        ..NewColumn::default()
    }
}

fn customers() -> Op {
    let money = || Kind::Money {
        currency: "nzd".into(),
    };
    let each = Kind::Calculates {
        formula: "=Spent/{Orders}".into(),
        shown: Some(Shown::Money {
            currency: "NZD".into(),
        }),
    };
    Op::Create {
        name: "Customers".into(),
        columns: vec![
            column("Name", Kind::Text),
            NewColumn {
                choices: Some(vec!["Lead".into(), "Regular".into(), "Quiet".into()]),
                ..column("Stage", Kind::Choice)
            },
            column("Each order", each),
            column("Spent", money()),
            column("Orders", Kind::Number { places: None }),
            column("Last order", Kind::Date { order: None }),
            column("Owner", Kind::Person),
        ],
        from: None,
    }
}

const COLUMNS: [&str; 6] = ["Name", "Stage", "Spent", "Orders", "Last order", "Owner"];

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn add(rows: &[&[&str]]) -> Op {
    Op::Add {
        table: 1,
        columns: words(&COLUMNS),
        rows: rows.iter().map(|row| words(row)).collect(),
        today: None,
        from: None,
    }
}

const ROWS: [&[&str]; 4] = [
    &[
        "Northside Dental",
        "Quiet",
        "$18,240",
        "152",
        "28/08/2026",
        "Ada",
    ],
    &[
        "Kaitaia Cafe",
        "Regular",
        "3,120.50",
        "41",
        "2026-12-21",
        "<@2>",
    ],
    &["Bay Bikes", "Lead"],
    &["Harbour Gym", "Quiet", "960", "8", "30/09/2026", "Grace"],
];

/// A host with table 1, four customers in it.
fn started() -> MockHost {
    let host = host();
    send(&host, ADA, customers());
    send(&host, ADA, add(&ROWS));
    host
}

fn cell(row: u64, column: &str, to: &str) -> PutRow {
    PutRow {
        row,
        cells: vec![Put {
            column: column.into(),
            to: to.into(),
            ..Put::default()
        }],
    }
}

fn write(rows: Vec<PutRow>) -> Op {
    Op::Write {
        table: 1,
        rows,
        since: None,
        today: None,
        from: None,
    }
}

fn take_back(changes: &[u64]) -> Op {
    Op::TakeBack {
        table: 1,
        changes: changes.to_vec(),
        from: None,
    }
}

fn table(host: &MockHost) -> Table {
    let Reply::Table(Some(table)) = ask(host, Query::Table { table: 1 }) else {
        panic!("no table 1")
    };
    table.read().unwrap()
}

fn picked(host: &MockHost, pick: Pick, columns: &[&str]) -> Found {
    let asked = Query::Rows {
        table: 1,
        view: None,
        pick: Some(pick),
        columns: Some(words(columns)),
        today: None,
        page: PageRequest::default(),
    };
    found_by(host, asked)
}

fn found_by(host: &MockHost, asked: Query) -> Found {
    let Reply::Rows(found) = ask(host, asked) else {
        panic!("no rows")
    };
    found.read().unwrap()
}

fn filter(column: &str, test: Test, values: &[&str]) -> Pick {
    Pick {
        filters: Some(vec![Filter {
            column: column.into(),
            test,
            values: Some(words(values)),
        }]),
        ..Pick::default()
    }
}

/// What stands in one column, row by row.
fn said(host: &MockHost, column: &str) -> Vec<String> {
    let found = picked(host, Pick::default(), &[column]);
    let rows = found.rows.into_iter();
    rows.map(|row| row.cells.concat()).collect()
}

#[test]
fn rows_are_read_as_people_type_them_and_a_formula_goes_by_its_row() {
    let host = started();
    assert_eq!(said(&host, "Spent"), ["18240", "3120.5", "", "960"]);
    assert_eq!(
        said(&host, "Each order"),
        ["120", "76.1097560976", "#DIV/0!", "120"]
    );
    assert_eq!(
        said(&host, "Last order"),
        ["2026-08-28", "2026-12-21", "", "2026-09-30"]
    );
    assert_eq!(said(&host, "Owner"), ["<@1>", "<@2>", "", "Grace"]);
    let table = table(&host);
    assert_eq!((table.rows, table.change, table.changed_by), (4, 2, ADA));
    let each = &table.columns[2].kind;
    let Kind::Calculates { formula, .. } = each else {
        panic!("{each:?}")
    };
    assert_eq!(formula, "{Spent} / {Orders}");
}

#[test]
fn what_a_column_cannot_take_stays_as_words_and_the_answer_names_it() {
    let host = started();
    let landed = send(
        &host,
        ADA,
        add(&[&["Old Mill", "Won", "ask", "3", "soon", "Nobody"]]),
    );
    assert_eq!((landed.made, landed.unread), (Some(5), 4));
    let named: Vec<&str> = (landed.unread_cells.iter())
        .map(|spot| spot.column.as_str())
        .collect();
    assert_eq!(named, ["Stage", "Spent", "Last order", "Owner"]);
    assert_eq!(said(&host, "Last order")[4], "soon");
    let unread = filter("Last order", Test::Unread, &[]);
    assert_eq!(picked(&host, unread, &["Name"]).found, Some(1));
}

#[test]
fn a_write_lands_whole_or_not_at_all_and_one_that_changes_nothing_is_no_change() {
    let host = started();
    let landed = send(&host, GRACE, write(vec![cell(1, "Stage", "regular")]));
    assert_eq!(landed.change, 3);
    assert_eq!(said(&host, "Stage")[0], "Regular");
    let again = send(&host, ADA, write(vec![cell(1, "Stage", "Regular")]));
    assert_eq!(again.change, 0);
    assert_eq!(table(&host).change, 3);
    let refused = refusal(
        &host,
        ADA,
        write(vec![cell(1, "Name", "Gone"), cell(99, "Name", "Gone")]),
    );
    assert!(refused.contains("no row 99"), "{refused}");
    assert_eq!(said(&host, "Name")[0], "Northside Dental");
    let refused = refusal(&host, ADA, write(vec![cell(1, "Each order", "5")]));
    assert!(refused.contains("{Spent} / {Orders}"), "{refused}");
    let refused = refusal(&host, ADA, write(vec![cell(1, "Phone", "5")]));
    assert!(refused.contains("it has Name, Stage"), "{refused}");
}

#[test]
fn a_cell_somebody_wrote_meanwhile_is_left_and_named() {
    let host = started();
    let read_at = table(&host).change;
    send(&host, GRACE, write(vec![cell(1, "Stage", "Lead")]));
    let late = Op::Write {
        table: 1,
        rows: vec![cell(1, "Stage", "Regular"), cell(1, "Orders", "153")],
        since: Some(read_at),
        today: None,
        from: None,
    };
    let landed = send(&host, ADA, late);
    assert_eq!(
        landed.kept_cells,
        [Spot {
            row: 1,
            column: "Stage".into(),
            text: "Lead".into()
        }]
    );
    assert_eq!(
        (
            said(&host, "Stage")[0].as_str(),
            said(&host, "Orders")[0].as_str()
        ),
        ("Lead", "153")
    );
}

#[test]
fn two_people_who_write_two_cells_of_a_row_both_stand_in_either_order() {
    let ada = || write(vec![cell(3, "Spent", "12")]);
    let grace = || write(vec![cell(3, "Orders", "4")]);
    for orders in [
        [(ADA, ada()), (GRACE, grace())],
        [(GRACE, grace()), (ADA, ada())],
    ] {
        let host = started();
        for (by, op) in orders {
            send(&host, by, op);
        }
        assert_eq!(said(&host, "Each order")[2], "3");
    }
}

#[test]
fn a_note_says_where_a_cell_is_from_and_goes_with_the_next_value() {
    let host = started();
    let found = PutRow {
        row: 1,
        cells: vec![Put {
            column: "Orders".into(),
            to: "160".into(),
            note: Some("From their page".into()),
            link: Some("https://northside.example/about".into()),
        }],
    };
    let not_found = PutRow {
        row: 3,
        cells: vec![Put {
            column: "Orders".into(),
            note: Some("Not found".into()),
            ..Put::default()
        }],
    };
    let asked = Op::Write {
        table: 1,
        rows: vec![found, not_found],
        since: None,
        today: None,
        from: Some(ASKED.into()),
    };
    send(&host, GRACE, asked);
    let cell_of = |row: u64| {
        let asked = Query::Cell {
            table: 1,
            row,
            column: "Orders".into(),
            today: None,
        };
        let Reply::Cell(Some(read)) = ask(&host, asked) else {
            panic!("no cell")
        };
        read.read().unwrap()
    };
    let read = cell_of(1);
    assert_eq!(
        (read.text.as_str(), read.was.as_deref()),
        ("160", Some("152"))
    );
    assert_eq!((read.by, read.from.as_deref()), (GRACE, Some(ASKED)));
    assert_eq!(
        read.note.unwrap().read().unwrap().link.as_deref(),
        Some("https://northside.example/about")
    );
    let missing = cell_of(3);
    assert_eq!(missing.text, "");
    assert_eq!(missing.note.unwrap().read().unwrap().text, "Not found");
    let looked_up_in_vain = picked(&host, filter("Orders", Test::NotFound, &[]), &["Orders"]);
    let spot = Spot {
        row: 3,
        column: "Orders".into(),
        text: "Not found".into(),
    };
    assert_eq!(looked_up_in_vain.rows[0].cells, [""]);
    assert_eq!(looked_up_in_vain.not_found, [spot]);
    let empty = picked(&host, filter("Orders", Test::Empty, &[]), &["Orders"]);
    assert_eq!(empty.found, Some(0));
    send(&host, ADA, write(vec![cell(1, "Orders", "161")]));
    let read = cell_of(1);
    assert_eq!((read.note, read.by), (None, ADA));
}

#[test]
fn rows_longer_than_their_columns_and_columns_that_calculate_are_refused_with_what_to_do() {
    let host = started();
    let long = Op::Add {
        table: 1,
        columns: words(&["Name"]),
        rows: vec![words(&["Old Mill"]), words(&["Old Mill", "Lead"])],
        today: None,
        from: None,
    };
    let refused = refusal(&host, ADA, long);
    assert!(refused.contains("row 2 of these has 2 cells"), "{refused}");
    let calculated = Op::Add {
        table: 1,
        columns: words(&["Each order"]),
        rows: vec![],
        today: None,
        from: None,
    };
    assert!(refusal(&host, ADA, calculated).contains("works itself out"));
}

#[test]
fn a_date_that_leans_on_today_is_read_by_the_day_of_whoever_writes_it_or_stays_as_words() {
    let host = started();
    let on = |today: Option<&str>, to: &str| Op::Write {
        table: 1,
        rows: vec![cell(1, "Last order", to)],
        since: None,
        today: today.map(str::to_owned),
        from: None,
    };
    send(&host, ADA, on(Some("2026-12-31"), "today"));
    assert_eq!(said(&host, "Last order")[0], "2026-12-31");
    let landed = send(&host, ADA, on(None, "28 Aug"));
    assert_eq!(landed.unread_cells[0].text, "28 Aug");
    assert_eq!(said(&host, "Last order")[0], "28 Aug");
    send(&host, ADA, on(Some("2026-12-31"), "28 Aug"));
    assert_eq!(said(&host, "Last order")[0], "2026-08-28");
    let refused = refusal(&host, ADA, on(Some("tomorrow"), "today"));
    assert!(refused.contains("such as 2026-12-31"), "{refused}");
}

#[test]
fn a_question_goes_by_the_day_it_is_for_whoever_asks() {
    let host = started();
    let found = |today: Option<&str>| {
        let asked = Query::Rows {
            table: 1,
            view: None,
            pick: Some(filter("Last order", Test::Is, &["today-10"])),
            columns: Some(words(&["Name"])),
            today: today.map(str::to_owned),
            page: PageRequest::default(),
        };
        found_by(&host, asked).found
    };
    assert_eq!(found(Some("2026-12-31")), Some(1));
    assert_eq!(found(None), Some(0));
}

#[test]
fn only_an_account_there_is_stands_as_a_person_and_a_filter_finds_them_by_name() {
    let host = started();
    let rows = vec![cell(1, "Owner", "<@99999>"), cell(3, "Owner", "12")];
    let landed = send(&host, ADA, write(rows));
    assert_eq!(landed.unread, 2);
    assert_eq!(said(&host, "Owner"), ["<@99999>", "<@2>", "12", "Grace"]);
    for by in ["grace hopper", "@Grace Hopper", "<@2>"] {
        let hers = picked(&host, filter("Owner", Test::Is, &[by]), &["Name"]);
        assert_eq!(hers.rows[0].cells, ["Kaitaia Cafe"], "{by}");
    }
}
