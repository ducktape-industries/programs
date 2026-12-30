//! The paths of a table's links: the table, a row of it, a saved view of it.

pub const TABLE: &str = "table";
pub const ROW: &str = "row";
pub const VIEW: &str = "view";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    Table(u64),
    Row { table: u64, row: u64 },
    View { table: u64, view: u64 },
}

impl Address {
    pub fn read(path: &[String]) -> Option<Address> {
        let number = |part: &String| part.parse().ok();
        match path {
            [table] => Some(Address::Table(number(table)?)),
            [table, kind, of] if kind == ROW => Some(Address::Row {
                table: number(table)?,
                row: number(of)?,
            }),
            [table, kind, of] if kind == VIEW => Some(Address::View {
                table: number(table)?,
                view: number(of)?,
            }),
            _ => None,
        }
    }

    pub fn table(self) -> u64 {
        match self {
            Address::Table(table) | Address::Row { table, .. } | Address::View { table, .. } => {
                table
            }
        }
    }

    pub fn path(self) -> Vec<String> {
        match self {
            Address::Table(table) => vec![table.to_string()],
            Address::Row { table, row } => {
                vec![table.to_string(), ROW.to_owned(), row.to_string()]
            }
            Address::View { table, view } => {
                vec![table.to_string(), VIEW.to_owned(), view.to_string()]
            }
        }
    }
}

#[test]
fn a_path_reads_back_as_what_it_was_written_from() {
    for address in [
        Address::Table(7),
        Address::Row { table: 7, row: 12 },
        Address::View { table: 7, view: 3 },
    ] {
        assert_eq!(Address::read(&address.path()), Some(address));
    }
    for path in [&["seven"][..], &["7", "rows"], &["7", "cell", "2"], &[]] {
        let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
        assert_eq!(Address::read(&path), None);
    }
}
