//! The tables view over the tables program itself: what a person does goes as the ops it should, and
//! what anybody else does shows.
use identity_role::mock::{HostIdentity as _, Roster, found};
use identity_role::{Kind as Whose, Known, Profile, Query as Who, Reply as Told};
use program::{Env, MockHost, Program as _};
use tables::Tables as Program;
use tables_contract::{ColumnEdit, Contract, Kind, NewColumn, Put, PutRow, Query, Reply};
use view::host::Error;
use view::methods::{ChainHeads, Head, HostNavigate, HostRoute, HostSession, Navigation, Session};
use view::prelude::{Query as Asked, Submit};
use view::testing::{TestAppContext, applied, refused};

use super::*;

mod across;
mod against;
mod asked;
mod beside;
mod brought;
mod calls;
mod cells;
mod desk;
mod here;
mod lights;
mod made;
mod pasted;
mod screens;
mod small;
mod tabs;
mod ways;

const ADA: u64 = 21;
const BO: u64 = 30;
/// 30 December 2026, 10:00.
const NOW: u64 = 1_798_624_800_000;
const ASKED: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/general/41";

/// The tables program as the node every screen asks.
#[derive(Clone)]
struct Net(MockHost);

fn people() -> Vec<Profile> {
    let people = [(ADA, "Ada"), (BO, "Bo Rangi")].map(|(number, name)| Profile {
        number,
        name: name.into(),
        kind: Whose::User,
    });
    people.to_vec()
}

fn who(asked: &Who) -> Told {
    let known: Vec<Known> = people().into_iter().map(Known::from).collect();
    found(&known, asked).unwrap_or_else(|| panic!("the view asks identity {asked:?}"))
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
        currency: "NZD".into(),
    };
    Op::Create {
        name: "Customers".into(),
        columns: vec![
            column("Name", Kind::Text),
            NewColumn {
                choices: Some(vec!["Lead".into(), "Regular".into(), "Quiet".into()]),
                ..column("Stage", Kind::Choice)
            },
            NewColumn {
                total: Some(tables_contract::Total::Sum),
                ..column("Spent", money())
            },
            column("Orders", Kind::Number { places: None }),
            column("Last order", Kind::Date { order: None }),
            column("Owner", Kind::Person),
            column("Paid", Kind::YesNo),
        ],
        from: None,
    }
}

const ROWS: [[&str; 7]; 4] = [
    [
        "Northside Dental",
        "Quiet",
        "18240",
        "152",
        "28/08/2026",
        "<@21>",
        "yes",
    ],
    [
        "Kaitaia Cafe",
        "Regular",
        "3120.50",
        "41",
        "2026-12-21",
        "<@30>",
        "no",
    ],
    ["Bay Bikes", "Lead", "", "", "", "", ""],
    [
        "Harbour Gym",
        "Quiet",
        "960",
        "8",
        "30/09/2026",
        "<@30>",
        "",
    ],
];

impl Net {
    fn empty() -> Self {
        let host = MockHost::default();
        host.identity(Roster::from(people()));
        Net(host)
    }

    /// Table 1, four customers in it.
    fn started() -> Self {
        let net = Self::empty();
        net.does(ADA, customers());
        let rows = ROWS.map(|row| row.map(str::to_owned).to_vec());
        let numbers = 1..=ROWS[0].len();
        net.does(
            ADA,
            Op::Add {
                table: 1,
                columns: numbers.map(|column| format!("#{column}")).collect(),
                rows: rows.to_vec(),
                today: None,
                from: None,
            },
        );
        net
    }

    fn env() -> Env {
        Env {
            time: NOW,
            ..MockHost::env(PROGRAM)
        }
    }

    fn send(&self, by: u64, op: Op) -> Result<Vec<u8>, Error> {
        let env = Self::env().signed(by.to_le_bytes().to_vec(), Some(by));
        self.0
            .attempt(|| Program::execute(&self.0.exec(env), op).map(|_| ()))?;
        Ok(self.0.take_output())
    }

    fn does(&self, by: u64, op: Op) {
        self.send(by, op).expect("the op lands");
    }

    fn ask(&self, query: Query) -> Result<Reply, Error> {
        Program::query(&self.0.query(Self::env()), query)
    }

    fn table(&self, table: u64) -> tables_contract::Table {
        let Ok(Reply::Table(Some(table))) = self.ask(Query::Table { table }) else {
            panic!("no table {table}")
        };
        table.read().expect("a table reads")
    }

    /// What stands in some columns of table 1, row by row.
    fn says(&self, columns: &[&str]) -> Vec<String> {
        self.says_of(1, columns)
    }

