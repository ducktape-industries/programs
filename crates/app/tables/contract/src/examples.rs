//! One of each op and query, over table 7, a list of customers.
use store::found::{LinksFound, LinksInside};
use store::labels::LinkPreviews;
use store::things::{LinkThings, LinksListed};

use crate::*;

fn asked() -> Option<String> {
    Some("duck://example-0a1b2c3d/@ducktape-industries/chat/general/41".into())
}

fn named(name: &str, kind: Kind) -> NewColumn {
    NewColumn {
        name: name.into(),
        kind: Some(kind),
        ..NewColumn::default()
    }
}

fn money() -> Kind {
    Kind::Money {
        currency: "NZD".into(),
    }
}

fn quiet() -> Pick {
    Pick {
        filters: Some(vec![Filter {
            column: "Stage".into(),
            test: Test::Is,
            values: Some(vec!["Quiet".into()]),
        }]),
        sorts: Some(vec![Sort {
            column: "Spent".into(),
            down: Some(true),
        }]),
        ..Pick::default()
    }
}

pub fn create() -> Op {
    let each = Kind::Calculates {
        formula: "{Spent} / {Orders}".into(),
        shown: Some(Shown::Money {
            currency: "NZD".into(),
        }),
    };
    Op::Create {
        name: "Customers".into(),
        columns: vec![
            named("Name", Kind::Text),
            NewColumn {
                choices: Some(vec!["Lead".into(), "Regular".into(), "Quiet".into()]),
                ..named("Stage", Kind::Choice)
            },
            NewColumn {
                total: Some(Total::Sum),
                ..named("Spent", money())
            },
            named("Orders", Kind::Number { places: Some(0) }),
            named("Last order", Kind::Date { order: None }),
            named("Each order", each),
        ],
        from: asked(),
    }
}

pub fn rename() -> Op {
    Op::Rename {
        table: 7,
        name: "Customers in Auckland".into(),
        from: None,
    }
}

pub fn remove() -> Op {
    Op::Remove {
        table: 7,
        from: None,
    }
}

pub fn add_column() -> Op {
    Op::AddColumn {
        table: 7,
        column: named("Phone", Kind::Text),
        before: Some("Spent".into()),
        from: asked(),
    }
}

pub fn edit_column() -> Op {
    Op::EditColumn {
        table: 7,
        column: "Stage".into(),
        edit: ColumnEdit::NameChoice {
            choice: "Quiet".into(),
            name: "Asleep".into(),
        },
        from: None,
    }
}

pub fn remove_column() -> Op {
    Op::RemoveColumn {
        table: 7,
        column: "Phone".into(),
        from: None,
    }
}

pub fn add() -> Op {
    let row = |cells: [&str; 5]| cells.map(str::to_owned).to_vec();
    Op::Add {
        table: 7,
        columns: row(["Name", "Stage", "Spent", "Orders", "Last order"]),
        rows: vec![
            row(["Northside Dental", "Quiet", "18240", "152", "2026-08-28"]),
            row(["Bay Bikes", "Lead", "", "", ""]),
        ],
        today: None,
        from: asked(),
    }
}

pub fn write() -> Op {
    Op::Write {
        table: 7,
        rows: vec![
            PutRow {
                row: 12,
                cells: vec![
                    Put {
                        column: "Phone".into(),
                        to: "09 551 0161".into(),
                        note: Some("From their contact page".into()),
                        link: Some("https://northside.example/contact".into()),
                    },
                    Put {
                        column: "Stage".into(),
                        to: "Regular".into(),
                        ..Put::default()
                    },
                ],
            },
            PutRow {
                row: 13,
                cells: vec![Put {
                    column: "Phone".into(),
                    note: Some("Not found".into()),
                    ..Put::default()
                }],
            },
        ],
        since: Some(341),
        today: None,
        from: asked(),
    }
}

pub fn delete() -> Op {
    Op::Delete {
        table: 7,
        rows: vec![12, 13],
        from: None,
    }
}

pub fn take_back() -> Op {
    Op::TakeBack {
        table: 7,
        changes: vec![340, 341],
        from: None,
    }
}

pub fn save_view() -> Op {
    Op::SaveView {
        table: 7,
        view: None,
        name: "Quiet, largest first".into(),
        pick: Some(quiet()),
        group: Some(Group {
            column: "Last order".into(),
            every: Some(Every::Month),
        }),
        columns: Some(vec!["Name".into(), "Spent".into(), "Last order".into()]),
        drawn: None,
        from: None,
    }
}

