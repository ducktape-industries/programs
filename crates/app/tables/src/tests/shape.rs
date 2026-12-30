//! Columns, choices and saved views, and what stands through a change of them.
use super::*;

fn edit(column: &str, edit: ColumnEdit) -> Op {
    Op::EditColumn {
        table: 1,
        column: column.into(),
        edit,
        from: None,
    }
}

fn quiet() -> Op {
    Op::SaveView {
        table: 1,
        view: None,
        name: "Quiet".into(),
        pick: Some(Pick {
            filters: Some(vec![Filter {
                column: "stage".into(),
                test: Test::Is,
                values: Some(words(&["Quiet"])),
            }]),
            formula: Some("Spent > 1000".into()),
            ..Pick::default()
        }),
        group: None,
        columns: Some(words(&["Name", "Spent"])),
        drawn: None,
        from: None,
    }
}

fn in_view(host: &MockHost, view: u64) -> Vec<u64> {
    let asked = Query::Rows {
        table: 1,
        view: Some(view),
        pick: None,
        columns: None,
        today: None,
        page: PageRequest::default(),
    };
    let found = found_by(host, asked);
    found.rows.into_iter().map(|row| row.row).collect()
}

#[test]
fn a_new_name_breaks_no_formula_no_view_and_no_older_name_of_a_choice() {
    let host = started();
    let view = send(&host, ADA, quiet()).made.unwrap();
    assert_eq!(in_view(&host, view), [1]);
    send(&host, ADA, edit("Spent", ColumnEdit::Name("Paid".into())));
    let asleep = ColumnEdit::NameChoice {
        choice: "Quiet".into(),
        name: "Asleep".into(),
    };
    send(&host, ADA, edit("Stage", asleep));
    assert_eq!(said(&host, "Stage")[0], "Asleep");
    assert_eq!(in_view(&host, view), [1]);
    assert_eq!(said(&host, "Each order")[0], "120");
    let saved = &table(&host).views[0];
    assert_eq!(saved.pick.formula.as_deref(), Some("{Paid} > 1000"));
    assert_eq!(saved.columns, ["Name", "Paid"]);
    send(&host, ADA, write(vec![cell(3, "Stage", "quiet")]));
    assert_eq!(said(&host, "Stage")[2], "Asleep");
}

#[test]
fn a_column_that_takes_something_else_loses_nothing_there_and_back() {
    let host = started();
    let to = |kind: Kind, choices: Option<Vec<String>>| ColumnEdit::Kind { kind, choices };
    let landed = send(&host, ADA, edit("Stage", to(Kind::Text, None)));
    assert_eq!(landed.change, 3);
    assert_eq!(said(&host, "Stage"), ["Quiet", "Regular", "Lead", "Quiet"]);
    send(&host, ADA, write(vec![cell(3, "Stage", "Won")]));
    let choices = Some(words(&["Won"]));
    send(&host, ADA, edit("Stage", to(Kind::Choice, choices)));
    assert_eq!(said(&host, "Stage"), ["Quiet", "Regular", "Won", "Quiet"]);
    let choices = &table(&host).columns[1].choices;
    assert_eq!(choices.last().unwrap().choice, 4);
}

#[test]
fn a_removed_column_still_feeds_its_formula_and_comes_back_where_it_stood() {
    let host = started();
    let gone = send(
        &host,
        ADA,
        Op::RemoveColumn {
            table: 1,
            column: "Orders".into(),
            from: None,
        },
    );
    assert_eq!(said(&host, "Each order")[0], "120");
    assert!(refusal(&host, ADA, write(vec![cell(1, "Orders", "1")])).contains("no column Orders"));
    let by_number = [
        write(vec![cell(1, "#5", "1")]),
        edit("#5", ColumnEdit::Before(Some("Name".into()))),
        edit("Name", ColumnEdit::Before(Some("#5".into()))),
    ];
    for op in by_number {
        let refused = refusal(&host, ADA, op);
        assert!(refused.contains("was removed, called Orders"), "{refused}");
    }
    let taken = Op::AddColumn {
        table: 1,
        column: column("Orders", Kind::Text),
        before: Some("Name".into()),
        from: None,
    };
    assert_eq!(send(&host, GRACE, taken).made, Some(8));
    send(&host, ADA, take_back(&[gone.change]));
    let names: Vec<String> = (table(&host).columns.into_iter())
        .map(|column| column.name)
        .collect();
    let stand = [
        "Orders",
        "Name",
        "Stage",
        "Each order",
        "Orders 2",
        "Spent",
        "Last order",
        "Owner",
    ];
    assert_eq!(names, stand);
    assert_eq!(said(&host, "Orders 2")[0], "152");
}