    fn says_of(&self, table: u64, columns: &[&str]) -> Vec<String> {
        let asked = Query::Rows {
            table,
            view: None,
            pick: None,
            columns: Some(columns.iter().map(|name| (*name).to_owned()).collect()),
            today: None,
            page: tables_contract::PageRequest::default(),
        };
        let Ok(Reply::Rows(found)) = self.ask(asked) else {
            panic!("no rows")
        };
        let found = found.read().expect("the rows read");
        let rows = found.rows.into_iter();
        rows.map(|row| row.cells.join(" | ")).collect()
    }
}

fn puts(row: u64, column: u32, to: &str) -> PutRow {
    PutRow {
        row,
        cells: vec![Put {
            column: format!("#{column}"),
            to: to.into(),
            ..Put::default()
        }],
    }
}

fn write(row: u64, column: u32, to: &str) -> Op {
    Op::Write {
        table: 1,
        rows: vec![puts(row, column, to)],
        since: None,
        today: Some("2026-12-30".into()),
        from: None,
    }
}

fn handled(net: &Net) -> TestAppContext {
    let cx = TestAppContext::new();
    let host = cx.host();
    let of = net.clone();
    host.handle::<Asked<Contract>>(move |asked| of.ask(asked));
    let of = net.clone();
    host.handle::<Submit<Contract>>(move |op| {
        Ok(match of.send(ADA, op) {
            Ok(output) => applied(output),
            Err(why) => refused(&why.code, &why.message),
        })
    });
    host.handle::<Asked<identity_role::Contract>>(|asked| Ok(who(&asked)));
    host.fills(MESSAGING, Some("talks"));
    cx
}

fn seated(cx: &mut TestAppContext, account: Option<u64>, route: &str) {
    cx.open::<Tables>();
    seat(cx, account, route);
}

/// Presses the line of the menu that is open that says `label`.
#[track_caller]
fn picks(cx: &mut TestAppContext, label: &str) {
    let says_it = |id: &String| {
        let node = cx.find(id);
        node.is_some_and(|node| format!("{node:?}").contains(&format!("\"{label}\"")))
    };
    let line = (0..40).map(|at| format!("tables-menu-{at}")).find(says_it);
    let line = line.unwrap_or_else(|| panic!("no {label:?} in {:?}", cx.texts()));
    press(cx, &line);
}

fn seat(cx: &mut TestAppContext, account: Option<u64>, route: &str) {
    cx.host().stream::<HostSession>().send(Session {
        account,
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW,
        ..Head::default()
    });
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
}

fn opened(net: &Net, route: &str) -> TestAppContext {
    let mut cx = handled(net);
    seated(&mut cx, Some(ADA), route);
    cx
}

/// A block came, and the node answers again what moved.
fn settled(cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
}

/// A press, after which the app says where the control lies whose menu waits to hear it.
fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
    let control = "tables-menu-control";
    if cx.find(control).is_some() {
        cx.simulate_bounds(control, (300., 40.), (90., 28.));
        cx.run_until_parked();
    }
}

fn types(cx: &mut TestAppContext, field: &str, words: &str) {
    cx.simulate_input(field, words);
    cx.run_until_parked();
}

/// Types into the search, whose field a press on its icon opens.
fn looks_for(cx: &mut TestAppContext, words: &str) {
    if cx.find("table-search").is_none() {
        press(cx, "table-search-open");
    }
    types(cx, "table-search", words);
}

fn enters(cx: &mut TestAppContext, field: &str) {
    cx.simulate_submit(field);
    cx.run_until_parked();
}

fn key(cx: &mut TestAppContext, field: &str, keystroke: &str) {
    cx.simulate_field_key(field, keystroke);
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Contract>>()
}

#[track_caller]
fn is_at(cx: &TestAppContext, place: &str) {
    let steps = cx.host().requests::<HostNavigate>();
    let last = steps.last();
    assert!(
        matches!(last, Some(Navigation::Visit(at) | Navigation::Replace(at)) if at == place.as_bytes()),
        "{place} is not where {steps:?} leads"
    );
}

fn shows(cx: &TestAppContext, said: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(said))
}

#[track_caller]
fn says(cx: &TestAppContext, said: &str) {
    assert!(shows(cx, said), "{said:?} is not among {:?}", cx.texts());
}

#[track_caller]
fn says_no(cx: &TestAppContext, said: &str) {
    assert!(!shows(cx, said), "{said:?} is among {:?}", cx.texts());
}

/// What is read out of an element, where the screen says it in parts.
#[track_caller]
fn reads_out(cx: &TestAppContext, key: &str, said: &str) {
    let element = format!("{:?}", cx.node(key));
    assert!(
        element.contains(said),
        "{said:?} is not said of {key}: {element}"
    );
}

fn has_the_keyboard(cx: &TestAppContext) -> Option<String> {
    let focused = cx.focused().and_then(|node| node.key());
    focused.map(str::to_owned)
}

