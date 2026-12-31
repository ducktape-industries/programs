//! What tables answers: rows by a pick, page by page, what they come to, what changed since, and the
//! history of a table and of a row.
use super::*;

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest::resume(after, limit)
}

fn sorted_by_spent(host: &MockHost, page: PageRequest) -> Found {
    let asked = Query::Rows {
        table: 1,
        view: None,
        pick: Some(Pick {
            sorts: Some(vec![Sort {
                column: "Spent".into(),
                down: Some(true),
            }]),
            ..Pick::default()
        }),
        columns: Some(words(&["Name"])),
        today: None,
        page,
    };
    found_by(host, asked)
}

#[test]
fn rows_come_sorted_a_page_at_a_time_with_how_many_there_are() {
    let host = started();
    let first = sorted_by_spent(&host, page(None, 3));
    let names = |found: &Found| -> Vec<u64> { found.rows.iter().map(|row| row.row).collect() };
    assert_eq!((names(&first), first.found), (vec![1, 2, 4], Some(4)));
    let rest = sorted_by_spent(&host, page(first.next, 3));
    assert_eq!((names(&rest), rest.next), (vec![3], None));
}

/// An agent that writes what it was asked to find, page by page, sees every row once.
#[test]
fn a_page_goes_on_after_the_last_row_whatever_was_written_meanwhile() {
    let host = started();
    let many = (0..7).map(|n| vec![format!("Customer {n}")]).collect();
    let many = Op::Add {
        table: 1,
        columns: words(&["Name"]),
        rows: many,
        today: None,
        from: None,
    };
    send(&host, ADA, many);
    for sorts in [None, Some("Name")] {
        let pick = Pick {
            sorts: sorts.map(|column| {
                vec![Sort {
                    column: column.into(),
                    down: None,
                }]
            }),
            ..filter("Orders", Test::Empty, &[])
        };
        let mut seen = Vec::new();
        let mut after = None;
        loop {
            let asked = Query::Rows {
                table: 1,
                view: None,
                pick: Some(pick.clone()),
                columns: Some(words(&["Name"])),
                today: None,
                page: page(after, 3),
            };
            let found = found_by(&host, asked);
            let rows: Vec<u64> = found.rows.iter().map(|row| row.row).collect();
            let written = rows.iter().map(|row| cell(*row, "Orders", "7")).collect();
            send(&host, GRACE, write(written));
            seen.extend(rows);
            match found.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, [3, 5, 6, 7, 8, 9, 10, 11], "{sorts:?}");
        let empty = seen.iter().map(|row| cell(*row, "Orders", "")).collect();
        send(&host, GRACE, write(empty));
    }
}

fn sums_of(host: &MockHost, asked: Query) -> Sums {
    let Reply::Sums(sums) = ask(host, asked) else {
        panic!("no sums")
    };
    sums.read().unwrap()
}

#[test]
fn many_groups_come_a_page_at_a_time_with_how_many_there_are() {
    let host = started();
    let asked = |after: Option<Vec<u8>>| Query::Sums {
        table: 1,
        view: None,
        pick: None,
        group: Some(Group {
            column: "Name".into(),
            every: None,
        }),
        sums: Vec::new(),
        today: None,
        page: page(after, 3),
    };
    let of = |sums: &Sums| -> Vec<String> {
        let groups = sums.groups.iter();
        groups.map(|group| group.is.clone()).collect()
    };
    let first = sums_of(&host, asked(None));
    assert_eq!(of(&first), ["Bay Bikes", "Harbour Gym", "Kaitaia Cafe"]);
    let rest = sums_of(&host, asked(first.next));
    assert_eq!(of(&rest), ["Northside Dental"]);
    assert_eq!((first.found, rest.found, rest.next), (4, 4, None));
}

#[test]
fn sums_answer_each_group_in_the_order_of_its_choices() {
    let host = started();
    let sums = |column: &str, every| {
        let asked = Query::Sums {
            table: 1,
            view: None,
            pick: None,
            group: Some(Group {
                column: column.into(),
                every,
            }),
            sums: vec![Sum {
                column: "Spent".into(),
                total: Total::Sum,
            }],
            today: None,
            page: PageRequest::default(),
        };
        let groups = sums_of(&host, asked).groups;
        groups
            .into_iter()
            .map(|tally| (tally.is, tally.rows, tally.sums.concat()))
            .collect::<Vec<_>>()
    };
    let line = |is: &str, rows, sum: &str| (is.to_owned(), rows, sum.to_owned());
    assert_eq!(
        sums("Stage", None),
        [
            line("Lead", 1, ""),
            line("Regular", 1, "$3,120.50"),
            line("Quiet", 2, "$19,200.00"),
        ]
    );
    assert_eq!(
        sums("Last order", Some(Every::Quarter)),
        [
            line("2026-Q3", 2, "$19,200.00"),
            line("2026-Q4", 1, "$3,120.50"),
            line("", 1, ""),
        ]
    );
}