#[test]
fn columns_move_and_a_move_is_taken_back() {
    let host = started();
    let names = |host: &MockHost| -> Vec<String> {
        let columns = table(host).columns.into_iter();
        columns.map(|column| column.name).take(3).collect()
    };
    let moved = edit("Spent", ColumnEdit::Before(Some("Stage".into())));
    let landed = send(&host, ADA, moved.clone());
    assert_eq!(names(&host), ["Name", "Spent", "Stage"]);
    assert_eq!(send(&host, ADA, moved).change, 0);
    send(&host, ADA, take_back(&[landed.change]));
    assert_eq!(names(&host), ["Name", "Stage", "Each order"]);
    send(&host, ADA, edit("Name", ColumnEdit::Before(None)));
    assert_eq!(table(&host).columns.last().unwrap().name, "Name");
}

#[test]
fn taking_a_new_name_back_leaves_the_width_somebody_drew_since() {
    let host = started();
    let named = send(&host, ADA, edit("Name", ColumnEdit::Name("Who".into())));
    send(&host, GRACE, edit("Who", ColumnEdit::Width(Some(240))));
    send(&host, ADA, take_back(&[named.change]));
    let first = &table(&host).columns[0];
    assert_eq!((first.name.as_str(), first.width), ("Name", Some(240)));
}

#[test]
fn a_view_is_saved_over_removed_and_brought_back() {
    let host = started();
    let view = send(&host, ADA, quiet()).made.unwrap();
    let Op::SaveView { pick, .. } = quiet() else {
        panic!()
    };
    let over = Op::SaveView {
        table: 1,
        view: Some(view),
        name: "All that are quiet".into(),
        pick: Some(Pick {
            formula: None,
            ..pick.unwrap()
        }),
        group: None,
        columns: None,
        drawn: None,
        from: None,
    };
    send(&host, GRACE, over);
    assert_eq!(in_view(&host, view), [1, 4]);
    assert_eq!(table(&host).views[0].by, ADA);
    let removed = send(
        &host,
        ADA,
        Op::RemoveView {
            table: 1,
            view,
            from: None,
        },
    );
    assert!(table(&host).views.is_empty());
    send(&host, ADA, take_back(&[removed.change]));
    assert_eq!(table(&host).views[0].name, "All that are quiet");
}

#[test]
fn what_would_make_a_name_mean_two_things_or_a_formula_mean_nothing_is_refused() {
    let host = started();
    let twice = Op::AddColumn {
        table: 1,
        column: column("spent", Kind::Text),
        before: None,
        from: None,
    };
    assert!(refusal(&host, ADA, twice).contains("has a column spent already"));
    let lost = Kind::Calculates {
        formula: "{Spend} * 2".into(),
        shown: None,
    };
    let lost = Op::AddColumn {
        table: 1,
        column: column("Twice", lost),
        before: None,
        from: None,
    };
    let refused = refusal(&host, ADA, lost);
    assert!(refused.contains("there is no column Spend"), "{refused}");
    let money = Kind::Money {
        currency: "dollars".into(),
    };
    let money = ColumnEdit::Kind {
        kind: money,
        choices: None,
    };
    assert!(refusal(&host, ADA, edit("Orders", money)).contains("three letters"));
    assert_eq!(table(&host).change, 2);
}

#[test]
fn a_saved_view_keeps_people_by_their_account() {
    let host = started();
    let hers = Op::SaveView {
        table: 1,
        view: None,
        name: "Hers".into(),
        pick: Some(filter("Owner", Test::Is, &["Grace Hopper", "Nobody"])),
        group: None,
        columns: None,
        drawn: None,
        from: None,
    };
    let view = send(&host, ADA, hers).made.unwrap();
    assert_eq!(in_view(&host, view), [2]);
    let filters = table(&host).views[0].pick.filters.clone().unwrap();
    assert_eq!(filters[0].values.as_ref().unwrap(), &["<@2>", "Nobody"]);
}