pub fn remove_view() -> Op {
    Op::RemoveView {
        table: 7,
        view: 3,
        from: None,
    }
}

/// Two figures, a bar for each stage and the first of the quiet ones, of table 7.
pub const MONDAY: &str = include_str!("monday.json");

pub fn save_screen() -> Op {
    Op::SaveScreen {
        table: 7,
        view: None,
        name: "Monday".into(),
        screen: MONDAY.into(),
        from: asked(),
    }
}

/// One to five, drawn as so many dots.
pub fn make_kind() -> Op {
    let offer = |value: &str, says: &str| Offered {
        value: value.into(),
        says: Some(says.into()),
    };
    Op::MakeKind {
        name: "Roast".into(),
        icon: Some("coffee".into()),
        kind: Kind::Number { places: None },
        takes: Some("AND({value} >= 1, {value} <= 5, {value} = INT({value}))".into()),
        shows: Some("REPT(\"\u{25cf}\", {value}) & REPT(\"\u{25cb}\", 5 - {value})".into()),
        opens: None,
        offers: Some(vec![
            offer("1", "Light"),
            offer("2", "Medium light"),
            offer("3", "Medium"),
            offer("4", "Medium dark"),
            offer("5", "Dark"),
        ]),
        whom: Some(18),
        from: asked(),
    }
}

pub fn offer_kind() -> Op {
    Op::OfferKind {
        kind: 3,
        offered: false,
    }
}

pub fn prepare_live() -> Op {
    Op::PrepareLive { table: 7 }
}

pub fn kinds() -> Query {
    Query::Kinds {
        offered: None,
        page: PageRequest::default(),
    }
}

pub fn screen() -> Query {
    Query::Screen { table: 7, view: 4 }
}

pub fn tables() -> Query {
    Query::Tables {
        removed: None,
        page: PageRequest::default(),
    }
}

pub fn table() -> Query {
    Query::Table { table: 7 }
}

pub fn rows() -> Query {
    Query::Rows {
        table: 7,
        view: None,
        pick: Some(quiet()),
        columns: Some(vec!["Name".into(), "Spent".into(), "Phone".into()]),
        today: None,
        page: PageRequest::default(),
    }
}

pub fn rows_shown() -> Query {
    Query::RowsShown {
        table: 7,
        view: Some(3),
        pick: None,
        columns: Some(vec!["Name".into(), "Spent".into(), "Rep".into()]),
        today: None,
        page: PageRequest::default(),
    }
}

pub fn sums() -> Query {
    let sum = |column: &str, total| Sum {
        column: column.into(),
        total,
    };
    Query::Sums {
        table: 7,
        view: None,
        pick: None,
        group: Some(Group {
            column: "Stage".into(),
            every: None,
        }),
        sums: vec![sum("Spent", Total::Sum), sum("Last order", Total::Highest)],
        today: None,
        page: PageRequest::default(),
    }
}

pub fn row() -> Query {
    Query::Row {
        table: 7,
        row: 12,
        today: None,
    }
}

pub fn cell() -> Query {
    Query::Cell {
        table: 7,
        row: 12,
        column: "Phone".into(),
        today: None,
    }
}

pub fn changes() -> Query {
    Query::Changes {
        table: 7,
        asked: asked(),
        page: PageRequest::default(),
    }
}

pub fn row_changes() -> Query {
    Query::RowChanges {
        table: 7,
        row: 12,
        page: PageRequest::default(),
    }
}

pub fn whole() -> Query {
    Query::Whole {
        table: 7,
        page: PageRequest::first(2000),
    }
}

pub fn since() -> Query {
    Query::Since {
        table: 7,
        since: 341,
        page: PageRequest::first(2000),
    }
}

pub fn link_previews() -> Query {
    let path = |parts: &[&str]| parts.iter().map(|part| (*part).to_owned()).collect();
    Query::LinkPreviews(LinkPreviews {
        paths: vec![path(&["7"]), path(&["7", "row", "12"])],
        page: PageRequest::default(),
    })
}

pub fn link_things() -> Query {
    Query::LinkThings(LinkThings {
        paths: vec![vec!["7".into()]],
        page: PageRequest::default(),
    })
}

pub fn links_listed() -> Query {
    Query::LinksListed(LinksListed::default())
}

pub fn links_found() -> Query {
    Query::LinksFound(LinksFound {
        text: "customers".into(),
        page: PageRequest::default(),
    })
}

pub fn links_inside() -> Query {
    Query::LinksInside(LinksInside {
        texts: vec!["Northside".into()],
        limit: 5,
    })
}