#[test]
fn groups_stand_by_what_they_come_to_where_the_pick_sorts_by_it() {
    let host = started();
    let asked = |column: &str, down, after: Option<Vec<u8>>| Query::Sums {
        table: 1,
        view: None,
        pick: Some(Pick {
            sorts: Some(vec![Sort {
                column: column.into(),
                down: Some(down),
            }]),
            ..Pick::default()
        }),
        group: Some(Group {
            column: "Stage".into(),
            every: None,
        }),
        sums: vec![Sum {
            column: "Spent".into(),
            total: Total::Sum,
        }],
        today: None,
        page: page(after, 2),
    };
    let of = |sums: &Sums| -> Vec<String> {
        let groups = sums.groups.iter();
        groups.map(|group| group.is.clone()).collect()
    };
    let most = sums_of(&host, asked("Spent", true, None));
    assert_eq!(of(&most), ["Quiet", "Regular"]);
    let rest = sums_of(&host, asked("Spent", true, most.next));
    assert_eq!((of(&rest), rest.next), (vec!["Lead".to_owned()], None));
    let least = sums_of(&host, asked("Spent", false, None));
    assert_eq!(of(&least), ["Regular", "Quiet"]);
    let last_stage = sums_of(&host, asked("Stage", true, None));
    assert_eq!(of(&last_stage), ["Quiet", "Regular"]);
    let by_rows_alone = sums_of(&host, asked("Name", true, None));
    assert_eq!(of(&by_rows_alone), ["Lead", "Regular"]);
}

fn news(host: &MockHost, since: u64, page: PageRequest) -> News {
    let asked = Query::Since {
        table: 1,
        since,
        page,
    };
    let Reply::News(news) = ask(host, asked) else {
        panic!("no news")
    };
    news.read().unwrap()
}

#[test]
fn a_client_that_holds_the_table_reads_only_what_moved() {
    let host = started();
    send(&host, GRACE, write(vec![cell(1, "Stage", "Lead")]));
    send(
        &host,
        ADA,
        Op::Delete {
            table: 1,
            rows: vec![2],
            from: None,
        },
    );
    let moved = news(&host, 2, page(None, 100));
    let rows: Vec<(u64, bool)> = (moved.rows.iter())
        .map(|(row, stands)| (*row, stands.is_some()))
        .collect();
    assert_eq!(rows, [(1, true), (2, false)]);
    assert_eq!(moved.by, [(3, GRACE), (4, ADA)]);
    assert_eq!((moved.through, moved.next), (4, None));
    let nothing = news(&host, 4, page(None, 100));
    assert_eq!((nothing.rows.len(), nothing.through), (0, 4));
}

#[test]
fn news_goes_on_inside_a_large_change_and_misses_no_row() {
    let host = started();
    let many: Vec<Vec<String>> = (0..25).map(|n| vec![format!("Customer {n}")]).collect();
    let many = Op::Add {
        table: 1,
        columns: words(&["Name"]),
        rows: many,
        today: None,
        from: None,
    };
    send(&host, ADA, many);
    send(
        &host,
        ADA,
        write((1..=12).map(|row| cell(row, "Orders", "7")).collect()),
    );
    let mut rows = std::collections::BTreeSet::new();
    let mut after = None;
    let through = loop {
        let some = news(&host, 1, page(after, 10));
        assert!(some.rows.len() <= 10);
        rows.extend(some.rows.iter().map(|(row, _)| *row));
        match some.next {
            Some(next) => after = Some(next),
            None => break some.through,
        }
    };
    assert_eq!(rows, (1..=29).collect());
    assert_eq!(through, 4);
}

#[test]
fn a_row_written_again_and_again_fills_a_page_too() {
    let host = started();
    for n in 0..12 {
        send(&host, ADA, write(vec![cell(1, "Orders", &n.to_string())]));
    }
    let first = news(&host, 2, page(None, 5));
    assert!(first.by.len() <= 5, "{:?}", first.by);
    let mut after = first.next;
    let mut through = first.through;
    let mut pages = 1;
    while after.is_some() {
        let some = news(&host, 2, page(after, 5));
        (after, through) = (some.next, some.through);
        pages += 1;
    }
    assert_eq!(through, 14);
    assert!(pages > 2);
}