/// The names of the customers from the top, as the list has them.
fn names(cx: &TestAppContext) -> Vec<String> {
    let of = |row: &[&str; 7]| row[0].to_owned();
    let names: Vec<String> = ROWS.iter().map(of).collect();
    let texts = cx.texts().into_iter();
    texts.filter(|text| names.contains(text)).collect()
}

#[test]
fn a_route_names_the_page_it_opens() {
    for route in [
        Route::List,
        Route::Table(7),
        Route::View(7, 3),
        Route::Row(7, 12),
    ] {
        assert_eq!(route_of(&route.place()), Some(route));
    }
    assert_eq!(route_of("customers"), None);
}

#[test]
fn the_list_says_how_large_a_table_is_and_who_changed_it_last() {
    let net = Net::started();
    net.does(BO, write(2, 1, "Kaitaia Kitchen"));
    let mut cx = opened(&net, "");
    says(&cx, "Customers");
    says(&cx, "Bo Rangi");
    reads_out(&cx, "table-1", "4 rows, changed by Bo Rangi");
    press(&mut cx, "table-1");
    is_at(&cx, "1");
    says(&cx, "Northside Dental");
}

#[test]
fn a_table_that_was_removed_stands_under_the_list_and_is_taken_back_there() {
    let net = Net::started();
    let table = 1;
    net.does(BO, Op::Remove { table, from: None });
    let mut cx = opened(&net, "");
    says(&cx, say!(no_tables));
    says_no(&cx, "Customers");
    press(&mut cx, "tables-removed");
    says(&cx, "Customers");
    says(&cx, "4 rows, removed by Bo Rangi");
    press(&mut cx, "tables-back-1");
    settled(&mut cx);
    reads_out(&cx, "table-1", "4 rows, changed by Ada");
    assert!(cx.find("tables-removed").is_none(), "none is removed now");
    press(&mut cx, "table-1");
    says(&cx, "Northside Dental");
}

#[test]
fn making_or_restoring_a_table_marks_only_that_button() {
    for clicked in ["tables-new", "tables-back-1"] {
        let net = Net::started();
        net.does(
            BO,
            Op::Remove {
                table: 1,
                from: None,
            },
        );
        let mut cx = opened(&net, "");
        press(&mut cx, "tables-removed");
        cx.host().never::<Submit<Contract>>();
        press(&mut cx, clicked);
        for button in ["tables-new", "tables-back-1"] {
            assert_eq!(cx.interactivity(button).aria.busy, clicked == button);
        }
    }
}

#[test]
fn a_network_without_tables_says_how_to_begin_one() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    says(&cx, say!(no_tables));
    press(&mut cx, say!(new_table));
    let made = matches!(&sent(&cx)[..], [Op::Create { columns, .. }] if columns.len() == 2);
    assert!(made, "{:?}", sent(&cx));
    is_at(&cx, "1");
    says(&cx, say!(new_table));
}

#[test]
fn whoever_has_no_account_reads_a_table_and_is_offered_no_way_to_write_it() {
    let net = Net::started();
    let mut cx = handled(&net);
    seated(&mut cx, None, "1");
    says(&cx, "Northside Dental");
    press(&mut cx, "cell-1-1");
    assert_eq!(cx.field_text("cell-1-1"), None);
    for name in ["table-add-column", "table-save-as"] {
        assert!(cx.find(name).is_none(), "{name} is offered to a reader");
    }
}

#[test]
fn a_link_to_a_table_that_is_not_there_says_so_and_leads_to_the_list() {
    let net = Net::started();
    let mut cx = opened(&net, "9");
    says(&cx, say!(no_such_table));
    press(&mut cx, "table-page-back");
    says(&cx, "Customers");
    cx.simulate_link_to_nothing("nowhere");
    let cx = opened(&net, "9/row/3");
    says(&cx, say!(no_such_table));
    says_no(&cx, say!(comments));
}

#[test]
fn a_reader_of_korean_reads_no_english() {
    let net = Net::started();
    let calendar = tables_contract::Drawn::Calendar { by: "#5".into() };
    for (name, drawn) in [
        ("Paid", tables_contract::Drawn::Board),
        ("Orders", calendar),
    ] {
        net.does(ADA, ways::save(name, Some("Stage"), drawn));
    }
    let given = [
        "Customers",
        "Name",
        "Stage",
        "Spent",
        "Orders",
        "Last order",
        "Owner",
        "Paid",
    ];
    let mut words: Vec<&str> = given.to_vec();
    words.extend(ROWS.iter().flatten());
    words.extend(["Ada", "Bo Rangi"]);
    for route in ["", "1", "1/row/1", "1/view/1", "1/view/2"] {
        let mut cx = handled(&net);
        cx.simulate_locale(&["ko-KR"]);
        seated(&mut cx, Some(ADA), route);
        assert_eq!(cx.left_in_english(&words), [""; 0], "at {route:?}");
    }
}