#[test]
fn history_says_who_did_what_and_for_whom() {
    let host = started();
    let asked = Op::Write {
        table: 1,
        rows: vec![cell(1, "Stage", "Lead")],
        since: None,
        today: None,
        from: Some(ASKED.into()),
    };
    send(&host, GRACE, asked);
    send(&host, ADA, write(vec![cell(1, "Stage", "Regular")]));
    let changes = |asked: Option<&str>| {
        let asked = Query::Changes {
            table: 1,
            asked: asked.map(str::to_owned),
            page: PageRequest::default(),
        };
        let Reply::Changes(page) = ask(&host, asked) else {
            panic!("no changes")
        };
        let read = page.items.iter().filter_map(|change| change.read());
        read.map(|change| (change.change, change.by))
            .collect::<Vec<_>>()
    };
    assert_eq!(changes(None), [(4, ADA), (3, GRACE), (2, ADA), (1, ADA)]);
    assert_eq!(changes(Some(ASKED)), [(3, GRACE)]);
    let of_row = Query::RowChanges {
        table: 1,
        row: 1,
        page: PageRequest::default(),
    };
    let Reply::RowChanges(page) = ask(&host, of_row) else {
        panic!("no changes")
    };
    let read: Vec<RowChange> = page.items.iter().filter_map(|one| one.read()).collect();
    let was: Vec<&Vec<(u32, String)>> = read.iter().map(|one| &one.was).collect();
    assert_eq!(
        was,
        [
            &vec![(2, "Lead".into())],
            &vec![(2, "Quiet".into())],
            &vec![]
        ]
    );
    assert_eq!(read[2].change.read().unwrap().change, 2);
}

#[test]
fn a_whole_row_answers_each_cell_under_its_columns_name() {
    let host = started();
    let row_of = |row: u64| Query::Row {
        table: 1,
        row,
        today: None,
    };
    let Reply::Row(Some(row)) = ask(&host, row_of(1)) else {
        panic!("no row")
    };
    let row = row.read().unwrap();
    assert_eq!((row.name.as_str(), row.made_by), ("Northside Dental", ADA));
    assert_eq!(row.cells[1], ("Stage".into(), "Quiet".into()));
    assert_eq!(row.cells[2], ("Each order".into(), "120".into()));
    assert!(matches!(ask(&host, row_of(99)), Reply::Row(None)));
}

#[test]
fn a_screen_is_answered_people_by_name_and_amounts_as_the_table_shows_them() {
    let host = started();
    let shown = Query::RowsShown {
        table: 1,
        view: None,
        pick: None,
        columns: Some(words(&["Spent", "Owner", "Last order"])),
        today: None,
        page: PageRequest::default(),
    };
    let rows = found_by(&host, shown).rows;
    assert_eq!(rows[0].cells, ["$18,240.00", "Ada", "2026-08-28"]);
    assert_eq!(rows[1].cells, ["$3,120.50", "Grace Hopper", "2026-12-21"]);
    assert_eq!(rows[2].cells, ["", "", ""]);
    let by_owner = Query::Sums {
        table: 1,
        view: None,
        pick: Some(filter("Owner", Test::Is, &["Ada"])),
        group: Some(Group {
            column: "Owner".into(),
            every: None,
        }),
        sums: vec![Sum {
            column: "Spent".into(),
            total: Total::Sum,
        }],
        today: None,
        page: PageRequest::default(),
    };
    let hers = sums_of(&host, by_owner).groups[0].clone();
    assert_eq!((hers.is.as_str(), hers.said.0.as_str()), ("<@1>", "Ada"));
    assert_eq!(hers.account.0, Some(ADA));
    let by_spent = Query::Sums {
        table: 1,
        view: None,
        pick: Some(filter("Owner", Test::Is, &["Ada"])),
        group: Some(Group {
            column: "Spent".into(),
            every: None,
        }),
        sums: Vec::new(),
        today: None,
        page: PageRequest::default(),
    };
    let amount = sums_of(&host, by_spent).groups[0].clone();
    assert_eq!(
        (amount.is.as_str(), amount.said.0.as_str()),
        ("18240", "$18,240.00")
    );
    assert_eq!(
        (hers.sums, hers.figures.0),
        (words(&["$18,240.00"]), words(&["18240"]))
    );
}
